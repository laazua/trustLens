use crate::core::{ProtectionState, SubjectId, TargetAddr};
use crate::observability::Metrics;
use crate::policy::PolicyEngine;
use crate::transport::Socks5Upstream;
use smoltcp::iface::{Config as IfaceConfig, Interface, SocketHandle, SocketSet};

use smoltcp::socket::tcp;
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Default)]
pub struct DataplaneCounters {
    pub tcp_flows: AtomicU64,
    pub tcp_denied: AtomicU64,
    pub udp_blocked: AtomicU64,
    pub other_blocked: AtomicU64,
    pub errors: AtomicU64,
}
impl DataplaneCounters {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn snapshot_from(c: &Self) -> crate::observability::DataplaneSnapshot {
        crate::observability::DataplaneSnapshot {
            tcp_flows: c.tcp_flows.load(Ordering::Relaxed),
            tcp_denied: c.tcp_denied.load(Ordering::Relaxed),
            udp_blocked: c.udp_blocked.load(Ordering::Relaxed),
            other_blocked: c.other_blocked.load(Ordering::Relaxed),
            errors: c.errors.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug)]
pub struct DataplaneHandle {
    pub ready: Arc<AtomicBool>,
    pub counters: Arc<DataplaneCounters>,
}
impl DataplaneHandle {
    pub fn not_ready() -> Self {
        Self {
            ready: Arc::new(AtomicBool::new(false)),
            counters: DataplaneCounters::new(),
        }
    }
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }
}

