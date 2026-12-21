//! 服务面监听配置：host / port / public-url / trusted-host / TLS。
//!
//! 对齐 dsh web-app 的监听参数（`--host` / `--port` / `--public-url` /
//! `--trusted-host`（可重复）/ `--tls-cert` / `--tls-key`）。
//!
//! `--no-open` 无对应标志：onion-server 从不自动拉起浏览器，缺省即 no-open 语义，
//! 加一个不产生任何行为的开关只会误导。
//!
//! 命令行为唯一事实来源：环境变量仅作缺省（`ONION_SERVER_*`），显式参数优先。

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// 监听配置（字段为 Option 表示「未显式指定」，经 `with_env` 补环境缺省）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetConfig {
    /// 监听主机（缺省 `127.0.0.1`；`0.0.0.0` 表示对外暴露）。
    pub host: Option<String>,
    /// 监听端口（缺省 9800）。
    pub port: Option<u16>,
    /// 对外可达 URL（反代 / 隧道场景；影响 AgentCard 的 `url` 与 A2A 对端回连）。
    pub public_url: Option<String>,
    /// Host 头白名单（非空时只接受这些主机名，防 DNS rebinding）。
    pub trusted_hosts: Vec<String>,
    /// TLS 证书链（PEM）。
    pub tls_cert: Option<PathBuf>,
    /// TLS 私钥（PEM）。
    pub tls_key: Option<PathBuf>,
}

impl NetConfig {
    /// 解析监听相关参数；未出现的字段保持 None（不在此处读环境）。
    pub fn parse_args(args: &[String]) -> Result<Self, String> {
        let mut config = NetConfig::default();
        let mut index = 0;
        while index < args.len() {
            let flag = args[index].as_str();
            let value = || {
                args.get(index + 1)
                    .map(|raw| raw.trim().to_string())
                    .filter(|raw| !raw.is_empty())
                    .ok_or_else(|| format!("{flag} 需要取值"))
            };
            match flag {
                "--host" => {
                    config.host = Some(value()?);
                    index += 2;
                }
                "--port" => {
                    let raw = value()?;
                    config.port = Some(
                        raw.parse()
                            .map_err(|_| format!("--port 取值非法: {raw}"))?,
                    );
                    index += 2;
                }
                "--public-url" => {
                    config.public_url = Some(value()?);
                    index += 2;
                }
                "--trusted-host" => {
                    config.trusted_hosts.push(value()?);
                    index += 2;
                }
                "--tls-cert" => {
                    config.tls_cert = Some(PathBuf::from(value()?));
                    index += 2;
                }
                "--tls-key" => {
                    config.tls_key = Some(PathBuf::from(value()?));
                    index += 2;
                }
                // 其它参数（`--stdio` 等）由 main 自行解析。
                _ => index += 1,
            }
        }
        Ok(config)
    }

