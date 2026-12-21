//! HTTP / HTTPS 监听：按 `NetConfig` 决定明文或 TLS。
//!
//! 明文走 `axum::serve`；TLS 走 `tokio-rustls` + `hyper-util` 的 auto 连接器
//! （同一份 `Router` 服务，握手成功后协议无关地交给 hyper 协商 h1/h2）。

use std::path::Path;
use std::sync::Arc;

use axum::Router;

use crate::net_config::NetConfig;

/// 证书/私钥加载失败。
pub type ServeError = String;

/// 按配置启动监听，阻塞直到收到 `shutdown` 或出错。
pub async fn serve(
    config: &NetConfig,
    router: Router,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    let addr = config.bind_addr()?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|error| format!("监听失败 {addr}: {error}"))?;
    eprintln!("[onion-server] listening on {}://{addr}", config.scheme());
    match config.tls_pair() {
        Some((cert, key)) => serve_tls(listener, router, cert, key, shutdown).await,
        None => axum::serve(listener, router)
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(|error| format!("server error: {error}")),
    }
}

/// TLS 监听：每连接一次握手，成功后交给 hyper auto 连接器。
async fn serve_tls(
    listener: tokio::net::TcpListener,
    router: Router,
    cert_path: &Path,
    key_path: &Path,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    let tls = Arc::new(load_tls(cert_path, key_path)?);
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let builder = hyper_util::server::conn::auto::Builder::new(
        hyper_util::rt::TokioExecutor::new(),
    );
    // 在飞连接计数：收尾时给 SSE / WS 一个排空窗口，而不是直接掐断。
    let inflight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, peer) = match accepted {
                    Ok(pair) => pair,
                    Err(error) => {
                        eprintln!("[onion-server] accept 失败: {error}");
                        continue;
                    }
                };
                let acceptor = acceptor.clone();
                let service = hyper_util::service::TowerToHyperService::new(router.clone());
                let builder = builder.clone();
                let inflight = inflight.clone();
                inflight.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                tokio::spawn(async move {
                    // 握手失败（客户端非 TLS / 证书不被接受）：只影响该连接。
                    match acceptor.accept(stream).await {
                        Ok(stream) => {
                            let io = hyper_util::rt::TokioIo::new(stream);
                            if let Err(error) = builder.serve_connection_with_upgrades(io, service).await {
                                eprintln!("[onion-server] 连接结束 {peer}: {error}");
                            }
                        }
                        Err(error) => {
                            eprintln!("[onion-server] TLS 握手失败 {peer}: {error}");
                        }
                    }
                    inflight.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                });
            }
            _ = &mut shutdown => {
                eprintln!("[onion-server] shutdown signal received");
                break;
            }
        }
    }
    // 排空窗口：等在用连接自然结束，最多 5 秒。
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while inflight.load(std::sync::atomic::Ordering::SeqCst) > 0
        && tokio::time::Instant::now() < deadline
    {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(())
}

/// 读取 PEM 证书链与私钥，构造 rustls 配置。
fn load_tls(
    cert_path: &Path,
    key_path: &Path,
) -> Result<rustls::ServerConfig, ServeError> {
    use rustls_pki_types::pem::PemObject;

    let certs = rustls_pki_types::CertificateDer::pem_file_iter(cert_path)
        .map_err(|error| format!("读取证书失败 {}: {error}", cert_path.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("解析证书失败 {}: {error}", cert_path.display()))?;
    if certs.is_empty() {
        return Err(format!("证书文件不含任何证书: {}", cert_path.display()));
    }
    let key = rustls_pki_types::PrivateKeyDer::from_pem_file(key_path)
        .map_err(|error| format!("读取私钥失败 {}: {error}", key_path.display()))?;
    // ring 已由 reqwest / tokio-tungstenite 引入并作为进程默认 provider；此处显式指定，
    // 避免依赖「谁先安装」的隐式顺序。
    let builder = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|error| format!("TLS 协议版本配置失败: {error}"))?;
    builder
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|error| format!("证书与私钥不匹配: {error}"))
}
