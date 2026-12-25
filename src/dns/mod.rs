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

    fn sample_response_with_a(id: u16, name: &str, ip: [u8; 4]) -> Vec<u8> {
        let mut r = sample_query_with_name(id, name);
        // flags: QR + RD + RA, rcode 0
        r[2] = 0x81;
        r[3] = 0x80;
        // ancount = 1
        r[6] = 0x00;
        r[7] = 0x01;
        // answer: name pointer to 0x0c
        r.extend_from_slice(&[0xC0, 0x0C]);
        r.extend_from_slice(&1u16.to_be_bytes()); // type A
        r.extend_from_slice(&1u16.to_be_bytes()); // class IN
        r.extend_from_slice(&60u32.to_be_bytes()); // ttl
        r.extend_from_slice(&4u16.to_be_bytes()); // rdlen
        r.extend_from_slice(&ip);
        r
    }

    #[test]
    fn extract_first_a_success() {
        let resp = sample_response_with_a(0x1234, "example.com", [93, 184, 216, 34]);
        let ip = extract_first_a(&resp).expect("ip");
        assert_eq!(ip, std::net::Ipv4Addr::new(93, 184, 216, 34));
    }

    #[test]
    fn extract_first_a_no_answer() {
        let mut resp = sample_query_with_name(0x1234, "example.com");
        resp[2] = 0x81;
        resp[3] = 0x80; // NOERROR but no answers
        let err = extract_first_a(&resp).err();
        assert!(matches!(err, Some(DnsError::Invalid(_))));
    }

    #[test]
    fn extract_first_a_malformed() {
        let err = extract_first_a(&[1, 2, 3]).err();
        assert!(matches!(err, Some(DnsError::Invalid(_))));
    }

    #[tokio::test]
    async fn listener_does_not_reuse_proxy_subject_cache() {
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
        let fwd = Arc::new(DnsForwarder::new(up_addr, Duration::from_secs(1)));
        let cache = Arc::new(DnsCache::new(Duration::from_secs(60), 100));
        let a = SubjectId::new("alice").expect("s");
        let q = sample_query_with_name(0x9999, "example.com");
        let (qname, qtype) = extract_question(&q).expect("q");
        cache.insert(
            DnsCacheKey {
                subject: a,
                qname,
                qtype,
            },
            vec![9, 9, 9],
        );
        let listener = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let laddr = listener.local_addr().expect("addr");
        drop(listener);
        let f2 = fwd.clone();
        let c2 = cache.clone();
        tokio::spawn(async move {
            let _ = f2.serve_udp(laddr, c2).await;
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        let client = UdpSocket::bind("127.0.0.1:0").await.expect("c");
        client.send_to(&q, laddr).await.expect("send");
        let mut buf = [0_u8; 512];
        let _ = tokio::time::timeout(Duration::from_secs(1), client.recv_from(&mut buf))
            .await
            .expect("t")
            .expect("r");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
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

/// 从 DNS 响应中提取首个 A 记录地址；无可用地址返回错误。
pub fn extract_first_a(response: &[u8]) -> Result<std::net::Ipv4Addr, DnsError> {
    if response.len() < 12 {
        return Err(DnsError::Invalid("响应过短".to_string()));
    }
    let flags = u16::from_be_bytes([response[2], response[3]]);
    let rcode = flags & 0x000F;
    if rcode != 0 {
        return Err(DnsError::Invalid(format!("dns rcode={rcode}")));
    }
    let qdcount = u16::from_be_bytes([response[4], response[5]]) as usize;
    let ancount = u16::from_be_bytes([response[6], response[7]]) as usize;
    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_name(response, pos)?;
        pos = pos
            .checked_add(4)
            .ok_or_else(|| DnsError::Invalid("q overflow".to_string()))?;
    }
    for _ in 0..ancount {
        pos = skip_name(response, pos)?;
        if pos + 10 > response.len() {
            return Err(DnsError::Invalid("rr overrun".to_string()));
        }
        let rtype = u16::from_be_bytes([response[pos], response[pos + 1]]);
        let rdlen = u16::from_be_bytes([response[pos + 8], response[pos + 9]]) as usize;
        let rdata_pos = pos + 10;
        if rdata_pos + rdlen > response.len() {
            return Err(DnsError::Invalid("rdata overrun".to_string()));
        }
        if rtype == 1 && rdlen == 4 {
            let b: [u8; 4] = response[rdata_pos..rdata_pos + 4]
                .try_into()
                .map_err(|_| DnsError::Invalid("a record".to_string()))?;
            return Ok(std::net::Ipv4Addr::from(b));
        }
        pos = rdata_pos + rdlen;
    }
    Err(DnsError::Invalid("no A record".to_string()))
}

fn skip_name(msg: &[u8], mut pos: usize) -> Result<usize, DnsError> {
    let mut jumps = 0;
    loop {
        let len =
            *msg.get(pos)
                .ok_or_else(|| DnsError::Invalid("name overrun".to_string()))? as usize;
        if len == 0 {
            return Ok(pos + 1);
        }
        if (len & 0xC0) == 0xC0 {
            // compression pointer
            if pos + 1 >= msg.len() {
                return Err(DnsError::Invalid("ptr overrun".to_string()));
            }
            return Ok(pos + 2);
        }
        pos += 1 + len;
        jumps += 1;
        if jumps > 64 {
            return Err(DnsError::Invalid("name too long".to_string()));
        }
    }
}

pub fn extract_first_aaaa(response: &[u8]) -> Result<std::net::Ipv6Addr, DnsError> {
    if response.len() < 12 {
        return Err(DnsError::Invalid("响应过短".to_string()));
    }
    let flags = u16::from_be_bytes([response[2], response[3]]);
    let rcode = flags & 0x000F;
    if rcode != 0 {
        return Err(DnsError::Invalid(format!("dns rcode={rcode}")));
    }
    let qdcount = u16::from_be_bytes([response[4], response[5]]) as usize;
    let ancount = u16::from_be_bytes([response[6], response[7]]) as usize;
    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_name(response, pos)?;
        pos = pos
            .checked_add(4)
            .ok_or_else(|| DnsError::Invalid("q overflow".to_string()))?;
    }
    for _ in 0..ancount {
        pos = skip_name(response, pos)?;
        if pos + 10 > response.len() {
            return Err(DnsError::Invalid("rr overrun".to_string()));
        }
        let rtype = u16::from_be_bytes([response[pos], response[pos + 1]]);
        let rdlen = u16::from_be_bytes([response[pos + 8], response[pos + 9]]) as usize;
        let rdata_pos = pos + 10;
        if rdata_pos + rdlen > response.len() {
            return Err(DnsError::Invalid("rdata overrun".to_string()));
        }
        if rtype == 28 && rdlen == 16 {
            let b: [u8; 16] = response[rdata_pos..rdata_pos + 16]
                .try_into()
                .map_err(|_| DnsError::Invalid("aaaa record".to_string()))?;
            return Ok(std::net::Ipv6Addr::from(b));
        }
        pos = rdata_pos + rdlen;
    }
    Err(DnsError::Invalid("no AAAA record".to_string()))
}

pub fn build_aaaa_query(id: u16, name: &str) -> Vec<u8> {
    let mut q = vec![0_u8; 12];
    q[0] = (id >> 8) as u8;
    q[1] = (id & 0xff) as u8;
    q[2] = 0x01;
    q[5] = 0x01;
    for label in name.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        q.push(bytes.len() as u8);
        q.extend_from_slice(bytes);
    }
    q.push(0);
    q.extend_from_slice(&28u16.to_be_bytes()); // AAAA
    q.extend_from_slice(&1u16.to_be_bytes()); // IN
    q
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

/// V1: A 优先，无可用 A 再 AAAA；均走受控 DNS+缓存，失败则 Fail Closed。
pub async fn resolve_ip_v1(
    forwarder: &DnsForwarder,
    cache: &DnsCache,
    subject: &SubjectId,
    host: &str,
) -> Result<std::net::IpAddr, DnsError> {
    let q_a = build_a_query(0x1234, host);
    let a = resolve_with_cache(forwarder, cache, subject, &q_a).await;
    if let Ok(resp) = a {
        if let Ok(ip) = extract_first_a(&resp) {
            return Ok(std::net::IpAddr::V4(ip));
        }
    }
    let q_aaaa = build_aaaa_query(0x1235, host);
    let resp6 = resolve_with_cache(forwarder, cache, subject, &q_aaaa).await?;
    let ip6 = extract_first_aaaa(&resp6)?;
    Ok(std::net::IpAddr::V6(ip6))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod v1_tests {
    use super::*;
    use tokio::net::UdpSocket;

    fn build_response(id: u16, name: &str, rtype: u16, rdata: &[u8]) -> Vec<u8> {
        let mut q = build_a_query(id, name);
        if rtype == 28 {
            // patch qtype to AAAA
            let l = q.len();
            q[l - 4] = 0;
            q[l - 3] = 28;
        }
        let mut r = q.clone();
        r[2] = 0x81;
        r[3] = 0x80; // response, no error
        r[6] = 0;
        r[7] = 1; // ancount=1
                  // answer name pointer to question
        r.extend_from_slice(&[0xC0, 0x0C]);
        r.extend_from_slice(&rtype.to_be_bytes());
        r.extend_from_slice(&1u16.to_be_bytes()); // class IN
        r.extend_from_slice(&60u32.to_be_bytes()); // ttl
        r.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
        r.extend_from_slice(rdata);
        r
    }

    #[test]
    fn extract_aaaa_ok() {
        let ip: std::net::Ipv6Addr = "2001:db8::1".parse().unwrap();
        let resp = build_response(0x1, "example.com", 28, &ip.octets());
        let got = extract_first_aaaa(&resp).expect("aaaa");
        assert_eq!(got, ip);
    }

    #[test]
    fn extract_aaaa_no_record() {
        let resp = build_response(0x1, "example.com", 1, &[1, 2, 3, 4]);
        let err = extract_first_aaaa(&resp).expect_err("no aaaa");
        assert!(format!("{err}").contains("no AAAA"));
    }

    #[tokio::test]
    async fn v1_prefers_a_then_aaaa() {
        // upstream returns A for A query, AAAA for AAAA query
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 1500];
            loop {
                let (n, peer) = match upstream.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let q = &buf[..n];
                // detect qtype from end of question
                let qtype = u16::from_be_bytes([q[n - 4], q[n - 3]]);
                let name = "a.example";
                let resp = if qtype == 1 {
                    build_response(
                        u16::from_be_bytes([q[0], q[1]]),
                        name,
                        1,
                        &[93, 184, 216, 34],
                    )
                } else {
                    let ip: std::net::Ipv6Addr = "2001:db8::2".parse().unwrap();
                    build_response(u16::from_be_bytes([q[0], q[1]]), name, 28, &ip.octets())
                };
                let _ = upstream.send_to(&resp, peer).await;
            }
        });
        let fwd = DnsForwarder::new(up_addr, std::time::Duration::from_secs(1));
        let cache = DnsCache::new(std::time::Duration::from_secs(60), 100);
        let sid = SubjectId::new("u").unwrap();
        let ip = resolve_ip_v1(&fwd, &cache, &sid, "a.example")
            .await
            .expect("ip");
        assert_eq!(
            ip,
            std::net::IpAddr::V4(std::net::Ipv4Addr::new(93, 184, 216, 34))
        );
    }

    #[tokio::test]
    async fn v1_falls_back_to_aaaa() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 1500];
            loop {
                let (n, peer) = match upstream.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let q = &buf[..n];
                let qtype = u16::from_be_bytes([q[n - 4], q[n - 3]]);
                let name = "v6.example";
                let resp = if qtype == 1 {
                    // NOERROR but no A answer
                    let mut r = q.to_vec();
                    r[2] = 0x81;
                    r[3] = 0x80;
                    r[6] = 0;
                    r[7] = 0;
                    r
                } else {
                    let ip: std::net::Ipv6Addr = "2001:db8::9".parse().unwrap();
                    build_response(u16::from_be_bytes([q[0], q[1]]), name, 28, &ip.octets())
                };
                let _ = upstream.send_to(&resp, peer).await;
            }
        });
        let fwd = DnsForwarder::new(up_addr, std::time::Duration::from_secs(1));
        let cache = DnsCache::new(std::time::Duration::from_secs(60), 100);
        let sid = SubjectId::new("u").unwrap();
        let ip = resolve_ip_v1(&fwd, &cache, &sid, "v6.example")
            .await
            .expect("ip");
        assert_eq!(ip, "2001:db8::9".parse::<std::net::IpAddr>().unwrap());
    }

    #[tokio::test]
    async fn v1_fails_closed_when_both_missing() {
        let upstream = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let up_addr = upstream.local_addr().expect("addr");
        tokio::spawn(async move {
            let mut buf = [0_u8; 1500];
            loop {
                let (n, peer) = match upstream.recv_from(&mut buf).await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let q = &buf[..n];
                let mut r = q.to_vec();
                r[2] = 0x81;
                r[3] = 0x80;
                r[6] = 0;
                r[7] = 0; // no answers
                let _ = upstream.send_to(&r, peer).await;
            }
        });
        let fwd = DnsForwarder::new(up_addr, std::time::Duration::from_secs(1));
        let cache = DnsCache::new(std::time::Duration::from_secs(60), 100);
        let sid = SubjectId::new("u").unwrap();
        let err = resolve_ip_v1(&fwd, &cache, &sid, "none.example")
            .await
            .expect_err("must fail");
        let _ = err;
    }
}