#[derive(Clone)]
pub struct DataplaneContext {
    pub policy: Arc<PolicyEngine>,
    pub upstream: Arc<Socks5Upstream>,
    pub dns_forwarder: Arc<crate::dns::DnsForwarder>,
    pub dns_cache: Arc<crate::dns::DnsCache>,
    pub metrics: Arc<Metrics>,
    pub subject: SubjectId,
    pub state: Arc<std::sync::RwLock<ProtectionState>>,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct FlowKey {
    src: SocketAddrV4,
    dst: SocketAddrV4,
}

fn parse_ipv4(pkt: &[u8]) -> Option<(u8, Ipv4Addr, Ipv4Addr, usize, usize)> {
    if pkt.len() < 20 {
        return None;
    }
    let ver_ihl = pkt[0];
    if ver_ihl >> 4 != 4 {
        return None;
    }
    let ihl = ((ver_ihl & 0x0f) as usize) * 4;
    if ihl < 20 || pkt.len() < ihl {
        return None;
    }
    let total = u16::from_be_bytes([pkt[2], pkt[3]]) as usize;
    if total < ihl || pkt.len() < total {
        return None;
    }
    let proto = pkt[9];
    let src = Ipv4Addr::new(pkt[12], pkt[13], pkt[14], pkt[15]);
    let dst = Ipv4Addr::new(pkt[16], pkt[17], pkt[18], pkt[19]);
    Some((proto, src, dst, ihl, total))
}
fn parse_tcp_ports(payload: &[u8]) -> Option<(u16, u16, u8)> {
    if payload.len() < 14 {
        return None;
    }
    Some((
        u16::from_be_bytes([payload[0], payload[1]]),
        u16::from_be_bytes([payload[2], payload[3]]),
        payload[13],
    ))
}
fn is_syn_only(flags: u8) -> bool {
    flags & 0x02 != 0 && flags & 0x10 == 0
}

#[derive(Debug, PartialEq, Eq)]
enum PktAction {
    Tcp(FlowKey, bool),
    DropUdpNon53(u16),
    DropOther(u8),
    Bad,
}

fn classify_packet(pkt: &[u8]) -> PktAction {
    let Some((proto, src, dst, ihl, total)) = parse_ipv4(pkt) else {
        return PktAction::Bad;
    };
    let payload = &pkt[ihl..total];
    match proto {
        17 => {
            let dport = if payload.len() >= 4 {
                u16::from_be_bytes([payload[2], payload[3]])
            } else {
                0
            };
            if dport == 53 {
                PktAction::DropUdpNon53(53)
            } else {
                PktAction::DropUdpNon53(dport)
            }
        }
        6 => {
            let Some((sport, dport, flags)) = parse_tcp_ports(payload) else {
                return PktAction::Bad;
            };
            PktAction::Tcp(
                FlowKey {
                    src: SocketAddrV4::new(src, sport),
                    dst: SocketAddrV4::new(dst, dport),
                },
                is_syn_only(flags),
            )
        }
        other => PktAction::DropOther(other),
    }
}

struct Flow {
    upstream: std::net::TcpStream,
    pending_to_upstream: VecDeque<u8>,
}

fn connect_upstream_blocking(
    ctx: &DataplaneContext,
    dst: SocketAddrV4,
) -> Result<std::net::TcpStream, String> {
    let st = *ctx.state.read().unwrap_or_else(|e| e.into_inner());
    st.guard_forward()
        .map_err(|_| "state blocked".to_string())?;
    let target = TargetAddr::ip(SocketAddr::V4(dst)).map_err(|e| e.to_string())?;
    let decision = ctx.policy.evaluate_target(&target);
    if !matches!(decision, crate::core::PolicyDecision::Allow { .. }) {
        return Err("policy denied".to_string());
    }
    let upstream_addr = ctx.upstream.addr();
    let mut stream =
        std::net::TcpStream::connect_timeout(&upstream_addr, Duration::from_millis(5000))
            .map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream
        .write_all(&[0x05, 0x01, 0x00])
        .map_err(|e| e.to_string())?;
    let mut choice = [0u8; 2];
    stream.read_exact(&mut choice).map_err(|e| e.to_string())?;
    if choice != [0x05, 0x00] {
        return Err("upstream auth".to_string());
    }
    let mut req = vec![0x05, 0x01, 0x00, 0x01];
    req.extend_from_slice(&dst.ip().octets());
    req.extend_from_slice(&dst.port().to_be_bytes());
    stream.write_all(&req).map_err(|e| e.to_string())?;
    let mut head = [0u8; 4];
    stream.read_exact(&mut head).map_err(|e| e.to_string())?;
    if head[1] != 0x00 {
        return Err(format!("upstream rep={}", head[1]));
    }
    match head[3] {
        0x01 => {
            let mut r = [0u8; 6];
            stream.read_exact(&mut r).map_err(|e| e.to_string())?;
        }
        0x03 => {
            let mut l = [0u8; 1];
            stream.read_exact(&mut l).map_err(|e| e.to_string())?;
            let mut r = vec![0u8; l[0] as usize + 2];
            stream.read_exact(&mut r).map_err(|e| e.to_string())?;
        }
        0x04 => {
            let mut r = [0u8; 18];
            stream.read_exact(&mut r).map_err(|e| e.to_string())?;
        }
        _ => return Err("bad atyp".to_string()),
    }
    let _ = stream.set_nonblocking(true);
    Ok(stream)
}

pub async fn run_tun_dataplane(
    tun_name: String,
    ctx: DataplaneContext,
    counters: Arc<DataplaneCounters>,
    ready: Arc<AtomicBool>,
) -> Result<(), String> {
    let name = tun_name.clone();
    tokio::task::spawn_blocking(move || run_loop(&name, ctx, counters, ready))
        .await
        .map_err(|e| format!("join: {e}"))?
}

fn run_loop(
    tun_name: &str,
    ctx: DataplaneContext,
    counters: Arc<DataplaneCounters>,
    ready: Arc<AtomicBool>,
) -> Result<(), String> {
    let mut config = tun::Configuration::default();
    config.name(tun_name).up().layer(tun::Layer::L3);
    let mut dev = tun::create(&config).map_err(|e| format!("tun open failed: {e}"))?;
    dev.set_nonblock()
        .map_err(|e| format!("tun nonblock: {e}"))?;

    let mut pending: VecDeque<Vec<u8>> = VecDeque::new();
    let mut tx_out: VecDeque<Vec<u8>> = VecDeque::new();

    struct Dev<'a> {
        pending: &'a mut VecDeque<Vec<u8>>,
        tx: &'a mut VecDeque<Vec<u8>>,
        mtu: usize,
    }
    struct Rx(Vec<u8>);
    struct Tx<'a>(&'a mut VecDeque<Vec<u8>>);
    impl smoltcp::phy::RxToken for Rx {
        fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
            f(&self.0)
        }
    }
    impl<'a> smoltcp::phy::TxToken for Tx<'a> {
        fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
            let mut buf = vec![0u8; len];
            let r = f(&mut buf);
            self.0.push_back(buf);
            r
        }
    }
    impl<'a> smoltcp::phy::Device for Dev<'a> {
        type RxToken<'b>
            = Rx
        where
            Self: 'b;
        type TxToken<'b>
            = Tx<'b>
        where
            Self: 'b;
        fn receive(
            &mut self,
            _ts: smoltcp::time::Instant,
        ) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
            let pkt = self.pending.pop_front()?;
            Some((Rx(pkt), Tx(self.tx)))
        }
        fn transmit(&mut self, _ts: smoltcp::time::Instant) -> Option<Self::TxToken<'_>> {
            Some(Tx(self.tx))
        }
        fn capabilities(&self) -> smoltcp::phy::DeviceCapabilities {
            let mut caps = smoltcp::phy::DeviceCapabilities::default();
            caps.medium = smoltcp::phy::Medium::Ip;
            caps.max_transmission_unit = self.mtu;
            caps
        }
    }

    let iface_cfg = IfaceConfig::new(HardwareAddress::Ip);
    let mut iface = Interface::new(
        iface_cfg,
        &mut Dev {
            pending: &mut pending,
            tx: &mut tx_out,
            mtu: 1500,
        },
        Instant::now(),
    );
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(IpCidr::new(IpAddress::v4(0, 0, 0, 0), 0));
    });
    let mut sockets = SocketSet::new(vec![]);
    let mut flows: HashMap<SocketHandle, Flow> = HashMap::new();
    let mut seen: HashMap<FlowKey, SocketHandle> = HashMap::new();

    ready.store(true, Ordering::Relaxed);
    {
        let mut g = ctx.state.write().unwrap_or_else(|e| e.into_inner());
        *g = ProtectionState::Up;
    }
    tracing::info!(tun = %tun_name, "TUN dataplane 已启动(2A)");
    // shortcut: upstream SOCKS5 connect is blocking inside the poll loop, limits concurrent new flows; upgrade to async per-flow connector when flow volume grows.

    let mut buf = [0u8; 65535];
    loop {
        // read from tun
        loop {
            match Read::read(&mut dev, &mut buf) {
                Ok(n) if n > 0 => {
                    let pkt = buf[..n].to_vec();
                    if let Some((proto, src, dst, ihl, total)) = parse_ipv4(&pkt) {
                        let payload = &pkt[ihl..total];
                        match proto {
                            17 => {
                                let dport = if payload.len() >= 4 {
                                    u16::from_be_bytes([payload[2], payload[3]])
                                } else {
                                    0
                                };
                                if dport != 53 {
                                    counters.udp_blocked.fetch_add(1, Ordering::Relaxed);
                                    ctx.metrics.inc_policy_denied();
                                    tracing::warn!(
                                        dport = dport,
                                        reason = "udp_non_53_blocked",
                                        "TUN dataplane 阻断UDP"
                                    );
                                }
                                continue;
                            }
                            6 => {
                                if let Some((sport, dport, flags)) = parse_tcp_ports(payload) {
                                    let key = FlowKey {
                                        src: SocketAddrV4::new(src, sport),
                                        dst: SocketAddrV4::new(dst, dport),
                                    };
                                    if is_syn_only(flags) && !seen.contains_key(&key) {
                                        let rx_buf = tcp::SocketBuffer::new(vec![0; 16384]);
                                        let tx_buf = tcp::SocketBuffer::new(vec![0; 16384]);
                                        let mut socket = tcp::Socket::new(rx_buf, tx_buf);
                                        let o = dst.octets();
                                        let local = smoltcp::wire::IpEndpoint::new(
                                            IpAddress::Ipv4(smoltcp::wire::Ipv4Address::new(
                                                o[0], o[1], o[2], o[3],
                                            )),
                                            dport,
                                        );
                                        if socket.listen(local).is_ok() {
                                            let handle = sockets.add(socket);
                                            counters.tcp_flows.fetch_add(1, Ordering::Relaxed);
                                            match connect_upstream_blocking(&ctx, key.dst) {
                                                Ok(up) => {
                                                    seen.insert(key.clone(), handle);
                                                    flows.insert(
                                                        handle,
                                                        Flow {
                                                            upstream: up,
                                                            pending_to_upstream: VecDeque::new(),
                                                        },
                                                    );
                                                }
                                                Err(e) => {
                                                    counters
                                                        .tcp_denied
                                                        .fetch_add(1, Ordering::Relaxed);
                                                    ctx.metrics.inc_upstream_failure();
                                                    tracing::warn!(subject = %ctx.subject, dst = %key.dst, error = %crate::observability::redact(&e), reason="upstream_connect_failed", "TUN TCP Fail Closed");
                                                    sockets.remove(handle);
                                                    continue;
                                                }
                                            }
                                        } else {
                                            counters.errors.fetch_add(1, Ordering::Relaxed);
                                        }
                                    }
                                }
                                pending.push_back(pkt);
                            }
                            _ => {
                                counters.other_blocked.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    } else {
                        counters.errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Ok(_) => break,
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(format!("tun read: {e}")),
            }
        }

        iface.poll(
            Instant::now(),
            &mut Dev {
                pending: &mut pending,
                tx: &mut tx_out,
                mtu: 1500,
            },
            &mut sockets,
        );
        // write tx packets to tun
        while let Some(pkt) = tx_out.pop_front() {
            let _ = Write::write_all(&mut dev, &pkt);
        }

        // relay bytes
        let handles: Vec<SocketHandle> = flows.keys().copied().collect();
        for h in handles {
            let Some(flow) = flows.get_mut(&h) else {
                continue;
            };
            let socket = sockets.get_mut::<tcp::Socket>(h);
            while socket.can_recv() {
                let mut got = Vec::new();
                let _ = socket.recv(|data| {
                    got.extend_from_slice(data);
                    (data.len(), ())
                });
                if got.is_empty() {
                    break;
                }
                flow.pending_to_upstream.extend(got);
            }
            while let Some(b) = flow.pending_to_upstream.pop_front() {
                match flow.upstream.write(&[b]) {
                    Ok(1) => {}
                    Ok(n) if n > 0 => {}
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        flow.pending_to_upstream.push_front(b);
                        break;
                    }
                    Err(_) => {
                        socket.abort();
                        break;
                    }
                    _ => {}
                }
            }
            if socket.can_send() {
                let mut rbuf = [0u8; 4096];
                match flow.upstream.read(&mut rbuf) {
                    Ok(0) => {
                        socket.close();
                    }
                    Ok(n) => {
                        let _ = socket.send_slice(&rbuf[..n]);
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => {
                        socket.close();
                    }
                }
            }
        }

        let closed: Vec<SocketHandle> = flows
            .keys()
            .copied()
            .filter(|h| {
                let s = sockets.get::<tcp::Socket>(*h);
                matches!(
                    s.state(),
                    tcp::State::Closed | tcp::State::TimeWait | tcp::State::CloseWait
                )
            })
            .collect();
        for h in closed {
            if sockets.get::<tcp::Socket>(h).state() == tcp::State::Closed
                || flows
                    .get(&h)
                    .map(|f| f.pending_to_upstream.is_empty())
                    .unwrap_or(true)
            {
                sockets.remove(h);
                if let Some(f) = flows.remove(&h) {
                    let k = seen.iter().find(|(_, v)| **v == h).map(|(k, _)| k.clone());
                    if let Some(k) = k {
                        seen.remove(&k);
                    }
                    drop(f);
                }
            }
        }
        if seen.len() > 10000 {
            seen.clear();
        }

        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ipv4_tcp_packet(src: [u8; 4], dst: [u8; 4], sport: u16, dport: u16, flags: u8) -> Vec<u8> {
        let mut p = vec![0u8; 40];
        p[0] = 0x45;
        p[2] = 0;
        p[3] = 40;
        p[9] = 6;
        p[12..16].copy_from_slice(&src);
        p[16..20].copy_from_slice(&dst);
        p[20..22].copy_from_slice(&sport.to_be_bytes());
        p[22..24].copy_from_slice(&dport.to_be_bytes());
        p[33] = flags;
        p
    }

    #[test]
    fn parse_ipv4_tcp_ok() {
        let pkt = ipv4_tcp_packet([10, 0, 0, 2], [93, 184, 216, 34], 12345, 443, 0x02);
        let (proto, src, dst, ihl, total) = parse_ipv4(&pkt).expect("parse");
        assert_eq!(proto, 6);
        assert_eq!(src, Ipv4Addr::new(10, 0, 0, 2));
        assert_eq!(dst, Ipv4Addr::new(93, 184, 216, 34));
        assert_eq!(ihl, 20);
        assert_eq!(total, 40);
        let (sport, dport, flags) = parse_tcp_ports(&pkt[ihl..total]).expect("tcp");
        assert_eq!(sport, 12345);
        assert_eq!(dport, 443);
        assert!(is_syn_only(flags));
    }

    #[test]
    fn malformed_packet_rejected() {
        assert!(parse_ipv4(&[0u8; 3]).is_none());
        let mut bad = ipv4_tcp_packet([1, 1, 1, 1], [2, 2, 2, 2], 1, 2, 0x02);
        bad[0] = 0x55;
        assert!(parse_ipv4(&bad).is_none());
    }

    #[test]
    fn udp_non_53_classified() {
        let mut p = vec![0u8; 28];
        p[0] = 0x45;
        p[2] = 0;
        p[3] = 28;
        p[9] = 17;
        p[12..16].copy_from_slice(&[10, 0, 0, 2]);
        p[16..20].copy_from_slice(&[8, 8, 8, 8]);
        p[20..22].copy_from_slice(&1234u16.to_be_bytes());
        p[22..24].copy_from_slice(&9999u16.to_be_bytes());
        assert_eq!(classify_packet(&p), PktAction::DropUdpNon53(9999));
    }

    #[test]
    fn deny_blocks_upstream_connect_no_listener() {
        let cfg = crate::config::Config::parse(
            r#"
[listen]
addr = "127.0.0.1:1080"
[auth]
[[auth.users]]
username = "u"
password = "p"
[upstream]
socks5_addr = "127.0.0.1:1"
[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#,
        )
        .expect("cfg");
        let policy =
            std::sync::Arc::new(crate::policy::PolicyEngine::from_config(&cfg.policy).expect("p"));
        let upstream = std::sync::Arc::new(crate::transport::Socks5Upstream::new(
            &cfg.upstream,
            std::time::Duration::from_millis(50),
        ));
        let dns_forwarder = std::sync::Arc::new(crate::dns::DnsForwarder::new(
            std::net::SocketAddr::from(([127, 0, 0, 1], 53)),
            std::time::Duration::from_secs(1),
        ));
        let dns_cache = std::sync::Arc::new(crate::dns::DnsCache::new(
            std::time::Duration::from_secs(60),
            10,
        ));
        let ctx = DataplaneContext {
            policy,
            upstream,
            dns_forwarder,
            dns_cache,
            metrics: crate::observability::Metrics::new(),
            subject: crate::core::SubjectId::new("takeover".to_string()).expect("s"),
            state: std::sync::Arc::new(std::sync::RwLock::new(crate::core::ProtectionState::Up)),
        };
        let dst = SocketAddrV4::new(Ipv4Addr::new(93, 184, 216, 34), 443);
        let err = connect_upstream_blocking(&ctx, dst).expect_err("policy deny");
        assert!(err.contains("policy denied"));
    }

    fn start_fake_socks5() -> std::net::SocketAddr {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut h = [0u8; 3];
                    if s.read_exact(&mut h).is_err() {
                        return;
                    }
                    let _ = s.write_all(&[0x05, 0x00]);
                    let mut req = [0u8; 4];
                    if s.read_exact(&mut req).is_err() {
                        return;
                    }
                    if req[3] == 0x01 {
                        let mut rest = [0u8; 6];
                        if s.read_exact(&mut rest).is_err() {
                            return;
                        }
                        let ip = std::net::Ipv4Addr::new(rest[0], rest[1], rest[2], rest[3]);
                        let port = u16::from_be_bytes([rest[4], rest[5]]);
                        if let Ok(mut upstream) = std::net::TcpStream::connect((ip, port)) {
                            let _ = s.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0]);
                            let mut buf = [0u8; 1024];
                            let _ = s.set_nonblocking(false);
                            let _ = upstream.set_nonblocking(false);
                            loop {
                                let mut b = [0u8; 1024];
                                match s.read(&mut b) {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        if upstream.write_all(&b[..n]).is_err() {
                                            break;
                                        }
                                    }
                                }
                                match upstream.read(&mut buf) {
                                    Ok(0) => {}
                                    Ok(n) => {
                                        let _ = s.write_all(&buf[..n]);
                                    }
                                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                                    Err(_) => break,
                                }
                            }
                        } else {
                            let _ = s.write_all(&[0x05, 0x05, 0x00, 0x01, 0, 0, 0, 0, 0, 0]);
                        }
                    } else {
                        let _ = s.write_all(&[0x05, 0x08, 0x00, 0x01, 0, 0, 0, 0, 0, 0]);
                    }
                });
            }
        });
        addr
    }

    #[test]
    fn allowlisted_flow_connects_upstream() {
        let target_l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let target_addr = target_l.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in target_l.incoming().flatten() {
                drop(s);
            }
        });
        let socks = start_fake_socks5();
        let cfg = crate::config::Config::parse(&format!(
            r#"
[listen]
addr = "127.0.0.1:1080"
[auth]
[[auth.users]]
username = "u"
password = "p"
[upstream]
socks5_addr = "{socks}"
[policy]
allow_targets = ["127.0.0.1:{port}"]
[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#,
            socks = socks,
            port = target_addr.port()
        ))
        .expect("cfg");
        let policy =
            std::sync::Arc::new(crate::policy::PolicyEngine::from_config(&cfg.policy).expect("p"));
        let upstream = std::sync::Arc::new(crate::transport::Socks5Upstream::new(
            &cfg.upstream,
            std::time::Duration::from_millis(1000),
        ));
        let dns_forwarder = std::sync::Arc::new(crate::dns::DnsForwarder::new(
            std::net::SocketAddr::from(([127, 0, 0, 1], 53)),
            std::time::Duration::from_secs(1),
        ));
        let dns_cache = std::sync::Arc::new(crate::dns::DnsCache::new(
            std::time::Duration::from_secs(60),
            10,
        ));
        let ctx = DataplaneContext {
            policy,
            upstream,
            dns_forwarder,
            dns_cache,
            metrics: crate::observability::Metrics::new(),
            subject: crate::core::SubjectId::new("takeover".to_string()).expect("s"),
            state: std::sync::Arc::new(std::sync::RwLock::new(crate::core::ProtectionState::Up)),
        };
        let dst = SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), target_addr.port());
        let s = connect_upstream_blocking(&ctx, dst).expect("allowed connect");
        drop(s);
    }

    #[test]
    fn fail_closed_when_state_blocked() {
        let cfg = crate::config::Config::parse(
            r#"
[listen]
addr = "127.0.0.1:1080"
[auth]
[[auth.users]]
username = "u"
password = "p"
[upstream]
socks5_addr = "127.0.0.1:1"
[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#,
        )
        .expect("cfg");
        let policy =
            std::sync::Arc::new(crate::policy::PolicyEngine::from_config(&cfg.policy).expect("p"));
        let upstream = std::sync::Arc::new(crate::transport::Socks5Upstream::new(
            &cfg.upstream,
            std::time::Duration::from_millis(50),
        ));
        let dns_forwarder = std::sync::Arc::new(crate::dns::DnsForwarder::new(
            std::net::SocketAddr::from(([127, 0, 0, 1], 53)),
            std::time::Duration::from_secs(1),
        ));
        let dns_cache = std::sync::Arc::new(crate::dns::DnsCache::new(
            std::time::Duration::from_secs(60),
            10,
        ));
        let ctx = DataplaneContext {
            policy,
            upstream,
            dns_forwarder,
            dns_cache,
            metrics: crate::observability::Metrics::new(),
            subject: crate::core::SubjectId::new("takeover".to_string()).expect("s"),
            state: std::sync::Arc::new(std::sync::RwLock::new(
                crate::core::ProtectionState::Blocked,
            )),
        };
        let dst = SocketAddrV4::new(Ipv4Addr::new(93, 184, 216, 34), 443);
        let err = connect_upstream_blocking(&ctx, dst).expect_err("blocked");
        assert!(err.contains("state blocked"));
    }
}
