//! `doctor` 模块单元测试。

use std::path::PathBuf;

use onion::config::Config;

use super::{diagnose, Check, Status};

/// 构造最小测试配置（不读环境变量，避免测试相互干扰）。
fn config_in(model: &str, base_url: &str) -> Config {
    Config {
        model: model.to_string(),
        base_url: base_url.to_string(),
        ..BaseConfig::make()
    }
}

/// `Config` 无 `Default`，这里给出与生产无关的最小基线。
struct BaseConfig;

impl BaseConfig {
    fn make() -> Config {
        let mut config = Config::from_env();
        config.model = "m".to_string();
        config.base_url = "http://127.0.0.1/v1".to_string();
        config.api_key = "k".to_string();
        config.agents_dir = None;
        config
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "onion_doctor_{tag}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("创建临时数据根");
    root
}

fn find<'a>(checks: &'a [Check], name: &str) -> &'a Check {
    checks
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("缺少检查项 {name}"))
}

#[test]
fn healthy_environment_has_no_fail() {
    let root = temp_root("healthy");
    let checks = diagnose(&root, &config_in("qwen", "http://127.0.0.1/v1"));
    assert!(
        checks.iter().all(|check| check.status != Status::Fail),
        "{checks:?}"
    );
    assert_eq!(find(&checks, "data-home").status, Status::Ok);
    assert_eq!(find(&checks, "model").status, Status::Ok);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn missing_data_home_is_fail() {
    let root = std::env::temp_dir().join(format!(
        "onion_doctor_missing_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let checks = diagnose(&root, &config_in("qwen", "http://127.0.0.1/v1"));
    assert_eq!(find(&checks, "data-home").status, Status::Fail);
}

#[test]
fn empty_model_is_fail() {
    let root = temp_root("nomodel");
    let checks = diagnose(&root, &config_in("  ", "http://127.0.0.1/v1"));
    assert_eq!(find(&checks, "model").status, Status::Fail);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn empty_base_url_is_fail() {
    let root = temp_root("nobase");
    let checks = diagnose(&root, &config_in("qwen", ""));
    assert_eq!(find(&checks, "model").status, Status::Fail);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn empty_api_key_is_warn_only() {
    let root = temp_root("nokey");
    let mut config = config_in("qwen", "http://127.0.0.1/v1");
    config.api_key = "   ".to_string();
    let checks = diagnose(&root, &config);
    assert_eq!(find(&checks, "credentials").status, Status::Warn);
    // 凭据缺失不阻断运行。
    assert!(checks.iter().all(|check| check.status != Status::Fail));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn missing_config_files_is_warn() {
    let root = temp_root("noconfig");
    let checks = diagnose(&root, &config_in("qwen", "http://127.0.0.1/v1"));
    assert_eq!(find(&checks, "config-files").status, Status::Warn);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn agents_dir_missing_is_warn_and_present_is_ok() {
    let root = temp_root("agents");
    let mut config = config_in("qwen", "http://127.0.0.1/v1");
    config.agents_dir = Some(root.join("does-not-exist"));
    let checks = diagnose(&root, &config);
    assert_eq!(find(&checks, "agents").status, Status::Warn);

    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).expect("创建 agents 目录");
    config.agents_dir = Some(agents);
    let checks = diagnose(&root, &config);
    assert_eq!(find(&checks, "agents").status, Status::Ok);
    let _ = std::fs::remove_dir_all(&root);
}
