use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::time::timeout;

#[derive(Debug, thiserror::Error)]
pub enum DnsError {
    #[error("dns io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("dns upstream timeout")]
    Timeout,
    #[error("dns message invalid: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct DnsForwarder {
    upstream: SocketAddr,
    timeout_dur: Duration,
}

impl DnsForwarder {
    pub fn new(upstream: SocketAddr, timeout_dur: Duration) -> Self {
        Self {
            upstream,
            timeout_dur,
        }
    }

    /// 转发单个 DNS 报文到受控上游；不回退到其他解析器。
    pub async fn forward(&self, query: &[u8]) -> Result<Vec<u8>, DnsError> {
        if query.len() < 12 {
            return Err(DnsError::Invalid("报文过短".to_string()));
        }
        let socket = UdpSocket::bind("0.0.0.0:0").await?;
        socket.connect(self.upstream).await?;
        socket.send(query).await?;
        let mut buf = vec![0_u8; 4096];
        let n = timeout(self.timeout_dur, socket.recv(&mut buf))
            .await
            .map_err(|_| DnsError::Timeout)??;
        buf.truncate(n);
        if buf.len() < 12 {
            return Err(DnsError::Invalid("上游响应过短".to_string()));
        }
        // 校验事务 ID 匹配
        if buf[0..2] != query[0..2] {
            return Err(DnsError::Invalid("事务 ID 不匹配".to_string()));
        }
        Ok(buf)
    }

    pub async fn serve_udp(
        &self,
        listen: SocketAddr,
        _cache: Arc<DnsCache>,
    ) -> Result<(), DnsError> {
        let socket = std::sync::Arc::new(UdpSocket::bind(listen).await?);
        let mut buf = vec![0_u8; 4096];
        loop {
            let (n, peer) = socket.recv_from(&mut buf).await?;
            let query = buf[..n].to_vec();
            let upstream = self.upstream;
            let timeout_dur = self.timeout_dur;
            let responder = std::sync::Arc::clone(&socket);
            tokio::spawn(async move {
                let fwd = DnsForwarder::new(upstream, timeout_dur);
                match fwd.forward(&query).await {
                    Ok(resp) => {
                        let _ = responder.send_to(&resp, peer).await;
                    }
                    Err(_) => {
                        // 不回退；不伪造响应。
                    }
                }
            });
        }
    }

    pub async fn serve_tcp(
        &self,
        listen: SocketAddr,
        _cache: Arc<DnsCache>,
    ) -> Result<(), DnsError> {
        let listener = tokio::net::TcpListener::bind(listen).await?;
        loop {
            let (mut stream, _) = listener.accept().await?;
            let upstream = self.upstream;
            let timeout_dur = self.timeout_dur;
            tokio::spawn(async move {
                let mut len_buf = [0_u8; 2];
                if tokio::io::AsyncReadExt::read_exact(&mut stream, &mut len_buf)
                    .await
                    .is_err()
                {
                    return;
                }
                let len = u16::from_be_bytes(len_buf) as usize;
                let mut query = vec![0_u8; len];
                if tokio::io::AsyncReadExt::read_exact(&mut stream, &mut query)
                    .await
                    .is_err()
                {
                    return;
                }
                let fwd = DnsForwarder::new(upstream, timeout_dur);
                if let Ok(resp) = fwd.forward(&query).await {
                    let l = (resp.len() as u16).to_be_bytes();
                    let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, &l).await;
                    let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, &resp).await;
                }
                // 失败不回退，不伪造响应
            });
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use tokio::net::UdpSocket;

    fn sample_query(id: u16) -> Vec<u8> {
        let mut q = vec![0; 12];
        q[0] = (id >> 8) as u8;
        q[1] = (id & 0xff) as u8;
        q[2] = 0x01; // RD
        q[5] = 0x01; // QDCOUNT
        q
    }

