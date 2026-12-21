//! editor.rs 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{Editor, Outcome, char_boundary};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn shifted(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::SHIFT)
}

fn ctrl(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

/// 空历史编辑器（本次会话内历史）。
fn new_editor() -> Editor {
    Editor::default()
}

/// 缓冲按行切分（渲染口径的测试视图）。
fn rows(e: &Editor) -> Vec<&str> {
    if e.text().is_empty() { vec![""] } else { e.text().split('\n').collect() }
}

/// 便捷构造：逐字符敲入后取缓冲文本。
fn typed(e: &mut Editor, text: &str) {
    for c in text.chars() {
        e.handle_key(key(KeyCode::Char(c)));
    }
}

#[test]
fn typing_inserts_at_cursor() {
    let mut e = new_editor();
    typed(&mut e, "ab");
    e.handle_key(key(KeyCode::Left));
    e.handle_key(key(KeyCode::Char('c')));
    assert_eq!(e.text(), "acb");
}

#[test]
fn backspace_removes_char_before_cursor() {
    let mut e = new_editor();
    typed(&mut e, "x");
    e.handle_key(key(KeyCode::Backspace));
    assert_eq!(e.text(), "");
    e.handle_key(key(KeyCode::Backspace));
    assert_eq!(e.text(), "");
}

#[test]
fn delete_removes_char_at_cursor() {
    let mut e = new_editor();
    typed(&mut e, "ab");
    e.handle_key(key(KeyCode::Home));
    e.handle_key(key(KeyCode::Delete));
    assert_eq!(e.text(), "b");
}

#[test]
fn insert_str_inserts_whole_paste_at_cursor_without_submitting() {
    let mut e = new_editor();
    typed(&mut e, "ab");
    e.handle_key(key(KeyCode::Left));
    e.insert_str("中文\n多行");
    // 光标在 b 之前：整段落入光标处，换行原样保留、不触发提交。
    assert_eq!(rows(&e), vec!["a中文", "多行b"]);
    // 光标推进到粘贴段末尾（逻辑行 1，列 = 2 + "多行" 宽 4 = 6）。
    assert_eq!(e.cursor(), (1, 6));
    // 空串无副作用。
    e.insert_str("");
    assert_eq!(rows(&e), vec!["a中文", "多行b"]);
}

#[test]
fn enter_submits_and_clears() {
    let mut e = new_editor();
    typed(&mut e, "hi");
    assert_eq!(e.handle_key(key(KeyCode::Enter)), Outcome::Submit("hi".to_string()));
    assert_eq!(e.text(), "");
    // 空行提交不产出。
    assert_eq!(e.handle_key(key(KeyCode::Enter)), Outcome::None);
}

#[test]
fn shift_enter_inserts_newline_and_submits_multiline() {
    let mut e = new_editor();
    typed(&mut e, "第一行");
    e.handle_key(shifted(KeyCode::Enter));
    typed(&mut e, "第二行");
    assert_eq!(rows(&e), vec!["第一行", "第二行"]);
    // 光标在第二行行尾：(行 1, 列 2 + 6)。
    assert_eq!(e.cursor(), (1, 8));
    assert_eq!(
        e.handle_key(key(KeyCode::Enter)),
        Outcome::Submit("第一行\n第二行".to_string())
    );
}

#[test]
fn up_down_move_within_multiline_before_touching_history() {
    let mut e = new_editor();
    typed(&mut e, "ab");
    e.handle_key(shifted(KeyCode::Enter));
    typed(&mut e, "cd");
    // 光标在第二行行尾 → Up 到第一行同列（列 2，clamp 到行尾 2）。
    e.handle_key(key(KeyCode::Up));
    assert_eq!(e.cursor(), (0, 4));
    // 已在首行 → Down 回第二行。
    e.handle_key(key(KeyCode::Down));
    assert_eq!(e.cursor(), (1, 4));
    // 在末行继续 Down → 交给历史导航（无历史 → 无变化）。
    e.handle_key(key(KeyCode::Down));
    assert_eq!(e.text(), "ab\ncd");
}

#[test]
fn home_end_stay_within_logical_line() {
    let mut e = new_editor();
    typed(&mut e, "ab");
    e.handle_key(shifted(KeyCode::Enter));
    typed(&mut e, "cd");
    e.handle_key(key(KeyCode::Home));
    assert_eq!(e.cursor(), (1, 2));
    e.handle_key(key(KeyCode::End));
    assert_eq!(e.cursor(), (1, 4));
    // 首行 End 停在首行尾，不跨行。
    e.handle_key(key(KeyCode::Up));
    e.handle_key(key(KeyCode::End));
    assert_eq!(e.cursor(), (0, 4));
}

#[test]
fn tab_reports_completion_request() {
    let mut e = new_editor();
    assert_eq!(e.handle_key(key(KeyCode::Tab)), Outcome::Complete);
    assert_eq!(e.text(), "");
}

#[test]
fn completion_unique_match_appends_space() {
    let mut e = new_editor();
    typed(&mut e, "/mo");
    assert!(e.complete(&["/model", "/memory", "/new"]));
    assert_eq!(e.text(), "/model ");
}

#[test]
fn completion_multiple_matches_extend_to_common_prefix() {
    let mut e = new_editor();
    typed(&mut e, "/");
    assert!(e.complete(&["/model", "/memory"]));
    assert_eq!(e.text(), "/m");
    // 已达公共前缀 → 不再变化，返回 false。
    assert!(!e.complete(&["/model", "/memory"]));    // 参数阶段（含空格）不介入补全。
    let mut params = new_editor();
    typed(&mut params, "/model x");
    assert!(!params.complete(&["/model"]));
}

#[test]
fn history_navigation_up_down() {
    let mut e = new_editor();
    typed(&mut e, "1");
    e.handle_key(key(KeyCode::Enter));
    typed(&mut e, "2");
    e.handle_key(key(KeyCode::Enter));

    e.handle_key(key(KeyCode::Up));
    assert_eq!(e.text(), "2");
    e.handle_key(key(KeyCode::Up));
    assert_eq!(e.text(), "1");
    e.handle_key(key(KeyCode::Down));
    assert_eq!(e.text(), "2");
    // 越过末尾：恢复草稿（空）。
    e.handle_key(key(KeyCode::Down));
    assert_eq!(e.text(), "");
}

#[test]
fn history_preserves_draft() {
    let mut e = new_editor();
    typed(&mut e, "a");
    e.handle_key(key(KeyCode::Enter));
    typed(&mut e, "draft");
    e.handle_key(key(KeyCode::Up));
    assert_eq!(e.text(), "a");
    e.handle_key(key(KeyCode::Down));
    assert_eq!(e.text(), "draft");
}

#[test]
fn ctrl_r_search_finds_entry_and_esc_restores_draft() {
    // 预置历史（含一条多行条目）。
    let mut history = onion::history::History::new(onion::history::DEFAULT_CAP);
    history.push("cargo build");
    history.push("cargo test\nwith tail");
    history.push("git status");
    let mut e = Editor::with_history(history);

    typed(&mut e, "draft");
    e.start_search();
    assert!(e.is_searching());
    typed(&mut e, "cargo");
    // 最近命中：多行条目（换行在提示行以 ⏎ 展示）。
    assert_eq!(e.text(), "cargo test\nwith tail");
    assert!(e.search_line().expect("搜索行").contains("cargo test⏎with tail"));
    // 再次 Ctrl+R：更早的命中。
    e.handle_key(ctrl(KeyCode::Char('r')));
    assert_eq!(e.text(), "cargo build");
    // Enter 采纳，退出搜索态。
    e.handle_key(key(KeyCode::Enter));
    assert!(!e.is_searching());
    assert_eq!(e.text(), "cargo build");

    // Esc 取消：恢复进入搜索前的草稿。
    let mut e2 = Editor::with_history({
        let mut history = onion::history::History::new(onion::history::DEFAULT_CAP);
        history.push("alpha");
        history
    });
    typed(&mut e2, "draft");
    e2.start_search();
    typed(&mut e2, "alpha");
    assert_eq!(e2.text(), "alpha");
    e2.handle_key(key(KeyCode::Esc));
    assert!(!e2.is_searching());
    assert_eq!(e2.text(), "draft");
}

#[test]
fn cjk_cursor_math() {
    let mut e = new_editor();
    typed(&mut e, "你好");
    // "你好" 各占 2 显示列 → 光标在末尾 = 行内 4 列 + 输入框左侧 2 列。
    assert_eq!(e.cursor(), (0, 6));
    e.handle_key(key(KeyCode::Left));
    assert_eq!(e.cursor(), (0, 4));
    e.handle_key(key(KeyCode::Backspace));
    assert_eq!(e.text(), "好");
    assert_eq!(e.cursor(), (0, 2));
}

#[test]
fn ctrl_combinations_not_inserted() {
    let mut e = new_editor();
    e.handle_key(ctrl(KeyCode::Char('c')));
    e.handle_key(ctrl(KeyCode::Char('x')));
    assert_eq!(e.text(), "");
}

#[test]
fn char_boundary_walks_char_indices() {
    assert_eq!(char_boundary("你好", 0), 0);
    assert_eq!(char_boundary("你好", 1), 3);
    assert_eq!(char_boundary("你好", 2), 6);
    assert_eq!(char_boundary("", 0), 0);
}

#[test]
fn submit_trims_whitespace() {
    let mut e = new_editor();
    typed(&mut e, " hi ");
    assert_eq!(e.handle_key(key(KeyCode::Enter)), Outcome::Submit("hi".to_string()));
}
