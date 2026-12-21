//! commands.rs 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）：命令提示过滤
//! 与审批预设循环。

use super::{command_catalog, command_hints, next_preset, CYCLE_PRESETS};
use onion::approval::ApprovalConfig;

#[test]
fn cycle_walks_all_presets_in_order_and_wraps() {
    // 表内逐档推进，末档回卷到首档。
    for index in 0..CYCLE_PRESETS.len() {
        let current = CYCLE_PRESETS[index];
        let expected = CYCLE_PRESETS[(index + 1) % CYCLE_PRESETS.len()];
        assert_eq!(next_preset(current), expected, "从 {current} 出发的下一档不符");
    }
}

#[test]
fn cycle_falls_back_to_first_preset_for_off_table_input() {
    // `custom` 是装配侧组合档，没有自洽的下一档 → 从首档重新起转。
    assert!(!CYCLE_PRESETS.contains(&"custom"), "custom 不应进循环表");
    assert_eq!(next_preset("custom"), CYCLE_PRESETS[0]);
    assert_eq!(next_preset(""), CYCLE_PRESETS[0]);
}

#[test]
fn cycle_presets_are_all_known_to_kernel() {
    // 循环表里的每一档都必须能通过内核校验，否则 Shift+Tab 会切到非法档。
    for name in CYCLE_PRESETS {
        assert!(
            ApprovalConfig::is_known(name),
            "{name} 不在内核 PRESET_NAMES 内"
        );
    }
}

#[test]
fn plain_message_yields_no_hints() {
    assert!(command_hints("").is_empty());
    assert!(command_hints("hello").is_empty());
    assert!(command_hints(" /model").is_empty(), "前导空格不触发提示");
}

#[test]
fn bare_slash_lists_catalog_prefix() {
    let hints = command_hints("/");
    assert_eq!(hints.len(), 8, "空斜杠截断到 HINT_MAX");
    // 目录顺序 = 单一目录 `onion::command` 的顺序（先 host 业务命令）。
    assert!(hints[0].text.starts_with("/compact"));
    assert!(hints[0].text.contains("请求上下文压缩"));
    // 两列对齐：描述起始列固定（命令名列全 ASCII）。
    let desc_col = hints[0].text.find("请求上下文压缩").unwrap();
    assert_eq!(desc_col, 20);
}

#[test]
fn prefix_filters_catalog_entries() {
    let hints = command_hints("/mo");
    let names: Vec<&str> = hints.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(names.len(), 1);
    assert!(names[0].starts_with("/model"));
    // /agent 前缀触发 Agent 切换命令提示。
    let hints = command_hints("/ag");
    let names: Vec<&str> = hints.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(names.len(), 1);
    assert!(names[0].starts_with("/agent"));
}

#[test]
fn unknown_prefix_yields_no_hints() {
    assert!(command_hints("/zzz").is_empty());
}

#[test]
fn catalog_commands_all_start_with_slash_and_are_unique() {
    let mut names: Vec<&str> = command_catalog().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().all(|n| n.starts_with('/')));
    assert!(names.iter().all(|n| n.len() <= 20), "命令名列宽不超过 20");
    names.sort();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "命令名不得重复");
}
