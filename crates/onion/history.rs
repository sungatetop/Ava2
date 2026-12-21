//! history.rs：输入历史持久化（跨前端共享的 `history.jsonl`）。
//!
//! 存储形态：**每行一个 JSON 字符串**（`serde_json::to_string`），因此多行
//! 输入（含 `\n`）不会破坏行式存储，读取侧逐行解码即可恢复原文。
//!
//! 分工：本模块只负责「内存条目 + 落盘 + 反向检索」；导航位置、草稿暂存、
//! 搜索态等交互状态属于各前端（onion-tui 的编辑器 / onion-cli 的 REPL）。

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// 默认保留条数（超出按最旧淘汰）。
pub const DEFAULT_CAP: usize = 500;

/// 输入历史（内存态 + 可选落盘路径由调用方持有）。
#[derive(Debug, Default, Clone)]
pub struct History {
    entries: VecDeque<String>,
    cap: usize,
}

impl History {
    /// 空历史（不读盘，供测试或「本次会话内历史」使用）。
    pub fn new(cap: usize) -> Self {
        Self { entries: VecDeque::new(), cap }
    }

    /// 从 `history.jsonl` 载入（文件缺失/单行损坏均跳过，不视为错误）。
    pub fn load(path: &Path, cap: usize) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let mut history = Self::new(cap);
        for line in text.lines() {
            if let Ok(entry) = serde_json::from_str::<String>(line) {
                history.push(&entry);
            }
        }
        history
    }

    /// 追加一条（首尾空白裁掉；空行与「与上一条相同」均忽略）。
    pub fn push(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        if self.entries.back().is_some_and(|last| last == line) {
            return;
        }
        if self.cap > 0 && self.entries.len() >= self.cap {
            self.entries.pop_front();
        }
        self.entries.push_back(line.to_string());
    }

    /// 落盘追加一行（自动建父目录；JSON 编码保证多行安全）。
    pub fn append(path: &Path, line: &str) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        let encoded = serde_json::to_string(line).map_err(io::Error::other)?;
        writeln!(file, "{encoded}")
    }

    pub fn entries(&self) -> &VecDeque<String> {
        &self.entries
    }

    /// 条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 第 `index` 条（越界返回 None）。
    pub fn get(&self, index: usize) -> Option<&String> {
        self.entries.get(index)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 反向子串检索：从 `before`（不含）向前找，`None` 表示从末尾起。
    ///
    /// 空查询串命中最近一条；大小写不敏感（ASCII 折叠），返回条目索引。
    pub fn search_rev(&self, query: &str, before: Option<usize>) -> Option<usize> {
        let needle = query.to_lowercase();
        let end = before.map(|index| index.min(self.entries.len())).unwrap_or(self.entries.len());
        (0..end).rev().find(|&index| self.entries[index].to_lowercase().contains(&needle))
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
