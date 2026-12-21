//! `commands` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{feedback_text, valid_name, APPROVAL_PRESETS};
use onion::command::{self, Scope};

/// 输入拼写 → 规范名（与 `run` 同源：单一命令目录 `onion::command`）。
fn canonical_name(token: &str) -> Option<&'static str> {
    command::find(token).map(|spec| spec.name)
}

#[test]
fn canonical_name_covers_first_party_catalog() {
    // 软 sidecar 可执行的命令 = 目录中的 host 作用域条目。
    let host: Vec<&str> = command::specs(Scope::Host).map(|spec| spec.name).collect();
    assert_eq!(host, ["compact", "goal", "plan", "permission", "feedback"]);
    for name in &host {
        assert_eq!(canonical_name(name), Some(*name));
    }
    // 拼写错误按未知命令处理。
    assert!(canonical_name("unknown").is_none());
}

#[test]
fn client_only_commands_are_registered_but_not_host_executable() {
    // `/diff` `/export` `/usage` `/init` `/memory` 是客户端本地命令：
    // 目录里可解析，但作用域为 UI，边车不执行（回执「由前端处理」）。
    for name in ["diff", "export", "usage", "init", "memory"] {
        let spec = command::find(name);
        assert_eq!(spec.map(|spec| spec.scope), Some(Scope::Ui), "/{name}");
        assert!(
            !command::specs(Scope::Host).any(|host| host.name == name),
            "/{name} 不应进入边车命令表"
        );
    }
}

#[test]
fn client_commands_are_registered_but_not_executable_by_sidecar() {
    // 客户端命令（会话切换 / 选择器 / 审批回填）在目录里可解析，
    // 但作用域为 UI：边车只回执「由前端处理」，不执行、不落盘。
    for name in ["new", "resume", "model", "approve", "answer"] {
        let spec = command::find(name);
        assert_eq!(spec.map(|spec| spec.scope), Some(Scope::Ui), "/{name}");
    }
}

#[test]
fn valid_name_rejects_non_snake_names() {
    assert!(valid_name("feedback"));
    assert!(valid_name("permission"));
    assert!(valid_name("model_2-x"));
    assert!(!valid_name("Feedback"));
    assert!(!valid_name("2model"));
    assert!(!valid_name("feed back"));
    assert!(!valid_name(""));
}

#[test]
fn feedback_text_trims_and_rejects_blank() {
    assert_eq!(feedback_text("  太慢，希望并行  "), Some("太慢，希望并行".to_string()));
    assert_eq!(feedback_text(""), None);
    assert_eq!(feedback_text("  \n\t "), None);
}

#[test]
fn approval_presets_exclude_derived_custom() {
    // `custom` 是「当前组合不匹配任何预设」的派生态，不可作为切换目标。
    // `read-only` 必须在内：它是与 dsh 同名的只读档，缺了会把只读需求逼到更宽档位。
    assert_eq!(
        APPROVAL_PRESETS,
        ["read-only", "workspace-write", "auto", "danger-full-access"]
    );
    assert!(!APPROVAL_PRESETS.contains(&"custom"));
    for preset in APPROVAL_PRESETS {
        assert!(onion::approval::ApprovalConfig::is_known(preset), "preset: {preset}");
    }
}

#[test]
fn canonical_name_resolves_english_and_chinese_spellings() {
    // 英文注册名原样返回。
    for name in ["goal", "plan", "feedback", "compact", "permission"] {
        assert_eq!(canonical_name(name), Some(name));
    }
    // 中文别名映射到一等命令。
    assert_eq!(canonical_name("目标"), Some("goal"));
    assert_eq!(canonical_name("计划"), Some("plan"));
    assert_eq!(canonical_name("反馈"), Some("feedback"));
    assert_eq!(canonical_name("压缩"), Some("compact"));
    assert_eq!(canonical_name("权限"), Some("permission"));
    // 未注册拼写不解析。
    assert_eq!(canonical_name("nosuch"), None);
    assert_eq!(canonical_name("未知命令"), None);
}
