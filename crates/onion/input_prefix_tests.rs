//! `input_prefix` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::*;

#[test]
fn bang_requires_leading_bang_and_body() {
    assert_eq!(
        Bang::parse("!ls -la"),
        Some(Bang { command: "ls -la".to_string() })
    );
    // 前导空白允许：用户可能缩进输入。
    assert_eq!(
        Bang::parse("   !pwd"),
        Some(Bang { command: "pwd".to_string() })
    );
    // 光一个 `!` 不是命令（用户就是想打感叹号）。
    assert_eq!(Bang::parse("!"), None);
    assert_eq!(Bang::parse("!   "), None);
    // 非行首的 `!` 不命中（`a != b` 是普通文本）。
    assert_eq!(Bang::parse("a != b"), None);
    assert_eq!(Bang::parse("echo hi"), None);
}

#[test]
fn bang_keeps_inner_spaces_and_flags() {
    let bang = Bang::parse("!cargo test -p onion -- --nocapture").unwrap();
    assert_eq!(bang.command, "cargo test -p onion -- --nocapture");
}

#[test]
fn scan_mentions_requires_word_boundary() {
    // 行首与空白后的 `@` 命中。
    let found = scan_mentions("@a.txt and @b.txt");
    assert_eq!(
        found,
        vec![
            RawMention { raw: "a.txt".to_string(), lines: None },
            RawMention { raw: "b.txt".to_string(), lines: None },
        ]
    );
    // 邮箱形态不算提及。
    assert!(scan_mentions("mail me at a@b.com").is_empty());
    // 单独的 `@` 不算。
    assert!(scan_mentions("just @ here").is_empty());
}

