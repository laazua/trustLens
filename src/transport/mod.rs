use crate::config::UpstreamConfig;
use crate::core::TargetAddr;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("上游连接失败: {0}")]
    Connect(std::io::Error),
    #[error("上游超时")]
    Timeout,
    #[error("上游协议错误: {0}")]
    Protocol(String),
    #[error("上游拒绝连接: rep={0}")]
    Rejected(u8),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct Socks5Upstream {
    addr: SocketAddr,
    connect_timeout: Duration,
}

impl Socks5Upstream {
    pub fn new(config: &UpstreamConfig, connect_timeout: Duration) -> Self {
        Self {
            addr: config.socks5_addr,
            connect_timeout,
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub async fn connect(&self, target: &TargetAddr) -> Result<TcpStream, TransportError> {
        let mut stream = timeout(self.connect_timeout, TcpStream::connect(self.addr))
            .await
            .map_err(|_| TransportError::Timeout)?
            .map_err(TransportError::Connect)?;

        // greeting: no-auth
        stream.write_all(&[0x05, 0x01, 0x00]).await?;
        let mut choice = [0_u8; 2];
        timeout(self.connect_timeout, stream.read_exact(&mut choice))
            .await
            .map_err(|_| TransportError::Timeout)??;
        if choice != [0x05, 0x00] {
            return Err(TransportError::Protocol("上游不接受 no-auth".to_string()));
        }

        let mut req = vec![0x05, 0x01, 0x00];
        match target {
            TargetAddr::Domain { host, port } => {
                let bytes = host.as_bytes();
                if bytes.len() > 255 {
                    return Err(TransportError::Protocol("域名过长".to_string()));
                }
                req.push(0x03);
                req.push(bytes.len() as u8);
                req.extend_from_slice(bytes);
                req.extend_from_slice(&port.to_be_bytes());
            }
            TargetAddr::Ip(addr) => match addr {
                SocketAddr::V4(v4) => {
                    req.push(0x01);
                    req.extend_from_slice(&v4.ip().octets());
                    req.extend_from_slice(&v4.port().to_be_bytes());
                }
                SocketAddr::V6(v6) => {
                    req.push(0x04);
                    req.extend_from_slice(&v6.ip().octets());
                    req.extend_from_slice(&v6.port().to_be_bytes());
                }
            },
        }

        timeout(self.connect_timeout, stream.write_all(&req))
            .await
            .map_err(|_| TransportError::Timeout)??;

        let mut head = [0_u8; 4];
        timeout(self.connect_timeout, stream.read_exact(&mut head))
            .await
            .map_err(|_| TransportError::Timeout)??;
        if head[0] != 0x05 {
            return Err(TransportError::Protocol("上游响应版本错误".to_string()));
        }
        if head[1] != 0x00 {
            return Err(TransportError::Rejected(head[1]));
        }
        // consume bnd addr/port
        match head[3] {
            0x01 => {
                let mut rest = [0_u8; 4 + 2];
                stream.read_exact(&mut rest).await?;
            }
            0x03 => {
                let mut len = [0_u8; 1];
                stream.read_exact(&mut len).await?;
                let mut rest = vec![0_u8; len[0] as usize + 2];
                stream.read_exact(&mut rest).await?;
            }
            0x04 => {
                let mut rest = [0_u8; 16 + 2];
                stream.read_exact(&mut rest).await?;
            }
            _ => return Err(TransportError::Protocol("上游 atyp 错误".to_string())),
        }

        Ok(stream)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::config::UpstreamConfig;
    use tokio::net::TcpListener;

    async fn mock_socks5_ok() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.expect("accept");
            let mut buf = [0_u8; 3];
            s.read_exact(&mut buf).await.expect("greet");
            s.write_all(&[0x05, 0x00]).await.expect("choice");
            let mut head = [0_u8; 4];
            s.read_exact(&mut head).await.expect("head");
            // read rest based on atyp
            if head[3] == 0x01 {
                let mut rest = [0_u8; 6];
                s.read_exact(&mut rest).await.expect("rest");
            } else if head[3] == 0x03 {
                let mut len = [0_u8; 1];
                s.read_exact(&mut len).await.expect("len");
                let mut rest = vec![0_u8; len[0] as usize + 2];
                s.read_exact(&mut rest).await.expect("rest");
            }
            s.write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                .await
                .expect("resp");
        });
        addr
    }