    #[tokio::test]
    async fn forwards_query_to_configured_upstream() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            let (n, peer) = upstream.recv_from(&mut buf).await.expect("recv");
            let mut resp = buf[..n].to_vec();
            resp[2] |= 0x80; // QR
            upstream.send_to(&resp, peer).await.expect("send");
        });

        let fwd = DnsForwarder::new(up_addr, Duration::from_secs(1));
        let q = sample_query(0x1234);
        let resp = fwd.forward(&q).await.expect("resp");
        assert_eq!(&resp[0..2], &q[0..2]);
        assert_eq!(resp[2] & 0x80, 0x80);
    }

    #[tokio::test]
    async fn timeout_when_upstream_does_not_respond() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            let _ = upstream.recv_from(&mut buf).await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let fwd = DnsForwarder::new(up_addr, Duration::from_millis(100));
        let err = fwd.forward(&sample_query(0x2222)).await.err();
        assert!(matches!(err, Some(DnsError::Timeout)));
    }

    #[tokio::test]
    async fn rejects_mismatched_transaction_id() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            let (n, peer) = upstream.recv_from(&mut buf).await.expect("recv");
            let mut resp = buf[..n].to_vec();
            resp[0] ^= 0xFF; // wrong id
            upstream.send_to(&resp, peer).await.expect("send");
        });

        let fwd = DnsForwarder::new(up_addr, Duration::from_secs(1));
        let err = fwd.forward(&sample_query(0x3333)).await.err();
        assert!(matches!(err, Some(DnsError::Invalid(_))));
    }

    fn sample_query_with_name(id: u16, name: &str) -> Vec<u8> {
        let mut q = vec![0; 12];
        q[0] = (id >> 8) as u8;
        q[1] = (id & 0xff) as u8;
        q[2] = 0x01;
        q[5] = 0x01;
        for label in name.split('.') {
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&1u16.to_be_bytes()); // A
        q.extend_from_slice(&1u16.to_be_bytes()); // IN
        q
    }

    #[tokio::test]
    async fn cache_is_partitioned_by_subject() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits2 = hits.clone();
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            loop {
                let (n, peer) = match upstream.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                hits2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut resp = buf[..n].to_vec();
                resp[2] |= 0x80;
                let _ = upstream.send_to(&resp, peer).await;
            }
        });

        let fwd = DnsForwarder::new(up_addr, Duration::from_secs(1));
        let cache = DnsCache::new(Duration::from_secs(60), 100);
        let q = sample_query_with_name(0x4444, "example.com");
        let a = SubjectId::new("alice").expect("s");
        let b = SubjectId::new("bob").expect("s");
        let _ = resolve_with_cache(&fwd, &cache, &a, &q).await.expect("a1");
        let _ = resolve_with_cache(&fwd, &cache, &a, &q).await.expect("a2");
        let _ = resolve_with_cache(&fwd, &cache, &b, &q).await.expect("b1");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2); // alice miss + bob miss
    }

    #[tokio::test]
    async fn resolve_failure_blocks_without_fallback() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            let _ = upstream.recv_from(&mut buf).await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let fwd = DnsForwarder::new(up_addr, Duration::from_millis(100));
        let cache = DnsCache::new(Duration::from_secs(60), 100);
        let a = SubjectId::new("alice").expect("s");
        let q = sample_query_with_name(0x5555, "example.com");
        let err = resolve_with_cache(&fwd, &cache, &a, &q).await.err();
        assert!(matches!(err, Some(DnsError::Timeout)));
    }

    #[test]
    fn cache_expires_ttl() {
        let cache = DnsCache::new(Duration::from_millis(1), 100);
        let key = DnsCacheKey {
            subject: SubjectId::new("alice").expect("s"),
            qname: "example.com".to_string(),
            qtype: 1,
        };
        cache.insert(key.clone(), vec![1, 2, 3]);
        std::thread::sleep(Duration::from_millis(5));
        assert!(cache.get(&key).is_none());
    }

    #[test]
    fn cache_capacity_bounded() {
        let cache = DnsCache::new(Duration::from_secs(60), 1);
        let a = SubjectId::new("alice").expect("s");
        let k1 = DnsCacheKey {
            subject: a.clone(),
            qname: "a.com".to_string(),
            qtype: 1,
        };
        let k2 = DnsCacheKey {
            subject: a,
            qname: "b.com".to_string(),
            qtype: 1,
        };
        cache.insert(k1.clone(), vec![1]);
        cache.insert(k2.clone(), vec![2]);
        // 容量为 1，至少 k2 存在，且总量不无界
        assert!(cache.get(&k2).is_some());
        let g = cache.inner.lock().unwrap();
        assert!(g.len() <= 1);
    }

    #[tokio::test]
    async fn tcp_forward_query() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 512];
            let (n, peer) = upstream.recv_from(&mut buf).await.expect("recv");
            let mut resp = buf[..n].to_vec();
            resp[2] |= 0x80;
            upstream.send_to(&resp, peer).await.expect("send");
        });

        let fwd = Arc::new(DnsForwarder::new(up_addr, Duration::from_secs(1)));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        drop(listener); // 让 serve_tcp 绑定
        let cache = Arc::new(DnsCache::new(Duration::from_secs(60), 100));
        let fwd2 = fwd.clone();
        tokio::spawn(async move {
            let _ = fwd2.serve_tcp(addr, cache).await;
        });
        tokio::time::sleep(Duration::from_millis(30)).await;

        let mut c = tokio::net::TcpStream::connect(addr).await.expect("connect");
        let q = sample_query(0x7777);
        let len = (q.len() as u16).to_be_bytes();
        tokio::io::AsyncWriteExt::write_all(&mut c, &len)
            .await
            .expect("len");
        tokio::io::AsyncWriteExt::write_all(&mut c, &q)
            .await
            .expect("q");
        let mut rlen = [0_u8; 2];
        tokio::io::AsyncReadExt::read_exact(&mut c, &mut rlen)
            .await
            .expect("rlen");
        let n = u16::from_be_bytes(rlen) as usize;
        let mut resp = vec![0_u8; n];
        tokio::io::AsyncReadExt::read_exact(&mut c, &mut resp)
            .await
            .expect("resp");
        assert_eq!(&resp[0..2], &q[0..2]);
    }
}