    /// 用环境变量补未显式指定的字段，并做语义校验。
    pub fn with_env(self) -> Result<Self, String> {
        let NetConfig {
            host,
            port,
            public_url,
            mut trusted_hosts,
            tls_cert,
            tls_key,
        } = self;
        let mut config = NetConfig {
            host: host.or_else(|| env_non_empty("ONION_SERVER_HOST")),
            port: match port {
                Some(port) => Some(port),
                None => match env_non_empty("ONION_SERVER_PORT") {
                    Some(raw) => Some(
                        raw.parse()
                            .map_err(|_| format!("ONION_SERVER_PORT 取值非法: {raw}"))?,
                    ),
                    None => None,
                },
            },
            public_url: public_url.or_else(|| env_non_empty("ONION_SERVER_PUBLIC_URL")),
            trusted_hosts: Vec::new(),
            tls_cert: tls_cert.or_else(|| env_non_empty("ONION_SERVER_TLS_CERT").map(PathBuf::from)),
            tls_key: tls_key.or_else(|| env_non_empty("ONION_SERVER_TLS_KEY").map(PathBuf::from)),
        };
        // 环境侧白名单仅在没有显式 --trusted-host 时生效（显式参数整体覆盖）。
        if trusted_hosts.is_empty() {
            if let Some(raw) = env_non_empty("ONION_SERVER_TRUSTED_HOSTS") {
                trusted_hosts = raw
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_string)
                    .collect();
            }
        }
        config.trusted_hosts = trusted_hosts;
        config.validate()?;
        Ok(config)
    }

    /// 语义校验：证书必须成对；public-url 必须带 scheme；白名单条目非空。
    fn validate(&self) -> Result<(), String> {
        match (&self.tls_cert, &self.tls_key) {
            (Some(_), None) => return Err("--tls-cert 需要同时提供 --tls-key".to_string()),
            (None, Some(_)) => return Err("--tls-key 需要同时提供 --tls-cert".to_string()),
            _ => {}
        }
        if let Some(url) = &self.public_url {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(format!("--public-url 需以 http:// 或 https:// 开头: {url}"));
            }
        }
        if self.host.as_deref().is_some_and(str::is_empty) {
            return Err("--host 不能为空".to_string());
        }
        Ok(())
    }

    /// 监听主机（缺省仅回环）。
    pub fn host(&self) -> &str {
        self.host.as_deref().unwrap_or("127.0.0.1")
    }

    /// 监听端口（缺省 9800）。
    pub fn port(&self) -> u16 {
        self.port.unwrap_or(9800)
    }

    /// 是否启用 TLS。
    pub fn tls_enabled(&self) -> bool {
        self.tls_cert.is_some() && self.tls_key.is_some()
    }

    /// 对外协议。
    pub fn scheme(&self) -> &'static str {
        if self.tls_enabled() {
            "https"
        } else {
            "http"
        }
    }

    /// TLS 证书与私钥路径（未启用返回 None）。
    pub fn tls_pair(&self) -> Option<(&Path, &Path)> {
        Some((self.tls_cert.as_deref()?, self.tls_key.as_deref()?))
    }

    /// 已解析的绑定地址（IP 字面量）。
    pub fn bind_addr(&self) -> Result<SocketAddr, String> {
        match self.host().parse::<std::net::IpAddr>() {
            Ok(ip) => Ok(SocketAddr::new(ip, self.port())),
            Err(_) => Err(format!(
                "--host 需为 IP 字面量，当前为 {}（可改用 127.0.0.1 / 0.0.0.0 / ::1）",
                self.host()
            )),
        }
    }

    /// 对外可达基址：显式 `--public-url` 优先，否则按 scheme + 监听主机 + 端口推断。
    ///
    /// 监听 `0.0.0.0` 时对外主机名无意义，退化为 `127.0.0.1`（本机自检仍可用）；
    /// 真正对外发布须显式给 `--public-url`。
    pub fn public_url(&self) -> String {
        if let Some(url) = &self.public_url {
            return url.trim_end_matches('/').to_string();
        }
        let host = match self.host() {
            "0.0.0.0" => "127.0.0.1",
            "::" => "127.0.0.1",
            other => other,
        };
        format!("{}://{host}:{}", self.scheme(), self.port())
    }
}

/// 非空白环境变量读取（空串视为未配置）。
fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty())
}

/// 给路由挂上 Host 头校验层（白名单为空时不挂：保持内网直连语义）。
///
/// 为什么需要：服务一旦对外暴露（`--host 0.0.0.0` 或反代），攻击者可用
/// DNS rebinding 把恶意域名解析到本机，浏览器侧同源策略便不再保护 `/v1`。
/// 校验 Host 头可把请求限定在已知主机名内。
pub(crate) fn apply_trusted_hosts(router: axum::Router, hosts: &[String]) -> axum::Router {
    if hosts.is_empty() {
        return router;
    }
    let allowed = std::sync::Arc::new(
        hosts
            .iter()
            .map(|host| host.trim().to_ascii_lowercase())
            .collect::<Vec<_>>(),
    );
    router.layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let allowed = allowed.clone();
            async move {
                use axum::response::IntoResponse;
                let host = request
                    .headers()
                    .get(axum::http::header::HOST)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                if host_allowed(&host, &allowed) {
                    return next.run(request).await;
                }
                (
                    axum::http::StatusCode::BAD_REQUEST,
                    format!("untrusted host: {host}"),
                )
                    .into_response()
            }
        },
    ))
}

/// Host 头是否命中白名单：忽略端口、大小写，支持 `*.example.com` 通配一个层级。
pub(crate) fn host_allowed(raw: &str, allowed: &[String]) -> bool {
    // IPv6 字面量形如 `[::1]:9800`，只在非方括号结尾后才剥端口。
    let host = if raw.starts_with('[') {
        match raw.find(']') {
            Some(end) => &raw[..=end],
            None => raw,
        }
    } else {
        raw.split(':').next().unwrap_or(raw)
    };
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    allowed.iter().any(|pattern| {
        if let Some(suffix) = pattern.strip_prefix("*.") {
            match host.strip_suffix(suffix) {
                // 只通配一个层级：前缀须是单段标签 + 点（`a.b.example.com` 不命中）。
                Some(prefix) => {
                    prefix.ends_with('.')
                        && prefix.len() > 1
                        && !prefix.trim_end_matches('.').contains('.')
                }
                None => false,
            }
        } else {
            pattern == &host
        }
    })
}

#[cfg(test)]
#[path = "net_config_tests.rs"]
mod tests;