    #[tokio::test]
    async fn connects_via_upstream() {
        let addr = mock_socks5_ok().await;
        let up = Socks5Upstream::new(
            &UpstreamConfig { socks5_addr: addr },
            Duration::from_secs(1),
        );
        let target = TargetAddr::domain("example.com", 443).expect("target");
        let res = up.connect(&target).await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn fails_when_upstream_unavailable() {
        // unused local port: bind then drop
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        drop(listener);
        let up = Socks5Upstream::new(
            &UpstreamConfig { socks5_addr: addr },
            Duration::from_millis(200),
        );
        let target = TargetAddr::domain("example.com", 443).expect("target");
        let err = up.connect(&target).await.err();
        assert!(matches!(err, Some(TransportError::Connect(_))));
    }

    #[tokio::test]
    async fn fails_on_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let (_s, _) = listener.accept().await.expect("accept");
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let up = Socks5Upstream::new(
            &UpstreamConfig { socks5_addr: addr },
            Duration::from_millis(100),
        );
        let target = TargetAddr::domain("example.com", 443).expect("target");
        let err = up.connect(&target).await.err();
        assert!(matches!(err, Some(TransportError::Timeout)));
    }

    #[test]
    fn pool_does_not_reuse_across_subjects() {
        let pool = ConnectionPool::new(true);
        let upstream: SocketAddr = "127.0.0.1:9000".parse().expect("addr");
        let key_a = ConnectionKey {
            subject: SubjectId::new("alice").expect("s"),
            target: "example.com:443".to_string(),
            upstream_addr: upstream,
        };
        let key_b = ConnectionKey {
            subject: SubjectId::new("bob").expect("s"),
            target: "example.com:443".to_string(),
            upstream_addr: upstream,
        };
        let lease_a = pool.acquire(key_a.clone());
        assert!(!lease_a._reused);
        pool.release(lease_a);
        let lease_b = pool.acquire(key_b);
        assert!(!lease_b._reused);
    }

    #[test]
    fn pool_reuses_only_for_same_subject_when_enabled() {
        let pool = ConnectionPool::new(true);
        let upstream: SocketAddr = "127.0.0.1:9000".parse().expect("addr");
        let key = ConnectionKey {
            subject: SubjectId::new("alice").expect("s"),
            target: "example.com:443".to_string(),
            upstream_addr: upstream,
        };
        let lease1 = pool.acquire(key.clone());
        assert!(!lease1._reused);
        pool.release(lease1);
        let lease2 = pool.acquire(key);
        assert!(lease2._reused);
    }

    #[test]
    fn pool_disabled_never_reuses() {
        let pool = ConnectionPool::new(false);
        let upstream: SocketAddr = "127.0.0.1:9000".parse().expect("addr");
        let key = ConnectionKey {
            subject: SubjectId::new("alice").expect("s"),
            target: "example.com:443".to_string(),
            upstream_addr: upstream,
        };
        let lease1 = pool.acquire(key.clone());
        pool.release(lease1);
        let lease2 = pool.acquire(key);
        assert!(!lease2._reused);
    }
}

use crate::core::SubjectId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConnectionKey {
    pub subject: SubjectId,
    pub target: String,
    pub upstream_addr: SocketAddr,
}

#[derive(Debug, Clone)]
pub struct ConnectionLease {
    pub key: ConnectionKey,
    pub _reused: bool,
}

#[derive(Debug, Default)]
struct PoolInner {
    idle: HashMap<ConnectionKey, usize>,
}

#[derive(Debug, Clone, Default)]
pub struct ConnectionPool {
    inner: Arc<Mutex<PoolInner>>,
    reuse_enabled: bool,
}

impl ConnectionPool {
    pub fn new(reuse_enabled: bool) -> Self {
        Self {
            inner: Arc::new(Mutex::new(PoolInner::default())),
            reuse_enabled,
        }
    }

    pub fn acquire(&self, key: ConnectionKey) -> ConnectionLease {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if self.reuse_enabled {
            if let Some(count) = g.idle.get_mut(&key) {
                if *count > 0 {
                    *count -= 1;
                    if *count == 0 {
                        g.idle.remove(&key);
                    }
                    return ConnectionLease { key, _reused: true };
                }
            }
        }
        ConnectionLease {
            key,
            _reused: false,
        }
    }

    pub fn release(&self, lease: ConnectionLease) {
        if !self.reuse_enabled {
            return;
        }
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        *g.idle.entry(lease.key).or_insert(0) += 1;
    }
}
