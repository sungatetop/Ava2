//! editor.rs：输入编辑器（idle=send / running=steer）。
//!
//! idle 时 Enter 开新轮（Runtime::run），running 时 Enter 经
//! Inbox::followup 排队成轮。斜杠命令经 commands 分发，不进模型上下文。
//!
//! 能力面（对齐主流 CLI 的行编辑体验）：
//! - **多行输入**：`Shift+Enter` / `Alt+Enter` 插入换行，`Up`/`Down` 在行间移动，
//!   `Home`/`End` 为**逻辑行**首尾（跨到首/末行才交给历史导航）；
//! - **历史落盘**：历史条目由内核 [`onion::history::History`] 持有（`history.jsonl`），
//!   本模块只管导航/搜索态，落盘由宿主在提交时追加；
//! - **Tab 补全**：不直接依赖命令目录，返回 [`Outcome::Complete`] 由宿主提供候选；
//! - **`Ctrl+R` 反向增量搜索**：进入搜索态后按键全归本模块，`Enter` 采纳、
//!   `Esc` 恢复草稿、再次 `Ctrl+R` 跳到更早的命中。
//!
//! 光标一律用**字符索引**（非字节，CJK 安全）。

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use onion::history::History;

/// 按键处理结果（宿主据此决定是否分发/补全）。
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 编辑器已自行消费该键，宿主仅需重绘。
    None,
    /// 提交一条输入（Enter；多行输入保留内部换行）。
    Submit(String),
    /// Tab：宿主提供补全候选后调用 [`Editor::complete`]。
    Complete,
}

/// 反向增量搜索态。
#[derive(Debug)]
struct Search {
    /// 当前查询串（每次 `Ctrl+R` 追加输入）。
    query: String,
    /// 当前命中条目索引（None = 尚未命中）。
    index: Option<usize>,
    /// 进入搜索前的草稿（`Esc` 取消时恢复）。
    stash: String,
}

/// 输入编辑器状态。
#[derive(Default)]
pub struct Editor {
    buffer: String,
    /// 光标位置（字符索引，非字节——CJK 安全）。
    cursor: usize,
    /// 历史条目（内存态；落盘由宿主负责）。
    history: History,
    /// 历史导航位置：None = 不在导航态（编辑草稿）。
    history_pos: Option<usize>,
    /// 进入历史导航前的草稿（Down 回到底时恢复）。
    stash: Option<String>,
    /// 反向搜索态（None = 非搜索中）。
    search: Option<Search>,
}

impl Editor {
    /// 带入已载入的历史（宿主启动时从 `history.jsonl` 读取）。
    pub fn with_history(history: History) -> Self {
        Self { history, ..Self::default() }
    }

    /// 当前缓冲原文（多行保留 `\n`）。
    pub fn text(&self) -> &str {
        &self.buffer
    }

    /// 光标位置：(逻辑行索引, 行内显示列)。
    ///
    /// 列口径含输入框左侧 2 列（`│ `），与渲染层直接对齐，无需再加偏移。
    pub fn cursor(&self) -> (usize, u16) {
        let before = &self.buffer[..char_boundary(&self.buffer, self.cursor)];
        let row = before.matches('\n').count();
        let col: usize = before.rsplit('\n').next().unwrap_or("").chars().map(char_width).sum();
        (row, (2 + col) as u16)
    }

    /// 搜索态描述行（渲染于输入框上方；非搜索中返回 None）。
    pub fn search_line(&self) -> Option<String> {
        let search = self.search.as_ref()?;
        let preview = match search.index.and_then(|index| self.history.get(index)) {
            Some(entry) => entry.replace('\n', "⏎"),
            None if search.query.is_empty() => String::new(),
            None => "（无匹配）".to_string(),
        };
        Some(format!("(反向搜索 `{}`) {preview}", search.query))
    }

    pub fn is_searching(&self) -> bool {
        self.search.is_some()
    }

    /// 进入反向搜索态（已在搜索中则跳到更早的命中）。
    pub fn start_search(&mut self) {
        match self.search.as_mut() {
            Some(_) => self.search_step(),
            None => {
                self.search = Some(Search {
                    query: String::new(),
                    index: None,
                    stash: self.buffer.clone(),
                });
                self.history_pos = None;
                self.stash = None;
            }
        }
    }

