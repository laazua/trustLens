use crate::config::Config;
use crate::core::{DecisionReason, PolicyDecision, ProtectionState};
use crate::dns::{DnsCache, DnsForwarder};
use crate::identity::Authenticator;
use crate::observability::{init_logging, redact};
use crate::policy::PolicyEngine;
use crate::proxy;
use crate::session;
use crate::transport::{ConnectionKey, ConnectionPool, Socks5Upstream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

pub async fn run(args: Vec<String>) -> i32 {
    let Some(path) = args.get(1) else {
        eprintln!("用法: trustlens <config.toml>");
        return 2;
    };

    let config = match Config::load(Path::new(path)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("配置加载失败: {e}");
            return 1;
        }
    };

    init_logging();
    tracing::warn!("边界告警: 仅保护显式配置代理的流量；未接管系统路由/防火墙/DNS");
    tracing::info!("trustlens 启动中");

    match serve(config).await {
        Ok(()) => {
            tracing::info!("trustlens 已停止");
            0
        }
        Err(e) => {
            tracing::error!(error = %redact(&e.to_string()), "服务启动失败");
            eprintln!("服务启动失败: {e}");
            1
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("绑定 SOCKS5 监听失败: {0}")]
    BindProxy(std::io::Error),
    #[error("绑定 DNS 监听失败: {0}")]
    #[allow(dead_code)]
    BindDns(std::io::Error),
    #[error("策略初始化失败: {0}")]
    Policy(#[from] crate::policy::PolicyError),
}

pub async fn serve(config: Config) -> Result<(), ServeError> {
    let policy = Arc::new(PolicyEngine::from_config(&config.policy)?);
    let authenticator = Arc::new(Authenticator::from_config(&config.auth));
    let upstream = Arc::new(Socks5Upstream::new(
        &config.upstream,
        Duration::from_millis(config.limits.connect_timeout_ms),
    ));
    let pool = Arc::new(ConnectionPool::new(false));
    let limits = Arc::new(config.limits.clone());
    let mut state = ProtectionState::Up; // M1: 配置已校验且上游已配置

    if let Err(reason) = crate::takeover::takeover_ready(&config.takeover) {
        tracing::error!(reason = %reason, "takeover 未就绪，Fail Closed");
        return Err(ServeError::BindProxy(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            reason,
        )));
    }
    let dataplane = crate::takeover::dataplane::DataplaneHandle::not_ready();
    if config.takeover.enabled {
        state = ProtectionState::Blocked; // Fail closed until dataplane ready
        tracing::warn!("takeover enabled: dataplane 未就绪，进入阻断状态");
    }

    let metrics = crate::observability::Metrics::new();
    let state_shared = std::sync::Arc::new(std::sync::RwLock::new(state));
    if config.observability.enabled {
        let obs_addr = config.observability.listen_addr;
        let st = state_shared.clone();
        let m = metrics.clone();
        let dp = dataplane.counters.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::observability::serve_status(obs_addr, st, m, dp).await {
                tracing::error!(error = %e, "observability 服务异常退出");
            }
        });
    }

    if let Err(reason) = crate::takeover::takeover_ready(&config.takeover) {
        tracing::error!(reason = %reason, "takeover 未就绪，Fail Closed");
        return Err(ServeError::BindProxy(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            reason,
        )));
    }

    let metrics = crate::observability::Metrics::new();
    let state_shared = std::sync::Arc::new(std::sync::RwLock::new(state));
    if config.observability.enabled {
        let obs_addr = config.observability.listen_addr;
        let st = state_shared.clone();
        let m = metrics.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::observability::serve_status(obs_addr, st, m).await {
                tracing::error!(error = %e, "observability 服务异常退出");
            }
        });
    }

    let proxy_listener = TcpListener::bind(config.listen.addr)
        .await
        .map_err(ServeError::BindProxy)?;
    tracing::info!(addr = %config.listen.addr, "SOCKS5 监听已启动");

    let dns_forwarder = Arc::new(DnsForwarder::new(
        config.dns.upstream,
        Duration::from_millis(config.limits.dns_timeout_ms),
    ));
    let dns_cache = Arc::new(DnsCache::new(
        Duration::from_secs(config.limits.dns_cache_ttl_secs),
        config.limits.dns_cache_max_entries,
    ));
    if config.takeover.enabled {
        let subject =
            crate::core::SubjectId::new(config.takeover.subject.clone()).map_err(|e| {
                ServeError::BindProxy(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    e.to_string(),
                ))
            })?;
        let dp_ctx = crate::takeover::dataplane::DataplaneContext {
            policy: Arc::clone(&policy),
            upstream: Arc::clone(&upstream),
            dns_forwarder: Arc::clone(&dns_forwarder),
            dns_cache: Arc::clone(&dns_cache),
            metrics: Arc::clone(&metrics),
            subject,
            state: Arc::clone(&state_shared),
        };
        let dp_ready = dataplane.ready.clone();
        let dp_counters = dataplane.counters.clone();
        let tun_name = config.takeover.tun_name.clone();
        let st = Arc::clone(&state_shared);
        tokio::spawn(async move {
            match crate::takeover::dataplane::run_tun_dataplane(
                tun_name,
                dp_ctx,
                dp_counters,
                dp_ready.clone(),
            )
            .await
            {
                Ok(()) => {
                    tracing::warn!("TUN dataplane 退出");
                }
                Err(e) => {
                    tracing::error!(error = %e, "TUN dataplane 启动/运行失败，保持阻断");
                }
            }
            dp_ready.store(false, std::sync::atomic::Ordering::Relaxed);
            let mut g = st.write().unwrap_or_else(|e| e.into_inner());
            *g = ProtectionState::Blocked;
        });
    }
    let dns_listen = config.dns.listen_addr;
    let dns_fwd = Arc::clone(&dns_forwarder);
    let dns_cache_clone = Arc::clone(&dns_cache);
    let dns_task = tokio::spawn(async move {
        if let Err(e) = dns_fwd.serve_udp(dns_listen, dns_cache_clone).await {
            tracing::error!(error = %redact(&e.to_string()), "DNS UDP 服务退出");
        }
    });
    let dns_fwd_tcp = Arc::clone(&dns_forwarder);
    let dns_cache_tcp = Arc::clone(&dns_cache);
    let dns_tcp_task = tokio::spawn(async move {
        if let Err(e) = dns_fwd_tcp.serve_tcp(dns_listen, dns_cache_tcp).await {
            tracing::error!(error = %redact(&e.to_string()), "DNS TCP 服务退出");
        }
    });

    let sem = Arc::new(Semaphore::new(config.limits.max_connections));
    let handshake_timeout = Duration::from_millis(config.limits.handshake_timeout_ms);

    let mut dns_task = dns_task;
    let mut dns_tcp_task = dns_tcp_task;
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("收到关闭信号，停止接收新连接");
                break;
            }
            r = &mut dns_task => {
                tracing::error!(result = ?r, "DNS UDP 服务异常退出，进入阻断并停止服务");
                break;
            }
            r = &mut dns_tcp_task => {
                tracing::error!(result = ?r, "DNS TCP 服务异常退出，进入阻断并停止服务");
                break;
            }
            accept = proxy_listener.accept() => {
                let (stream, peer) = match accept {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::warn!(error = %redact(&e.to_string()), "accept 失败");
                        continue;
                    }
                };
                let permit = match Arc::clone(&sem).try_acquire_owned() {
                    Ok(p) => p,
                    Err(_) => {
                        tracing::warn!(peer = %peer, "并发上限已满，拒绝连接");
                        drop(stream);
                        continue;
                    }
                };
                let auth = Arc::clone(&authenticator);
                let pol = Arc::clone(&policy);
                let up = Arc::clone(&upstream);
                let pl = Arc::clone(&pool);
                let dns = Arc::clone(&dns_forwarder);
                let cache = Arc::clone(&dns_cache);
                let lim = Arc::clone(&limits);
                let m = Arc::clone(&metrics);
                tokio::spawn(async move {
                    let _permit = permit;
                    let result = tokio::time::timeout(
                        handshake_timeout,
                        handle_client(stream, state, &auth, &pol, &up, &pl, &dns, &cache, &lim, &m),
                    )
                    .await;
                    match result {
                        Ok(_outcome) => {}
                        Err(_) => {
                            tracing::warn!(peer = %peer, "握手/处理超时，连接已关闭");
                        }
                    }
                });
            }
        }
    }

    dns_task.abort();
    dns_tcp_task.abort();
    tracing::info!("服务已优雅关闭");
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum HandleOutcome {
    Denied(DecisionReason),
    Forwarded,
    Failed(String),
}

