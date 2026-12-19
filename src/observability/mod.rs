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