#[test]
fn scan_mentions_supports_quoted_paths() {
    let found = scan_mentions(r#"看 @"my dir/a b.txt" 这里"#);
    assert_eq!(
        found,
        vec![RawMention { raw: "my dir/a b.txt".to_string(), lines: None }]
    );
    // 引号未闭合：跳过，不把后续整行当路径。
    assert!(scan_mentions(r#"@"unclosed path"#).is_empty());
}

#[test]
fn scan_mentions_parses_line_ranges() {
    assert_eq!(
        scan_mentions("@src/lib.rs#L10-20"),
        vec![RawMention { raw: "src/lib.rs".to_string(), lines: Some((10, 20)) }]
    );
    // 单行区间（`#L7`）归一为 7..=7。
    assert_eq!(
        scan_mentions("@src/lib.rs#L7"),
        vec![RawMention { raw: "src/lib.rs".to_string(), lines: Some((7, 7)) }]
    );
    // 非法区间原样留在路径里（不猜意图）。
    assert_eq!(
        scan_mentions("@a.txt#L20-10"),
        vec![RawMention { raw: "a.txt#L20-10".to_string(), lines: None }]
    );
    assert_eq!(
        scan_mentions("@a.txt#L0"),
        vec![RawMention { raw: "a.txt#L0".to_string(), lines: None }]
    );
}

#[test]
fn scan_mentions_dedupes_identical_entries() {
    let found = scan_mentions("@a.txt @a.txt @a.txt#L1");
    assert_eq!(
        found,
        vec![
            RawMention { raw: "a.txt".to_string(), lines: None },
            RawMention { raw: "a.txt".to_string(), lines: Some((1, 1)) },
        ]
    );
}

#[test]
fn slice_lines_is_one_based_and_clamped() {
    let text = "l1\nl2\nl3\nl4";
    assert_eq!(slice_lines(text, 1, 2), "l1\nl2");
    assert_eq!(slice_lines(text, 3, 10), "l3\nl4");
    assert_eq!(slice_lines(text, 9, 10), "");
}

#[test]
fn inline_text_wraps_with_source_tag() {
    let mention = AtMention {
        raw: "a.txt".to_string(),
        path: PathBuf::from("/tmp/a.txt"),
        lines: None,
    };
    let block = inline_text("hello\nworld", &mention, DEFAULT_INLINE_MAX_BYTES);
    assert!(block.starts_with("<file path=\"/tmp/a.txt\">"));
    assert!(block.contains("hello\nworld"));
    assert!(block.ends_with("</file>"));
}

#[test]
fn inline_text_honors_line_range_in_label() {
    let mention = AtMention {
        raw: "a.txt".to_string(),
        path: PathBuf::from("/tmp/a.txt"),
        lines: Some((2, 3)),
    };
    let block = inline_text("l1\nl2\nl3\nl4", &mention, DEFAULT_INLINE_MAX_BYTES);
    assert!(block.contains("#L2-3"));
    assert!(block.contains("l2\nl3"));
    assert!(!block.contains("l1"));
    assert!(!block.contains("l4"));
}

#[test]
fn inline_text_truncates_on_char_boundary() {
    let mention = AtMention {
        raw: "a.txt".to_string(),
        path: PathBuf::from("/tmp/a.txt"),
        lines: None,
    };
    // 每个汉字 3 字节：上限 4 会把第二个字切碎，必须回退到 3。
    let block = inline_text("中文内容", &mention, 4);
    assert!(block.contains("已截断"));
    // 截断提示语本身含「文」字，故只断言正文片段未被切出。
    assert!(block.contains("中\n"));
    assert!(!block.contains("中文"));
}

#[test]
fn status_line_reports_denial_before_exit_code() {
    let base = BangOutcome {
        command: "ls".to_string(),
        output: String::new(),
        stderr: String::new(),
        exit_code: 0,
        timed_out: false,
        sandbox_denied: false,
    };
    assert!(base.is_success());
    assert_eq!(base.status_line(), "（退出码 0）");

    let denied = BangOutcome { sandbox_denied: true, ..base.clone() };
    assert!(!denied.is_success());
    assert_eq!(denied.status_line(), "（命令被沙箱拒绝，未执行）");

    let timed_out = BangOutcome { timed_out: true, exit_code: -1, ..base.clone() };
    assert!(!timed_out.is_success());
    assert_eq!(timed_out.status_line(), "（命令超时，已终止）");

    let failed = BangOutcome { exit_code: 2, ..base };
    assert!(!failed.is_success());
    assert_eq!(failed.status_line(), "（退出码 2）");
}

#[tokio::test]
async fn resolve_mentions_drops_missing_and_non_files() {
    let dir = std::env::temp_dir().join(format!("onion_input_prefix_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.txt");
    std::fs::write(&file, "hello").unwrap();

    let sandbox = Sandbox::new(dir.clone());
    let raws = vec![
        RawMention { raw: "a.txt".to_string(), lines: None },
        RawMention { raw: "missing.txt".to_string(), lines: None },
        // 目录不是文件：不内联（列目录是工具的事）。
        RawMention { raw: ".".to_string(), lines: None },
    ];
    let resolved = resolve_mentions(&sandbox, &raws);
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].path, file);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn inline_mentions_without_matches_returns_plain_message() {
    let dir = std::env::temp_dir().join(format!("onion_input_prefix_plain_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::new(dir.clone());
    let message = inline_mentions(&sandbox, "普通一句话", &[]).await;
    assert_eq!(message, AgentMessage::user("普通一句话"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn inline_mentions_appends_file_content_after_user_text() {
    let dir = std::env::temp_dir().join(format!("onion_input_prefix_inline_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    std::fs::write(&file, "正文内容").unwrap();

    let sandbox = Sandbox::new(dir.clone());
    let mention = AtMention { raw: "note.txt".to_string(), path: file.clone(), lines: None };
    let message = inline_mentions(&sandbox, "@note.txt 解释一下", &[mention]).await;

    let ContentBlock::Text { text } = &message.blocks[0] else {
        panic!("首块应是文本块");
    };
    // 用户原话在前（含原始 @path），内联内容在后。
    assert!(text.starts_with("@note.txt 解释一下"));
    assert!(text.contains("正文内容"));
    assert!(text.contains("<file path="));
    // 无图片时不出现多余块。
    assert_eq!(message.blocks.len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}