#[allow(clippy::too_many_arguments)]
pub async fn handle_client(
    mut client: TcpStream,
    state: ProtectionState,
    authenticator: &Authenticator,
    policy: &PolicyEngine,
    upstream: &Socks5Upstream,
    pool: &ConnectionPool,
    dns_forwarder: &DnsForwarder,
    dns_cache: &DnsCache,
    limits: &crate::config::LimitsConfig,
    metrics: &std::sync::Arc<crate::observability::Metrics>,
) -> HandleOutcome {
    let username = match proxy::handshake_and_auth(&mut client, authenticator).await {
        Ok(u) => u,
        Err(e) => {
            tracing::warn!(error = %redact(&e.to_string()), "认证/握手失败");
            metrics.inc_auth_failure();
            return HandleOutcome::Denied(DecisionReason::Unauthorized);
        }
    };

    let subject = match crate::core::SubjectId::new(username.clone()) {
        Ok(s) => s,
        Err(_) => return HandleOutcome::Denied(DecisionReason::InvalidRequest),
    };
    let sess = match session::new_session(subject.clone()) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %redact(&e.to_string()), "会话创建失败");
            let _ = proxy::write_failure(&mut client).await;
            return HandleOutcome::Failed("session".to_string());
        }
    };
    tracing::info!(subject = %sess.subject_id, session = %sess.session_id, "会话已建立");

    let target = match proxy::read_connect_request(&mut client).await {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(subject = %sess.subject_id, session = %sess.session_id, error = %redact(&e.to_string()), "CONNECT 请求无效");
            let _ = proxy::write_failure(&mut client).await;
            return HandleOutcome::Failed("request".to_string());
        }
    };

    if let Err(reason) = state.guard_forward() {
        tracing::warn!(subject = %sess.subject_id, session = %sess.session_id, reason = ?reason, "状态守卫拒绝");
        metrics.inc_state_blocked();
        let _ = proxy::write_denied(&mut client).await;
        return HandleOutcome::Denied(reason);
    }

    // R1/V1: 域名目标先经受控解析（A 优先，AAAA 回退）；成功后使用解析 IP 建立上游连接（上游不再二次解析域名）
    let connect_target = match &target {
        crate::core::TargetAddr::Domain { host, port } => {
            match crate::dns::resolve_ip_v1(dns_forwarder, dns_cache, &subject, host).await {
                Ok(ip) => match crate::core::TargetAddr::ip(std::net::SocketAddr::new(ip, *port)) {
                    Ok(t) => t,
                    Err(e) => {
                        tracing::warn!(subject = %sess.subject_id, session = %sess.session_id, error = %redact(&e.to_string()), "解析地址无效，阻断");
                        let _ = proxy::write_failure(&mut client).await;
                        return HandleOutcome::Denied(DecisionReason::DnsFailure);
                    }
                },
                Err(e) => {
                    tracing::warn!(subject = %sess.subject_id, session = %sess.session_id, error = %redact(&e.to_string()), "DNS 无可用地址，阻断连接");
                    metrics.inc_dns_failure();
                    let _ = proxy::write_failure(&mut client).await;
                    return HandleOutcome::Denied(DecisionReason::DnsFailure);
                }
            }
        }
        ip => ip.clone(),
    };

    let decision = policy.evaluate_target(&target);
    match decision {
        PolicyDecision::Allow { .. } => {
            let key = ConnectionKey {
                subject: sess.subject_id.clone(),
                target: target.to_string(),
                upstream_addr: upstream.addr(),
            };
            let lease = pool.acquire(key);
            match upstream.connect(&connect_target).await {
                Ok(mut up) => {
                    if let Err(e) = proxy::write_success(&mut client).await {
                        tracing::warn!(error = %redact(&e.to_string()), "写入成功响应失败");
                        pool.release(lease);
                        return HandleOutcome::Failed("reply".to_string());
                    }
                    let idle = Duration::from_millis(limits.idle_timeout_ms);
                    let relay = tokio::time::timeout(
                        idle,
                        proxy::relay_bidirectional(&mut client, &mut up),
                    )
                    .await;
                    let result = match relay {
                        Ok(Ok(())) => HandleOutcome::Forwarded,
                        Ok(Err(e)) => {
                            tracing::warn!(error = %redact(&e.to_string()), "转发中断");
                            HandleOutcome::Failed("relay".to_string())
                        }
                        Err(_) => {
                            tracing::warn!("空闲超时，关闭连接");
                            HandleOutcome::Failed("idle_timeout".to_string())
                        }
                    };
                    pool.release(lease);
                    result
                }
                Err(e) => {
                    tracing::warn!(subject = %sess.subject_id, session = %sess.session_id, error = %redact(&e.to_string()), "上游连接失败，阻断");
                    metrics.inc_upstream_failure();
                    let _ = proxy::write_failure(&mut client).await;
                    pool.release(lease);
                    HandleOutcome::Failed("upstream".to_string())
                }
            }
        }
        PolicyDecision::Deny { reason } => {
            tracing::warn!(subject = %sess.subject_id, session = %sess.session_id, target = %target, reason = ?reason, "策略拒绝");
            let _ = proxy::write_denied(&mut client).await;
            HandleOutcome::Denied(reason)
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::config::{AuthConfig, LimitsConfig, PolicyConfig, UpstreamConfig, UserCredential};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, UdpSocket};

    fn auth() -> Authenticator {
        Authenticator::from_config(&AuthConfig {
            users: vec![UserCredential {
                username: "alice".to_string(),
                password: "secret".to_string(),
            }],
        })
    }
    fn policy_allow_example() -> PolicyEngine {
        PolicyEngine::from_config(&PolicyConfig {
            allow_targets: vec!["example.com:443".to_string()],
        })
        .expect("policy")
    }
    fn upstream(addr: std::net::SocketAddr) -> Socks5Upstream {
        Socks5Upstream::new(
            &UpstreamConfig { socks5_addr: addr },
            Duration::from_millis(200),
        )
    }
    fn limits() -> LimitsConfig {
        LimitsConfig::default()
    }
    async fn dns_ok() -> (Arc<DnsForwarder>, Arc<DnsCache>) {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            loop {
                let (n, peer) = match upstream.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let mut resp = buf[..n].to_vec();
                resp[2] = 0x81;
                resp[3] = 0x80; // QR RD RA NOERROR
                resp[6] = 0x00;
                resp[7] = 0x01; // ancount=1
                                // answer: pointer to name at 0x0c, type A, class IN, ttl 60, rdlen 4, 127.0.0.1
                resp.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x01, 0x00, 0x01]);
                resp.extend_from_slice(&60u32.to_be_bytes());
                resp.extend_from_slice(&4u16.to_be_bytes());
                resp.extend_from_slice(&[127, 0, 0, 1]);
                let _ = upstream.send_to(&resp, peer).await;
            }
        });
        (
            Arc::new(DnsForwarder::new(up_addr, Duration::from_secs(1))),
            Arc::new(DnsCache::new(Duration::from_secs(60), 100)),
        )
    }
    async fn dns_no_answer() -> (Arc<DnsForwarder>, Arc<DnsCache>) {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            loop {
                let (n, peer) = match upstream.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let mut resp = buf[..n].to_vec();
                resp[2] = 0x81;
                resp[3] = 0x80; // NOERROR, ancount 0
                let _ = upstream.send_to(&resp, peer).await;
            }
        });
        (
            Arc::new(DnsForwarder::new(up_addr, Duration::from_secs(1))),
            Arc::new(DnsCache::new(Duration::from_secs(60), 100)),
        )
    }
    async fn dns_timeout() -> (Arc<DnsForwarder>, Arc<DnsCache>) {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            let _ = upstream.recv_from(&mut buf).await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        (
            Arc::new(DnsForwarder::new(up_addr, Duration::from_millis(100))),
            Arc::new(DnsCache::new(Duration::from_secs(60), 100)),
        )
    }

    async fn socks5_connect(
        addr: std::net::SocketAddr,
        user: &str,
        pass: &str,
        host: &str,
        port: u16,
    ) -> u8 {
        let mut c = TcpStream::connect(addr).await.expect("connect");
        c.write_all(&[0x05, 0x01, 0x02]).await.expect("greet");
        let mut buf = [0_u8; 2];
        c.read_exact(&mut buf).await.expect("method");
        let mut payload = vec![0x01, user.len() as u8];
        payload.extend_from_slice(user.as_bytes());
        payload.push(pass.len() as u8);
        payload.extend_from_slice(pass.as_bytes());
        c.write_all(&payload).await.expect("auth");
        let mut auth_resp = [0_u8; 2];
        c.read_exact(&mut auth_resp).await.expect("auth resp");
        if auth_resp[1] != 0x00 {
            return 0xFF;
        }
        let host_bytes = host.as_bytes();
        let mut req = vec![0x05, 0x01, 0x00, 0x03, host_bytes.len() as u8];
        req.extend_from_slice(host_bytes);
        req.extend_from_slice(&port.to_be_bytes());
        c.write_all(&req).await.expect("req");
        let mut resp = [0_u8; 10];
        c.read_exact(&mut resp).await.expect("resp");
        resp[1]
    }

    #[tokio::test]
    async fn blocked_state_rejects_before_forwarding() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let up = upstream(upstream_listener.local_addr().expect("up addr"));
        let (dns, cache) = dns_ok().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Blocked,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, proxy::REP_NOT_ALLOWED);
        assert!(matches!(outcome, HandleOutcome::Denied(_)));
    }

    #[tokio::test]
    async fn unauthorized_does_not_reach_policy_or_upstream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let upstream_addr = upstream_listener.local_addr().expect("up addr");
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits2 = hits.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((_s, _)) = upstream_listener.accept().await {
                    hits2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
        });
        let up = upstream(upstream_addr);
        let (dns, cache) = dns_ok().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "wrong", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, 0xFF);
        assert_eq!(outcome, HandleOutcome::Denied(DecisionReason::Unauthorized));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn authorized_request_reaches_policy_and_is_denied_when_not_allowed() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let up = upstream(upstream_listener.local_addr().expect("up addr"));
        let (dns, cache) = dns_ok().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "blocked.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, proxy::REP_NOT_ALLOWED);
        assert_eq!(outcome, HandleOutcome::Denied(DecisionReason::DefaultDeny));
    }

    #[tokio::test]
    async fn dns_failure_blocks_connection_without_upstream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let upstream_addr = upstream_listener.local_addr().expect("up addr");
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits2 = hits.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((_s, _)) = upstream_listener.accept().await {
                    hits2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
        });
        let up = upstream(upstream_addr);
        let (dns, cache) = dns_timeout().await; // DNS 会超时
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, proxy::REP_GENERAL_FAILURE);
        assert_eq!(outcome, HandleOutcome::Denied(DecisionReason::DnsFailure));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn dns_no_answer_blocks_without_upstream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let upstream_addr = upstream_listener.local_addr().expect("up addr");
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits2 = hits.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((_s, _)) = upstream_listener.accept().await {
                    hits2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
        });
        let up = upstream(upstream_addr);
        let (dns, cache) = dns_no_answer().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, proxy::REP_GENERAL_FAILURE);
        assert_eq!(outcome, HandleOutcome::Denied(DecisionReason::DnsFailure));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn r1_upstream_receives_resolved_ip_not_domain() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        // mock upstream SOCKS5 that records CONNECT atyp
        let up_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let up_addr = up_listener.local_addr().expect("up addr");
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            if let Ok((mut s, _)) = up_listener.accept().await {
                let mut h = [0u8; 2];
                s.read_exact(&mut h).await.unwrap();
                let mut methods = vec![0u8; h[1] as usize];
                s.read_exact(&mut methods).await.unwrap();
                s.write_all(&[0x05, 0x00]).await.unwrap();
                let mut req = [0u8; 4];
                s.read_exact(&mut req).await.unwrap();
                seen2.lock().unwrap().push(req[3]); // atyp
                                                    // consume addr
                match req[3] {
                    0x01 => {
                        let mut b = [0u8; 6];
                        s.read_exact(&mut b).await.unwrap();
                    }
                    0x03 => {
                        let mut l = [0u8; 1];
                        s.read_exact(&mut l).await.unwrap();
                        let mut b = vec![0u8; l[0] as usize + 2];
                        s.read_exact(&mut b).await.unwrap();
                    }
                    0x04 => {
                        let mut b = [0u8; 18];
                        s.read_exact(&mut b).await.unwrap();
                    }
                    _ => {}
                }
                s.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                    .await
                    .unwrap();
            }
        });
        let up = upstream(up_addr);
        let (dns, cache) = dns_ok().await; // returns 127.0.0.1
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, 0x00);
        assert_eq!(outcome, HandleOutcome::Forwarded);
        let atyp = *seen.lock().unwrap().first().unwrap();
        assert_eq!(
            atyp, 0x01,
            "expected IPv4 ATYP, got {atyp} (domain would be 0x03)"
        );
    }

    async fn dns_aaaa_only() -> (Arc<DnsForwarder>, Arc<DnsCache>) {
        let upstream_sock = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream_sock.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 1500];
            loop {
                let (n, peer) = match upstream_sock.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let q = &buf[..n];
                let qtype = u16::from_be_bytes([q[n - 4], q[n - 3]]);
                let mut resp = q.to_vec();
                resp[2] = 0x81;
                resp[3] = 0x80;
                if qtype == 28 {
                    // AAAA
                    resp[6] = 0;
                    resp[7] = 1;
                    resp.extend_from_slice(&[0xC0, 0x0C, 0x00, 28, 0x00, 1]);
                    resp.extend_from_slice(&60u32.to_be_bytes());
                    resp.extend_from_slice(&16u16.to_be_bytes());
                    resp.extend_from_slice(&[
                        0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
                    ]);
                } else {
                    resp[6] = 0;
                    resp[7] = 0; // no A
                }
                let _ = upstream_sock.send_to(&resp, peer).await;
            }
        });
        (
            Arc::new(DnsForwarder::new(up_addr, Duration::from_secs(1))),
            Arc::new(DnsCache::new(Duration::from_secs(60), 100)),
        )
    }

    #[tokio::test]
    async fn r1_ipv6_only_domain_uses_aaaa_and_no_upstream_dns() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let up_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let up_addr = up_listener.local_addr().expect("up addr");
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            if let Ok((mut s, _)) = up_listener.accept().await {
                let mut h = [0u8; 2];
                s.read_exact(&mut h).await.unwrap();
                let mut methods = vec![0u8; h[1] as usize];
                s.read_exact(&mut methods).await.unwrap();
                s.write_all(&[0x05, 0x00]).await.unwrap();
                let mut req = [0u8; 4];
                s.read_exact(&mut req).await.unwrap();
                seen2.lock().unwrap().push(req[3]);
                match req[3] {
                    0x04 => {
                        let mut b = [0u8; 18];
                        s.read_exact(&mut b).await.unwrap();
                    }
                    0x01 => {
                        let mut b = [0u8; 6];
                        s.read_exact(&mut b).await.unwrap();
                    }
                    0x03 => {
                        let mut l = [0u8; 1];
                        s.read_exact(&mut l).await.unwrap();
                        let mut b = vec![0u8; l[0] as usize + 2];
                        s.read_exact(&mut b).await.unwrap();
                    }
                    _ => {}
                }
                s.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                    .await
                    .unwrap();
            }
        });
        let up = upstream(up_addr);
        let (dns, cache) = dns_aaaa_only().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_eq!(rep, 0x00);
        assert_eq!(outcome, HandleOutcome::Forwarded);
        let atyp = *seen.lock().unwrap().first().unwrap();
        assert_eq!(atyp, 0x04, "expected IPv6 ATYP for AAAA result");
    }

    async fn dns_no_records() -> (Arc<DnsForwarder>, Arc<DnsCache>) {
        let upstream_sock = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream_sock.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 1500];
            loop {
                let (n, peer) = match upstream_sock.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let mut resp = buf[..n].to_vec();
                resp[2] = 0x81;
                resp[3] = 0x80;
                resp[6] = 0;
                resp[7] = 0;
                let _ = upstream_sock.send_to(&resp, peer).await;
            }
        });
        (
            Arc::new(DnsForwarder::new(up_addr, Duration::from_secs(1))),
            Arc::new(DnsCache::new(Duration::from_secs(60), 100)),
        )
    }

    #[tokio::test]
    async fn no_usable_address_fails_closed_no_upstream_connect() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let up_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind up");
        let up_addr = up_listener.local_addr().expect("up addr");
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits2 = hits.clone();
        tokio::spawn(async move {
            while let Ok((_s, _)) = up_listener.accept().await {
                hits2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let up = upstream(up_addr);
        let (dns, cache) = dns_no_records().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            handle_client(
                stream,
                ProtectionState::Up,
                &auth(),
                &policy_allow_example(),
                &up,
                &ConnectionPool::new(false),
                &dns,
                &cache,
                &limits(),
                &crate::observability::Metrics::new(),
            )
            .await
        });
        let rep = socks5_connect(addr, "alice", "secret", "example.com", 443).await;
        let outcome = server.await.expect("join");
        assert_ne!(rep, 0x00);
        assert!(matches!(outcome, HandleOutcome::Denied(_)));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(
            hits.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "upstream must not be contacted"
        );
    }
}