    /// 按键处理（搜索态优先，其次普通编辑）。
    pub fn handle_key(&mut self, key: KeyEvent) -> Outcome {
        if self.search.is_some() {
            self.handle_search_key(key);
            return Outcome::None;
        }
        match key.code {
            KeyCode::Enter if key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) => {
                self.insert('\n');
            }
            KeyCode::Enter => {
                if let Some(line) = self.submit() {
                    return Outcome::Submit(line);
                }
            }
            KeyCode::Tab => return Outcome::Complete,
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let byte = char_boundary(&self.buffer, self.cursor - 1);
                    self.buffer.remove(byte);
                    self.cursor -= 1;
                }
            }
            KeyCode::Delete => {
                if self.cursor < self.buffer.chars().count() {
                    let byte = char_boundary(&self.buffer, self.cursor);
                    self.buffer.remove(byte);
                }
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => {
                self.cursor = (self.cursor + 1).min(self.buffer.chars().count());
            }
            // 逻辑行首尾；多行时不再整段跳转。
            KeyCode::Home => self.cursor = self.line_start(),
            KeyCode::End => self.cursor = self.line_end(),
            KeyCode::Up => self.move_up(),
            KeyCode::Down => self.move_down(),
            KeyCode::Char(c)
                if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT =>
            {
                // Ctrl 组合键不进 buffer（Ctrl+C/Ctrl+D 由主循环拦截）。
                self.insert(c);
            }
            _ => {}
        }
        Outcome::None
    }

    /// Tab 补全：用候选替换当前**首个词**（仅斜杠命令场景）。
    ///
    /// 唯一命中 → 补全并补一个空格（可直接接参数）；多命中 → 补到公共前缀。
    /// 返回是否发生补全（宿主可据此决定是否重绘提示）。
    pub fn complete(&mut self, candidates: &[&str]) -> bool {
        let text = self.buffer.as_str();
        // 仅补全首个词（已有空格说明在写参数，不介入）。
        if text.contains(char::is_whitespace) {
            return false;
        }
        let matches: Vec<&str> = candidates.iter().copied().filter(|c| c.starts_with(text)).collect();
        let Some(first) = matches.first() else {
            return false;
        };
        if matches.len() == 1 {
            self.buffer = format!("{first} ");
        } else {
            let prefix = common_prefix(&matches);
            if prefix.len() <= text.len() {
                return false;
            }
            self.buffer = prefix;
        }
        self.cursor = self.buffer.chars().count();
        true
    }

    /// 批量插入文本（终端 bracketed paste：整段原文一次落缓冲）。
    ///
    /// 逐字符插入并推进光标（复用 [`Editor::insert`]，CJK 安全）；换行原样保留
    /// （粘贴的多行文本即多行输入，不触发提交）。空串无副作用。
    pub fn insert_str(&mut self, text: &str) {
        for ch in text.chars() {
            self.insert(ch);
        }
    }

    /// 插入一个字符（`\n` 即换行）。
    fn insert(&mut self, c: char) {
        let byte = char_boundary(&self.buffer, self.cursor);
        self.buffer.insert(byte, c);
        self.cursor += 1;
    }

    /// 提交：非空内容入历史并清空缓冲。
    fn submit(&mut self) -> Option<String> {
        let line = self.buffer.trim().to_string();
        if line.is_empty() {
            return None;
        }
        self.history.push(&line);
        self.buffer.clear();
        self.cursor = 0;
        self.history_pos = None;
        self.stash = None;
        Some(line)
    }

    /// 当前逻辑行起始字符索引。
    fn line_start(&self) -> usize {
        let chars: Vec<char> = self.buffer.chars().collect();
        let mut index = self.cursor.min(chars.len());
        while index > 0 && chars[index - 1] != '\n' {
            index -= 1;
        }
        index
    }

    /// 当前逻辑行结束字符索引（不含换行符）。
    fn line_end(&self) -> usize {
        let chars: Vec<char> = self.buffer.chars().collect();
        let mut index = self.cursor.min(chars.len());
        while index < chars.len() && chars[index] != '\n' {
            index += 1;
        }
        index
    }

    /// Up：上一逻辑行同列；已在首行则进历史导航。
    fn move_up(&mut self) {
        let start = self.line_start();
        if start == 0 {
            self.history_prev();
            return;
        }
        let column = self.cursor - start;
        let prev_end = start - 1; // 上一行的换行符位置
        let prev_start = {
            let chars: Vec<char> = self.buffer.chars().take(prev_end).collect();
            let mut index = chars.len();
            while index > 0 && chars[index - 1] != '\n' {
                index -= 1;
            }
            index
        };
        self.cursor = (prev_start + column).min(prev_end);
    }

    /// Down：下一逻辑行同列；已在末行则朝历史导航前移。
    fn move_down(&mut self) {
        let end = self.line_end();
        let total = self.buffer.chars().count();
        if end >= total {
            self.history_next();
            return;
        }
        let column = self.cursor - self.line_start();
        let next_start = end + 1;
        let next_end = {
            let chars: Vec<char> = self.buffer.chars().collect();
            let mut index = next_start;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            index
        };
        self.cursor = (next_start + column).min(next_end);
    }

    /// 搜索态按键（`Enter` 采纳 / `Esc` 取消 / `Ctrl+R` 上一命中 / 其余入查询）。
    fn handle_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.search = None,
            KeyCode::Esc => {
                if let Some(search) = self.search.take() {
                    self.buffer = search.stash;
                    self.cursor = self.buffer.chars().count();
                }
            }
            KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => self.search_step(),
            KeyCode::Backspace => {
                if let Some(search) = self.search.as_mut() {
                    search.query.pop();
                }
                self.search_refresh();
            }
            KeyCode::Char(c) if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT => {
                if let Some(search) = self.search.as_mut() {
                    search.query.push(c);
                }
                self.search_refresh();
            }
            _ => {}
        }
    }

    /// 查询串变更：从末尾重新检索（命中项即预览到缓冲）。
    fn search_refresh(&mut self) {
        let Some(search) = self.search.as_mut() else { return };
        if search.query.is_empty() {
            search.index = None;
            self.buffer = search.stash.clone();
            self.cursor = self.buffer.chars().count();
            return;
        }
        search.index = self.history.search_rev(&search.query, None);
        self.preview_hit();
    }

    /// `Ctrl+R`：从当前命中处继续向前检索。
    fn search_step(&mut self) {
        let Some(search) = self.search.as_mut() else { return };
        let from = search.index;
        search.index = self.history.search_rev(&search.query, from);
        self.preview_hit();
    }

    /// 命中项预览到缓冲（无命中保持草稿）。
    fn preview_hit(&mut self) {
        let Some(search) = self.search.as_ref() else { return };
        if let Some(entry) = search.index.and_then(|index| self.history.get(index)) {
            self.buffer = entry.clone();
            self.cursor = self.buffer.chars().count();
        }
    }

    /// Up：进入/前移历史导航。
    fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let pos = match self.history_pos {
            None => {
                // 首次 Up：暂存草稿，定位到最新一条。
                self.stash = Some(self.buffer.clone());
                self.history.len() - 1
            }
            Some(p) => p.saturating_sub(1),
        };
        self.history_pos = Some(pos);
        self.buffer = self.history.entries()[pos].clone();
        self.cursor = self.buffer.chars().count();
    }
    /// Down：后移历史导航；越过末尾恢复草稿。
    fn history_next(&mut self) {
        let Some(pos) = self.history_pos else { return };
        if pos + 1 >= self.history.len() {
            // 越过末尾：恢复草稿，退出导航态。
            self.buffer = self.stash.take().unwrap_or_default();
            self.history_pos = None;
        } else {
            self.history_pos = Some(pos + 1);
            self.buffer = self.history.entries()[pos + 1].clone();
        }
        self.cursor = self.buffer.chars().count();
    }
}

