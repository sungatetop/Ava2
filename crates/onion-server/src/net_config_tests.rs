//! `net_config` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{host_allowed, NetConfig};
use std::path::PathBuf;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

#[test]
fn parse_args_reads_all_listen_flags() {
    let config = NetConfig::parse_args(&args(&[
        "--host",
        "0.0.0.0",
        "--port",
        "9801",
        "--public-url",
        "https://agent.example.com",
        "--trusted-host",
        "agent.example.com",
        "--trusted-host",
        "*.internal.example.com",
        "--tls-cert",
        "/tmp/cert.pem",
        "--tls-key",
        "/tmp/key.pem",
    ]))
    .unwrap();
    assert_eq!(config.host.as_deref(), Some("0.0.0.0"));
    assert_eq!(config.port, Some(9801));
    assert_eq!(config.public_url.as_deref(), Some("https://agent.example.com"));
    assert_eq!(
        config.trusted_hosts,
        vec![
            "agent.example.com".to_string(),
            "*.internal.example.com".to_string()
        ]
    );
    assert_eq!(config.tls_cert, Some(PathBuf::from("/tmp/cert.pem")));
    assert_eq!(config.tls_key, Some(PathBuf::from("/tmp/key.pem")));
}

#[test]
fn parse_args_ignores_unrelated_flags() {
    let config = NetConfig::parse_args(&args(&["--stdio", "acp", "--port", "9900"])).unwrap();
    assert_eq!(config.port, Some(9900));
    assert_eq!(config.host, None);
}

#[test]
fn parse_args_rejects_bad_port_and_missing_value() {
    assert_eq!(
        NetConfig::parse_args(&args(&["--port", "abc"])).unwrap_err(),
        "--port 取值非法: abc"
    );
    assert_eq!(
        NetConfig::parse_args(&args(&["--host"])).unwrap_err(),
        "--host 需要取值"
    );
}

#[test]
fn validate_requires_cert_and_key_in_pair() {
    let only_cert = NetConfig {
        tls_cert: Some(PathBuf::from("/tmp/cert.pem")),
        ..NetConfig::default()
    };
    assert_eq!(
        only_cert.with_env().unwrap_err(),
        "--tls-cert 需要同时提供 --tls-key"
    );
    let only_key = NetConfig {
        tls_key: Some(PathBuf::from("/tmp/key.pem")),
        ..NetConfig::default()
    };
    assert_eq!(
        only_key.with_env().unwrap_err(),
        "--tls-key 需要同时提供 --tls-cert"
    );
}

#[test]
fn validate_rejects_public_url_without_scheme() {
    let config = NetConfig {
        public_url: Some("agent.example.com".to_string()),
        ..NetConfig::default()
    };
    assert_eq!(
        config.with_env().unwrap_err(),
        "--public-url 需以 http:// 或 https:// 开头: agent.example.com"
    );
}

#[test]
fn defaults_are_loopback_without_tls() {
    let config = NetConfig::default().with_env().unwrap();
    assert_eq!(config.host(), "127.0.0.1");
    assert_eq!(config.port(), 9800);
    assert_eq!(
        config.bind_addr().unwrap().to_string(),
        "127.0.0.1:9800"
    );
    assert_eq!(config.scheme(), "http");
    assert!(!config.tls_enabled());
    assert_eq!(config.tls_pair(), None);
    assert_eq!(config.public_url(), "http://127.0.0.1:9800");
}

#[test]
fn public_url_falls_back_and_strips_trailing_slash() {
    // 监听 0.0.0.0 时对外主机名无意义，退化为回环；对外发布须显式给 public-url。
    let wildcard = NetConfig {
        host: Some("0.0.0.0".to_string()),
        port: Some(9800),
        ..NetConfig::default()
    };
    assert_eq!(wildcard.public_url(), "http://127.0.0.1:9800");
    let explicit = NetConfig {
        public_url: Some("https://agent.example.com/".to_string()),
        ..NetConfig::default()
    };
    assert_eq!(explicit.public_url(), "https://agent.example.com");
}

#[test]
fn tls_pair_enables_https_scheme() {
    let config = NetConfig {
        tls_cert: Some(PathBuf::from("/tmp/cert.pem")),
        tls_key: Some(PathBuf::from("/tmp/key.pem")),
        ..NetConfig::default()
    };
    assert!(config.tls_enabled());
    assert_eq!(config.scheme(), "https");
    assert_eq!(config.public_url(), "https://127.0.0.1:9800");
}

#[test]
fn bind_addr_requires_ip_literal() {
    let ip = NetConfig {
        host: Some("0.0.0.0".to_string()),
        port: Some(9801),
        ..NetConfig::default()
    };
    assert_eq!(ip.bind_addr().unwrap().to_string(), "0.0.0.0:9801");
    let name = NetConfig {
        host: Some("localhost".to_string()),
        ..NetConfig::default()
    };
    assert!(name.bind_addr().is_err());
}

#[test]
fn host_allowed_matches_exact_and_single_level_wildcard() {
    let allowed = vec![
        "agent.example.com".to_string(),
        "*.internal.example.com".to_string(),
    ];
    // 精确匹配忽略大小写与端口。
    assert!(host_allowed("agent.example.com", &allowed));
    assert!(host_allowed("Agent.Example.COM:9800", &allowed));
    // 通配只覆盖一个层级，且必须落在标签边界上。
    assert!(host_allowed("node.internal.example.com", &allowed));
    assert!(!host_allowed("a.b.internal.example.com", &allowed));
    assert!(!host_allowed("notinternal.example.com", &allowed));
    // 未列入的一律拒绝（含空 Host）。
    assert!(!host_allowed("evil.example.com", &allowed));
    assert!(!host_allowed("", &allowed));
}

#[test]
fn host_allowed_keeps_ipv6_literal_intact() {
    let allowed = vec!["[::1]".to_string()];
    assert!(host_allowed("[::1]:9800", &allowed));
    assert!(!host_allowed("[::2]:9800", &allowed));
}