use crate::core::SubjectId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DnsCacheKey {
    pub subject: SubjectId,
    pub qname: String,
    pub qtype: u16,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    response: Vec<u8>,
    expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct DnsCache {
    inner: Arc<Mutex<HashMap<DnsCacheKey, CacheEntry>>>,
    ttl: Duration,
    max_entries: usize,
}

impl DnsCache {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            ttl,
            max_entries,
        }
    }

    pub fn get(&self, key: &DnsCacheKey) -> Option<Vec<u8>> {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = g.get(key) {
            if Instant::now() <= entry.expires_at {
                return Some(entry.response.clone());
            }
        }
        g.remove(key);
        None
    }

    pub fn insert(&self, key: DnsCacheKey, response: Vec<u8>) {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if g.len() >= self.max_entries {
            // 最小化逐出：清理过期项，否则移除任意一项
            let now = Instant::now();
            g.retain(|_, v| v.expires_at > now);
            if g.len() >= self.max_entries {
                if let Some(k) = g.keys().next().cloned() {
                    g.remove(&k);
                }
            }
        }
        g.insert(
            key,
            CacheEntry {
                response,
                expires_at: Instant::now() + self.ttl,
            },
        );
    }
}

/// 从 DNS query 中提取最小 qname/qtype（用于缓存键）；失败返回 None。
pub fn extract_question(query: &[u8]) -> Option<(String, u16)> {
    if query.len() < 12 {
        return None;
    }
    let qdcount = u16::from_be_bytes([query[4], query[5]]);
    if qdcount == 0 {
        return None;
    }
    let mut pos = 12usize;
    let mut labels: Vec<String> = Vec::new();
    loop {
        let len = *query.get(pos)? as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        if (len & 0xC0) != 0 {
            return None; // 压缩指针不在 question 起始处处理
        }
        let label = query.get(pos..pos + len)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        pos += len;
        if labels.len() > 64 {
            return None;
        }
    }
    let qtype = u16::from_be_bytes([*query.get(pos)?, *query.get(pos + 1)?]);
    Some((labels.join("."), qtype))
}

pub fn build_a_query(id: u16, name: &str) -> Vec<u8> {
    let mut q = vec![0_u8; 12];
    q[0] = (id >> 8) as u8;
    q[1] = (id & 0xff) as u8;
    q[2] = 0x01; // RD
    q[5] = 0x01; // QDCOUNT
    for label in name.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        q.push(bytes.len() as u8);
        q.extend_from_slice(bytes);
    }
    q.push(0);
    q.extend_from_slice(&1u16.to_be_bytes()); // A
    q.extend_from_slice(&1u16.to_be_bytes()); // IN
    q
}
pub async fn resolve_with_cache(
    forwarder: &DnsForwarder,
    cache: &DnsCache,
    subject: &SubjectId,
    query: &[u8],
) -> Result<Vec<u8>, DnsError> {
    let (qname, qtype) =
        extract_question(query).ok_or_else(|| DnsError::Invalid("question 无效".to_string()))?;
    let key = DnsCacheKey {
        subject: subject.clone(),
        qname,
        qtype,
    };
    if let Some(resp) = cache.get(&key) {
        return Ok(resp);
    }
    let resp = forwarder.forward(query).await?; // 失败则阻断，不回退
    cache.insert(key, resp.clone());
    Ok(resp)
}
