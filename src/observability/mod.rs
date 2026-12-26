use std::fmt;
use tracing_subscriber::EnvFilter;

pub fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

/// 对敏感值做脱敏，避免进入日志/错误信息。
pub fn redact(value: &str) -> Redacted<'_> {
    Redacted(value)
}

pub struct Redacted<'a>(&'a str);

impl fmt::Display for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let _ = self.0;
        f.write_str("[REDACTED]")
    }
}

impl fmt::Debug for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let _ = self.0;
        f.write_str("\"[REDACTED]\"")
    }
}

/// 用于日志字段名的简单白名单判断（防止误用敏感字段名）。
pub fn is_sensitive_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "password"
            | "token"
            | "secret"
            | "authorization"
            | "cookie"
            | "set-cookie"
            | "proxy-authorization"
            | "body"
            | "request_body"
            | "response_body"
            | "full_url"
            | "url"
            | "dns_query"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::sync::{Arc, Mutex};
    use tracing_subscriber::fmt::MakeWriter;

    #[derive(Clone, Default)]
    struct BufWriter(Arc<Mutex<Vec<u8>>>);

    struct Guard(Arc<Mutex<Vec<u8>>>);

    impl<'a> MakeWriter<'a> for BufWriter {
        type Writer = Guard;
        fn make_writer(&'a self) -> Self::Writer {
            Guard(Arc::clone(&self.0))
        }
    }

    impl io::Write for Guard {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut guard = self
                .0
                .lock()
                .map_err(|_| io::Error::other("lock poisoned"))?;
            guard.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn redact_hides_value() {
        let secret = "super-secret-password";
        let out = format!("{}", redact(secret));
        assert_eq!(out, "[REDACTED]");
        assert!(!out.contains(secret));
    }

    #[test]
    fn redact_debug_hides_value() {
        let secret = "token-123";
        let out = format!("{:?}", redact(secret));
        assert!(!out.contains(secret));
        assert!(out.contains("REDACTED"));
    }

    #[test]
    fn sensitive_key_detection() {
        assert!(is_sensitive_key("password"));
        assert!(is_sensitive_key("Authorization"));
        assert!(is_sensitive_key("full_url"));
        assert!(!is_sensitive_key("target_host"));
    }

    #[test]
    fn tracing_output_does_not_leak_redacted_secret() {
        let buf = BufWriter::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_ansi(false)
            .without_time()
            .finish();

        let secret = "my-secret-token";
        tracing::subscriber::with_default(subscriber, || {
            let redacted = redact(secret);
            tracing::info!(credential = %redacted, "auth failed");
        });

        let bytes = match buf.0.lock() {
            Ok(g) => g.clone(),
            Err(p) => p.into_inner().clone(),
        };
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(text.contains("[REDACTED]"));
        assert!(!text.contains(secret));
    }
}

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub auth_failures: AtomicU64,
    pub policy_denied: AtomicU64,
    pub dns_failures: AtomicU64,
    pub upstream_failures: AtomicU64,
    pub state_blocked: AtomicU64,
}

