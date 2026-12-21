//! `command` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{find, parse, specs, unknown_token, usage_entries, valid_name, Scope, COMMANDS};

/// 取解析结果的 (规范名, 参数) 便于整体断言。
fn parsed(line: &str) -> Option<(&'static str, &str)> {
    parse(line).map(|invocation| (invocation.spec.name, invocation.args))
}

#[test]
fn parse_plain_command() {
    assert_eq!(parsed("/compact"), Some(("compact", "")));
    assert_eq!(parsed("  /exit  "), Some(("exit", "")));
}

#[test]
fn parse_with_args() {
    assert_eq!(parsed("/goal 修复登录失败"), Some(("goal", "修复登录失败")));
    assert_eq!(parsed("/plan off"), Some(("plan", "off")));
    assert_eq!(parsed("/permission   auto  "), Some(("permission", "auto")));
}

#[test]
fn parse_normalizes_alias_and_case() {
    assert_eq!(parsed("/目标 修复"), Some(("goal", "修复")));
    assert_eq!(parsed("/压缩"), Some(("compact", "")));
    assert_eq!(parsed("/GOAL  x"), Some(("goal", "x")));
}

#[test]
fn unknown_token_flags_unregistered_commands_only() {
    assert_eq!(unknown_token("/nope"), Some("nope"));
    assert_eq!(unknown_token("/未知 内容"), Some("未知"));
    // 已注册命令（含别名）不算未知。
    assert_eq!(unknown_token("/compact"), None);
    assert_eq!(unknown_token("/目标 修复"), None);
    assert_eq!(unknown_token("/usage"), None);
    assert_eq!(unknown_token("/用量"), None);
    assert_eq!(unknown_token("/diff"), None);
    assert_eq!(unknown_token("/改动"), None);
    assert_eq!(unknown_token("/export"), None);
    assert_eq!(unknown_token("/导出"), None);
    assert_eq!(unknown_token("/init"), None);
    assert_eq!(unknown_token("/初始化"), None);
    assert_eq!(unknown_token("/memory"), None);
    assert_eq!(unknown_token("/记忆"), None);
    // 路径样输入按普通消息处理。
    assert_eq!(unknown_token("/etc/hosts 是什么"), None);
    assert_eq!(unknown_token("./README.md"), None);
    assert_eq!(unknown_token("hello"), None);
}

#[test]
fn parse_rejects_non_commands() {
    assert_eq!(parsed("hello"), None);
    assert_eq!(parsed("/"), None);
    assert_eq!(parsed("/unknown"), None);
    assert_eq!(parsed("/未知命令"), None);
    assert_eq!(parsed(""), None);
}

#[test]
fn find_matches_name_and_alias() {
    assert_eq!(find("feedback").map(|spec| spec.name), Some("feedback"));
    assert_eq!(find("反馈").map(|spec| spec.name), Some("feedback"));
    assert!(find(" nope ").is_none());
    assert!(find("").is_none());
}

#[test]
fn host_scope_is_the_server_command_set() {
    let host: Vec<&str> = specs(Scope::Host).map(|spec| spec.name).collect();
    assert_eq!(
        host,
        ["compact", "goal", "plan", "permission", "feedback"]
    );
}

#[test]
fn ui_scope_never_reaches_host_executor() {
    // 客户端命令（会话切换 / 选择器 / 审批回填）不进边车命令表。
    let ui: Vec<&str> = specs(Scope::Ui).map(|spec| spec.name).collect();
    for name in ["new", "resume", "agent", "model", "steer", "approve", "deny", "answer"] {
        assert!(ui.contains(&name), "缺少客户端命令 {name}");
        assert!(!specs(Scope::Host).any(|spec| spec.name == name));
    }
}

#[test]
fn catalog_is_wellformed() {
    let mut names = std::collections::BTreeSet::new();
    for spec in COMMANDS {
        assert!(valid_name(spec.name), "非法命令名 {}", spec.name);
        assert_eq!(
            spec.usage.split(' ').next(),
            Some(format!("/{}", spec.name).as_str()),
            "用法与命令名不一致 {}",
            spec.name
        );
        assert!(!spec.summary.is_empty(), "{} 缺少描述", spec.name);
        assert!(names.insert(spec.name), "命令名重复 {}", spec.name);
    }
    // 别名不得与规范名冲突，也不得重复。
    let mut aliases = std::collections::BTreeSet::new();
    for spec in COMMANDS {
        for alias in spec.aliases {
            assert!(!names.contains(alias), "别名与命令名冲突 {alias}");
            assert!(aliases.insert(*alias), "别名重复 {alias}");
        }
    }
}

#[test]
fn usage_entries_cover_all_commands() {
    let entries: Vec<(&str, &str)> = usage_entries().collect();
    assert_eq!(entries.len(), COMMANDS.len());
    assert_eq!(entries.first().map(|(usage, _)| *usage), Some("/compact"));
}

#[test]
fn valid_name_rules() {
    assert!(valid_name("compact"));
    assert!(valid_name("model_switch"));
    assert!(valid_name("a-b1"));
    assert!(!valid_name("Compact"));
    assert!(!valid_name("1compact"));
    assert!(!valid_name(""));
    assert!(!valid_name("new file"));
    assert!(!valid_name("目标"));
}