/// 多候补的公共前缀。
fn common_prefix(matches: &[&str]) -> String {
    let mut prefix = matches[0].to_string();
    for candidate in &matches[1..] {
        let shared: String = prefix
            .chars()
            .zip(candidate.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a)
            .collect();
        prefix = shared;
    }
    prefix
}

/// 单字符显示宽度（East Asian Wide/Fullwidth 近似表，覆盖教学场景常用区间）。
pub fn char_width(c: char) -> usize {
    let cp = c as u32;
    let wide = matches!(cp,
        0x1100..=0x115F        // Hangul Jamo
        | 0x2E80..=0x303E      // CJK 部首..CJK 符号标点
        | 0x3041..=0x33FF      // 假名..CJK 兼容
        | 0x3400..=0x4DBF      // CJK 扩展 A
        | 0x4E00..=0x9FFF      // CJK 统一表意
        | 0xA000..=0xA4CF      // 彝文
        | 0xAC00..=0xD7A3      // 谚文音节
        | 0xF900..=0xFAFF      // CJK 兼容表意
        | 0xFE30..=0xFE4F      // CJK 兼容形式
        | 0xFF00..=0xFF60      // 全角形式
        | 0xFFE0..=0xFFE6      // 全角符号
        | 0x1F300..=0x1FAFF    // Emoji（近似 2 列）
        | 0x20000..=0x2FFFD    // CJK 扩展 B+
    );
    if wide { 2 } else { 1 }
}

/// 第 n 个字符的字节边界（字符索引 → 字节索引）。
fn char_boundary(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map(|(b, _)| b).unwrap_or(s.len())
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
