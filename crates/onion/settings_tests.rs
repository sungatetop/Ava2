//! `settings` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::*;

fn temp_root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("onion_settings_{}_{}", std::process::id(), name))
}

#[test]
fn load_missing_file_returns_default() {
    let root = temp_root("missing");
    let _ = std::fs::remove_file(crate::paths::settings_file(&root));
    let file = SettingsFile::load(&root);
    assert_eq!(file.model_target(), None);
}

#[test]
fn save_then_load_roundtrips() {
    let root = temp_root("roundtrip");
    let target = PersistedModelTarget {
        model: "Qwen3.8-27B".to_string(),
        base_url: "http://172.17.114.48/v1".to_string(),
        effort: Some("high".to_string()),
    };
    SettingsFile::save_model_target(&root, &target).expect("写回成功");
    let loaded = SettingsFile::load(&root);
    assert_eq!(loaded.model_target(), Some(target));
}

#[test]
fn save_does_not_keep_effort_when_none() {
    let root = temp_root("noeffort");
    let target = PersistedModelTarget {
        model: "DeepSeek-V4-Flash-0731".to_string(),
        base_url: "http://172.17.114.48/v1".to_string(),
        effort: None,
    };
    SettingsFile::save_model_target(&root, &target).expect("写回成功");
    let content = std::fs::read_to_string(crate::paths::settings_file(&root)).expect("读回");
    assert!(!content.contains("effort"), "effort=None 应被序列化省略: {content}");
    let loaded = SettingsFile::load(&root);
    assert_eq!(loaded.model_target(), Some(target));
}

#[test]
fn corrupt_file_falls_back_to_default() {
    let root = temp_root("corrupt");
    let path = crate::paths::settings_file(&root);
    std::fs::create_dir_all(path.parent().expect("父目录")).expect("建目录");
    std::fs::write(&path, "not-json{").expect("写坏文件");
    let file = SettingsFile::load(&root);
    assert_eq!(file.model_target(), None);
}

/// 测试用 schema：一个普通字段 + 一个敏感字段。
const WEB_SCHEMA: SectionSchema = SectionSchema {
    name: "web",
    fields: &[
        FieldSpec::field("provider", FieldKind::String, "search provider"),
        FieldSpec::secret("apiKey", FieldKind::String, "provider api key"),
        FieldSpec::field("maxResults", FieldKind::Number, "result cap"),
    ],
};

#[test]
fn set_field_validates_schema_and_type() {
    let root = temp_root("setfield");
    let _ = std::fs::remove_dir_all(&root);
    // 未知字段拒绝。
    let unknown = SettingsFile::set_field(&root, &WEB_SCHEMA, "nope", serde_json::json!("x"));
    assert!(matches!(unknown, Err(SettingsError::UnknownField { .. })));
    // 类型不符拒绝。
    let mismatch = SettingsFile::set_field(&root, &WEB_SCHEMA, "maxResults", serde_json::json!("ten"));
    assert!(matches!(mismatch, Err(SettingsError::TypeMismatch { .. })));
    // 合法写入。
    SettingsFile::set_field(&root, &WEB_SCHEMA, "provider", serde_json::json!("tavily"))
        .expect("valid write");
    SettingsFile::set_field(&root, &WEB_SCHEMA, "maxResults", serde_json::json!(8))
        .expect("valid write");
    let loaded = SettingsFile::load(&root);
    let section = loaded.section("web").expect("section present");
    assert_eq!(section.get("provider"), Some(&serde_json::json!("tavily")));
    assert_eq!(section.get("maxResults"), Some(&serde_json::json!(8)));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn redacted_masks_secret_fields_only() {
    let root = temp_root("redacted");
    let _ = std::fs::remove_dir_all(&root);
    SettingsFile::set_field(&root, &WEB_SCHEMA, "provider", serde_json::json!("tavily"))
        .expect("valid write");
    SettingsFile::set_field(&root, &WEB_SCHEMA, "apiKey", serde_json::json!("tvly-secret"))
        .expect("valid write");
    let loaded = SettingsFile::load(&root);
    // 磁盘保留真实值。
    assert_eq!(
        loaded.section("web").and_then(|s| s.get("apiKey")),
        Some(&serde_json::json!("tvly-secret"))
    );
    // 脱敏副本只遮敏感字段。
    let redacted = loaded.redacted(&[WEB_SCHEMA]);
    let section = redacted.section("web").expect("section present");
    assert_eq!(section.get("apiKey"), Some(&serde_json::json!("***")));
    assert_eq!(section.get("provider"), Some(&serde_json::json!("tavily")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn save_model_target_preserves_other_sections() {
    let root = temp_root("preserve");
    let _ = std::fs::remove_dir_all(&root);
    SettingsFile::set_field(&root, &WEB_SCHEMA, "provider", serde_json::json!("tavily"))
        .expect("valid write");
    let target = PersistedModelTarget {
        model: "Qwen3.8-27B".to_string(),
        base_url: "http://172.17.114.48/v1".to_string(),
        effort: None,
    };
    SettingsFile::save_model_target(&root, &target).expect("写回成功");
    let loaded = SettingsFile::load(&root);
    assert_eq!(loaded.model_target(), Some(target));
    // 写模型不得清掉 web 分区。
    assert_eq!(
        loaded.section("web").and_then(|s| s.get("provider")),
        Some(&serde_json::json!("tavily"))
    );
    let _ = std::fs::remove_dir_all(&root);
}