impl Metrics {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn inc_auth_failure(&self) {
        self.auth_failures.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_policy_denied(&self) {
        self.policy_denied.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_dns_failure(&self) {
        self.dns_failures.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_upstream_failure(&self) {
        self.upstream_failures.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_state_blocked(&self) {
        self.state_blocked.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            auth_failures: self.auth_failures.load(Ordering::Relaxed),
            policy_denied: self.policy_denied.load(Ordering::Relaxed),
            dns_failures: self.dns_failures.load(Ordering::Relaxed),
            upstream_failures: self.upstream_failures.load(Ordering::Relaxed),
            state_blocked: self.state_blocked.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricsSnapshot {
    pub auth_failures: u64,
    pub policy_denied: u64,
    pub dns_failures: u64,
    pub upstream_failures: u64,
    pub state_blocked: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataplaneSnapshot {
    pub tcp_flows: u64,
    pub tcp_denied: u64,
    pub udp_blocked: u64,
    pub other_blocked: u64,
    pub errors: u64,
}

pub fn status_json(
    state: crate::core::ProtectionState,
    metrics: &MetricsSnapshot,
    dataplane: &DataplaneSnapshot,
) -> String {
    let (state_str, ready) = match state {
        crate::core::ProtectionState::Up => ("up", true),
        crate::core::ProtectionState::Init => ("init", false),
        crate::core::ProtectionState::PolicyReady => ("policy_ready", false),
        crate::core::ProtectionState::Degraded => ("degraded", false),
        crate::core::ProtectionState::Blocked => ("blocked", false),
        crate::core::ProtectionState::Shutdown => ("shutdown", false),
    };
    format!(
        "{{\"state\":\"{}\",\"ready\":{},\"counters\":{{\"auth_failures\":{},\"policy_denied\":{},\"dns_failures\":{},\"upstream_failures\":{},\"state_blocked\":{}}},\"dataplane\":{{\"tcp_flows\":{},\"tcp_denied\":{},\"udp_blocked\":{},\"other_blocked\":{},\"errors\":{}}}}}",
        state_str,
        ready,
        metrics.auth_failures,
        metrics.policy_denied,
        metrics.dns_failures,
        metrics.upstream_failures,
        metrics.state_blocked,
        dataplane.tcp_flows,
        dataplane.tcp_denied,
        dataplane.udp_blocked,
        dataplane.other_blocked,
        dataplane.errors
    )
}

pub async fn serve_status(
    addr: std::net::SocketAddr,
    state: Arc<std::sync::RwLock<crate::core::ProtectionState>>,
    metrics: Arc<Metrics>,
    dataplane: Arc<crate::takeover::dataplane::DataplaneCounters>,
) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(addr = %addr, "observability 监听已启动");
    loop {
        let (mut stream, _) = listener.accept().await?;
        let st = state.clone();
        let m = metrics.clone();
        let dp_c = dataplane.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 1024];
            let n = match tokio::io::AsyncReadExt::read(&mut stream, &mut buf).await {
                Ok(n) => n,
                Err(_) => return,
            };
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let s = *st.read().unwrap_or_else(|e| e.into_inner());
            let snap = m.snapshot();
            let dp = crate::takeover::dataplane::DataplaneCounters::snapshot_from(&dp_c);
            let (code, body) = match path {
                "/healthz" => (
                    "200 OK",
                    format!(
                        "{{\"ok\":true,\"state\":\"{}\"}}",
                        match s {
                            crate::core::ProtectionState::Up => "up",
                            crate::core::ProtectionState::Init => "init",
                            crate::core::ProtectionState::PolicyReady => "policy_ready",
                            crate::core::ProtectionState::Degraded => "degraded",
                            crate::core::ProtectionState::Blocked => "blocked",
                            crate::core::ProtectionState::Shutdown => "shutdown",
                        }
                    ),
                ),
                "/readyz" => {
                    if s.can_forward_protected() {
                        ("200 OK", "{\"ready\":true}".to_string())
                    } else {
                        ("503 Service Unavailable", "{\"ready\":false}".to_string())
                    }
                }
                "/status" => ("200 OK", status_json(s, &snap, &dp)),
                _ => ("404 Not Found", "{\"error\":\"not_found\"}".to_string()),
            };
            let resp = format!("HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
            let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, resp.as_bytes()).await;
        });
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod serve_tests {
    use super::*;
    use std::sync::{Arc, RwLock};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    async fn http_get(addr: std::net::SocketAddr, path: &str) -> String {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = vec![0u8; 4096];
        let n = s.read(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf[..n]).to_string()
    }

    #[tokio::test]
    async fn status_endpoint_whitelist_and_ready() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let state = Arc::new(RwLock::new(crate::core::ProtectionState::Blocked));
        let m = Metrics::new();
        m.inc_policy_denied();
        let st = state.clone();
        let m2 = m.clone();
        let dp = crate::takeover::dataplane::DataplaneCounters::new();
        dp.udp_blocked
            .store(2, std::sync::atomic::Ordering::Relaxed);
        tokio::spawn(async move {
            let _ = serve_status(addr, st, m2, dp).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let resp = http_get(addr, "/status").await;
        assert!(resp.contains("200 OK"));
        assert!(resp.contains("\"ready\":false"));
        assert!(resp.contains("\"state\":\"blocked\""));
        assert!(resp.contains("\"policy_denied\":1"));
        assert!(!resp.contains("password"));
        let ready = http_get(addr, "/readyz").await;
        assert!(ready.contains("503"));
        let health = http_get(addr, "/healthz").await;
        assert!(health.contains("200 OK"));
    }
}
