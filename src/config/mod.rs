use serde::Deserialize;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use thiserror::Error;

const DEFAULT_LISTEN_ADDR: &str = "127.0.0.1:1080";
const DEFAULT_DNS_LISTEN_ADDR: &str = "127.0.0.1:1053";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("读取配置文件失败: {path}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("解析 TOML 失败: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("配置校验失败: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub listen: ListenConfig,
    pub auth: AuthConfig,
    pub upstream: UpstreamConfig,
    pub dns: DnsConfig,
    #[serde(default)]
    pub policy: PolicyConfig,
    #[serde(default)]
    pub limits: LimitsConfig,
    #[serde(default)]
    pub takeover: TakeoverConfig,
    #[serde(default)]
    pub observability: ObservabilityConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListenConfig {
    #[serde(default = "default_listen_addr")]
    pub addr: SocketAddr,
    #[serde(default)]
    pub allow_non_loopback: bool,
}

impl Default for ListenConfig {
    fn default() -> Self {
        Self {
            addr: default_listen_addr(),
            allow_non_loopback: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthConfig {
    #[serde(default)]
    pub users: Vec<UserCredential>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserCredential {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for UserCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserCredential")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpstreamConfig {
    pub socks5_addr: SocketAddr,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsConfig {
    #[serde(default = "default_dns_listen_addr")]
    pub listen_addr: SocketAddr,
    pub upstream: SocketAddr,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PolicyConfig {
    /// 允许的目标，格式 "host:port" 或 "*.suffix:port"；空表示默认拒绝所有。
    #[serde(default)]
    pub allow_targets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitsConfig {
    #[serde(default = "default_max_connections")]
    pub max_connections: usize,
    #[serde(default = "default_handshake_timeout_ms")]
    pub handshake_timeout_ms: u64,
    #[serde(default = "default_idle_timeout_ms")]
    pub idle_timeout_ms: u64,
    #[serde(default = "default_connect_timeout_ms")]
    pub connect_timeout_ms: u64,
    #[serde(default = "default_dns_timeout_ms")]
    pub dns_timeout_ms: u64,
    #[serde(default = "default_dns_cache_ttl_secs")]
    pub dns_cache_ttl_secs: u64,
    #[serde(default = "default_dns_cache_max_entries")]
    pub dns_cache_max_entries: usize,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            max_connections: default_max_connections(),
            handshake_timeout_ms: default_handshake_timeout_ms(),
            idle_timeout_ms: default_idle_timeout_ms(),
            connect_timeout_ms: default_connect_timeout_ms(),
            dns_timeout_ms: default_dns_timeout_ms(),
            dns_cache_ttl_secs: default_dns_cache_ttl_secs(),
            dns_cache_max_entries: default_dns_cache_max_entries(),
        }
    }
}

fn default_listen_addr() -> SocketAddr {
    DEFAULT_LISTEN_ADDR
        .parse()
        .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 1080)))
}

fn default_dns_listen_addr() -> SocketAddr {
    DEFAULT_DNS_LISTEN_ADDR
        .parse()
        .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 1053)))
}

const fn default_max_connections() -> usize {
    1024
}
const fn default_handshake_timeout_ms() -> u64 {
    5_000
}
const fn default_idle_timeout_ms() -> u64 {
    300_000
}
const fn default_connect_timeout_ms() -> u64 {
    10_000
}
const fn default_dns_timeout_ms() -> u64 {
    3_000
}
const fn default_dns_cache_ttl_secs() -> u64 {
    60
}
const fn default_dns_cache_max_entries() -> usize {
    1024
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let content = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&content)
    }

    pub fn parse(content: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(content)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        validate_loopback_addr(
            "listen.addr",
            self.listen.addr,
            self.listen.allow_non_loopback,
        )?;
        validate_loopback_addr(
            "dns.listen_addr",
            self.dns.listen_addr,
            false, // DNS 转发器同样默认仅本地回环
        )?;

        if self.auth.users.is_empty() {
            return Err(ConfigError::Validation(
                "auth.users 不能为空，M1 必须配置至少一个凭据".to_string(),
            ));
        }
        for (idx, user) in self.auth.users.iter().enumerate() {
            if user.username.trim().is_empty() {
                return Err(ConfigError::Validation(format!(
                    "auth.users[{idx}].username 不能为空"
                )));
            }
            if user.password.is_empty() {
                return Err(ConfigError::Validation(format!(
                    "auth.users[{idx}].password 不能为空"
                )));
            }
        }

        if self.upstream.socks5_addr.port() == 0 {
            return Err(ConfigError::Validation(
                "upstream.socks5_addr 端口无效".to_string(),
            ));
        }
        if self.dns.upstream.port() == 0 {
            return Err(ConfigError::Validation("dns.upstream 端口无效".to_string()));
        }

        validate_positive("limits.max_connections", self.limits.max_connections)?;
        validate_positive_u64(
            "limits.handshake_timeout_ms",
            self.limits.handshake_timeout_ms,
        )?;
        validate_positive_u64("limits.idle_timeout_ms", self.limits.idle_timeout_ms)?;
        validate_positive_u64("limits.connect_timeout_ms", self.limits.connect_timeout_ms)?;
        validate_positive_u64("limits.dns_timeout_ms", self.limits.dns_timeout_ms)?;
        validate_positive_u64("limits.dns_cache_ttl_secs", self.limits.dns_cache_ttl_secs)?;
        validate_positive(
            "limits.dns_cache_max_entries",
            self.limits.dns_cache_max_entries,
        )?;
        self.takeover.validate()?;
        self.observability.validate()?;

        Ok(())
    }
}

fn validate_loopback_addr(
    field: &str,
    addr: SocketAddr,
    allow_non_loopback: bool,
) -> Result<(), ConfigError> {
    if !allow_non_loopback && !is_loopback_ip(addr.ip()) {
        return Err(ConfigError::Validation(format!(
            "{field} 为非回环地址 {addr}，但未显式允许非回环监听"
        )));
    }
    Ok(())
}

const fn is_loopback_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback(),
    }
}

fn validate_positive(field: &str, value: usize) -> Result<(), ConfigError> {
    if value == 0 {
        return Err(ConfigError::Validation(format!("{field} 必须大于 0")));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeoverConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub selectors: TakeoverSelectors,
    #[serde(default)]
    pub exemptions: TakeoverExemptions,
    #[serde(default)]
    pub dns_redirect: DnsRedirectConfig,
    #[serde(default = "default_takeover_subject")]
    pub subject: String,
    #[serde(default = "default_tun_name")]
    pub tun_name: String,
    #[serde(default = "default_tun_addr")]
    pub tun_addr: String,
    #[serde(default = "default_tun_mtu")]
    pub tun_mtu: u16,
    #[serde(default = "default_route_table")]
    pub route_table: u32,
    #[serde(default = "default_fwmark")]
    pub fwmark: u32,
}

impl Default for TakeoverConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            selectors: TakeoverSelectors::default(),
            exemptions: TakeoverExemptions::default(),
            dns_redirect: DnsRedirectConfig::default(),
            subject: default_takeover_subject(),
            tun_name: default_tun_name(),
            tun_addr: default_tun_addr(),
            tun_mtu: default_tun_mtu(),
            route_table: default_route_table(),
            fwmark: default_fwmark(),
        }
    }
}

fn default_takeover_subject() -> String {
    "takeover-subject".to_string()
}
fn default_tun_name() -> String {
    "tl0".to_string()
}
fn default_tun_addr() -> String {
    "10.77.0.1/30".to_string()
}
const fn default_tun_mtu() -> u16 {
    1500
}
const fn default_route_table() -> u32 {
    100
}
const fn default_fwmark() -> u32 {
    1
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TakeoverSelectors {
    #[serde(default)]
    pub uids: Vec<u32>,
    #[serde(default)]
    pub cgroups: Vec<String>,
    #[serde(default)]
    pub fwmarks: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TakeoverExemptions {
    #[serde(default)]
    pub ports: Vec<u16>,
    #[serde(default)]
    pub cidrs: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsRedirectConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_dns_redirect_port")]
    pub listen_port: u16,
    #[serde(default = "default_true")]
    pub block_dot: bool,
}

impl Default for DnsRedirectConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            listen_port: default_dns_redirect_port(),
            block_dot: true,
        }
    }
}

const fn default_true() -> bool {
    true
}
const fn default_dns_redirect_port() -> u16 {
    1053
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservabilityConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_obs_addr")]
    pub listen_addr: SocketAddr,
    #[serde(default)]
    pub allow_non_loopback: bool,
}

fn default_obs_addr() -> SocketAddr {
    SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 9090))
}

impl Default for ObservabilityConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            listen_addr: default_obs_addr(),
            allow_non_loopback: false,
        }
    }
}

impl ObservabilityConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        if !self.enabled {
            return Ok(());
        }
        if !self.listen_addr.ip().is_loopback() && !self.allow_non_loopback {
            return Err(ConfigError::Validation(
                "observability.listen_addr 非回环地址需显式设置 allow_non_loopback=true"
                    .to_string(),
            ));
        }
        Ok(())
    }
}

impl TakeoverConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        if !self.enabled {
            return Ok(());
        }
        if self.selectors.uids.is_empty()
            && self.selectors.cgroups.is_empty()
            && self.selectors.fwmarks.is_empty()
        {
            return Err(ConfigError::Validation(
                "takeover.enabled=true 但未配置任何 selector(uid/cgroup/fwmark)".to_string(),
            ));
        }
        for c in &self.selectors.cgroups {
            if c.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "takeover.selectors.cgroups 含空值".to_string(),
                ));
            }
        }
        if self.dns_redirect.enabled && self.dns_redirect.listen_port == 0 {
            return Err(ConfigError::Validation(
                "takeover.dns_redirect.listen_port 无效".to_string(),
            ));
        }
        for cidr in &self.exemptions.cidrs {
            if cidr.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "takeover.exemptions.cidrs 含空值".to_string(),
                ));
            }
        }
        if self.subject.trim().is_empty() {
            return Err(ConfigError::Validation(
                "takeover.subject 不能为空".to_string(),
            ));
        }
        if self.tun_name.trim().is_empty()
            || self.tun_name.contains('/')
            || self.tun_name.contains(' ')
        {
            return Err(ConfigError::Validation(
                "takeover.tun_name 无效".to_string(),
            ));
        }
        validate_cidr("takeover.tun_addr", &self.tun_addr)?;
        if self.tun_mtu < 576 {
            return Err(ConfigError::Validation(
                "takeover.tun_mtu 必须 >= 576".to_string(),
            ));
        }
        if self.route_table == 0 {
            return Err(ConfigError::Validation(
                "takeover.route_table 必须 > 0".to_string(),
            ));
        }
        if self.fwmark == 0 {
            return Err(ConfigError::Validation(
                "takeover.fwmark 必须 > 0".to_string(),
            ));
        }
        Ok(())
    }
}

fn validate_cidr(field: &str, value: &str) -> Result<(), ConfigError> {
    let (ip, prefix) = value
        .split_once('/')
        .ok_or_else(|| ConfigError::Validation(format!("{field} 必须是 CIDR")))?;
    ip.parse::<std::net::IpAddr>()
        .map_err(|_| ConfigError::Validation(format!("{field} IP 无效")))?;
    let p: u8 = prefix
        .parse()
        .map_err(|_| ConfigError::Validation(format!("{field} prefix 无效")))?;
    let max = if ip
        .parse::<std::net::IpAddr>()
        .map(|a| a.is_ipv4())
        .unwrap_or(false)
    {
        32
    } else {
        128
    };
    if p > max {
        return Err(ConfigError::Validation(format!("{field} prefix 超范围")));
    }
    Ok(())
}

fn validate_positive_u64(field: &str, value: u64) -> Result<(), ConfigError> {
    if value == 0 {
        return Err(ConfigError::Validation(format!("{field} 必须大于 0")));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn base_toml() -> &'static str {
        r#"
[listen]
addr = "127.0.0.1:1080"

[auth]
[[auth.users]]
username = "alice"
password = "secret"

[upstream]
socks5_addr = "127.0.0.1:9000"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#
    }

    #[test]
    fn parse_valid_config() {
        let cfg = Config::parse(base_toml());
        assert!(cfg.is_ok());
    }

    #[test]
    fn reject_non_loopback_without_explicit_allow() {
        let input = r#"
[listen]
addr = "0.0.0.0:1080"

[auth]
[[auth.users]]
username = "alice"
password = "secret"

[upstream]
socks5_addr = "127.0.0.1:9000"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#;
        let err = match Config::parse(input) {
            Ok(_) => panic!("应拒绝非回环监听"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("listen.addr"));
    }

    #[test]
    fn allow_non_loopback_when_explicit() {
        let input = r#"
[listen]
addr = "0.0.0.0:1080"
allow_non_loopback = true

[auth]
[[auth.users]]
username = "alice"
password = "secret"

[upstream]
socks5_addr = "127.0.0.1:9000"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#;
        assert!(Config::parse(input).is_ok());
    }

    #[test]
    fn reject_missing_upstream() {
        let input = r#"
[listen]
addr = "127.0.0.1:1080"

[auth]
[[auth.users]]
username = "alice"
password = "secret"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#;
        let err = match Config::parse(input) {
            Ok(_) => panic!("缺少 upstream 应失败"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("upstream") || err.to_string().contains("missing field"));
    }

    #[test]
    fn reject_empty_credentials() {
        let input = r#"
[listen]
addr = "127.0.0.1:1080"

[auth]
[[auth.users]]
username = ""
password = "secret"

[upstream]
socks5_addr = "127.0.0.1:9000"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#;
        let err = match Config::parse(input) {
            Ok(_) => panic!("空用户名应失败"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("username"));
    }

    #[test]
    fn reject_empty_users() {
        let input = r#"
[listen]
addr = "127.0.0.1:1080"

[auth]
users = []

[upstream]
socks5_addr = "127.0.0.1:9000"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#;
        let err = match Config::parse(input) {
            Ok(_) => panic!("空用户列表应失败"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("auth.users"));
    }

    #[test]
    fn credential_debug_redacts_password() {
        let c = UserCredential {
            username: "alice".to_string(),
            password: "super-secret".to_string(),
        };
        let s = format!("{c:?}");
        assert!(s.contains("alice"));
        assert!(s.contains("[REDACTED]"));
        assert!(!s.contains("super-secret"));
    }

    fn base_cfg() -> &'static str {
        r#"
[listen]
addr = "127.0.0.1:1080"

[auth]
[[auth.users]]
username = "u"
password = "p"

[upstream]
socks5_addr = "127.0.0.1:9000"

[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#
    }

    #[test]
    fn takeover_defaults_disabled() {
        let cfg = Config::parse(base_cfg()).expect("parse");
        assert!(!cfg.takeover.enabled);
    }

    #[test]
    fn takeover_enabled_requires_selector() {
        let input = format!("{}\n[takeover]\nenabled = true\n", base_cfg());
        let err = match Config::parse(&input) {
            Ok(_) => panic!("应失败"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("selector"));
    }

    #[test]
    fn takeover_enabled_with_uid_selector_ok() {
        let input = format!(
            "{}\n[takeover]\nenabled = true\n[takeover.selectors]\nuids = [1000]\n",
            base_cfg()
        );
        let cfg = Config::parse(&input).expect("parse");
        assert!(cfg.takeover.enabled);
        assert_eq!(cfg.takeover.selectors.uids, vec![1000]);
    }

    #[test]
    fn takeover_rejects_empty_cgroup() {
        let input = format!(
            "{}\n[takeover]\nenabled = true\n[takeover.selectors]\ncgroups = [\"\"]\n",
            base_cfg()
        );
        let err = match Config::parse(&input) {
            Ok(_) => panic!("应失败"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("cgroups"));
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod obs_tests {
    use super::*;
    #[test]
    fn observability_non_loopback_rejected() {
        let c = ObservabilityConfig {
            enabled: true,
            listen_addr: "0.0.0.0:9090".parse().unwrap(),
            allow_non_loopback: false,
        };
        let err = c.validate().expect_err("must reject");
        assert!(err.to_string().contains("非回环"));
    }
    #[test]
    fn observability_loopback_ok() {
        let c = ObservabilityConfig {
            enabled: true,
            listen_addr: "127.0.0.1:9090".parse().unwrap(),
            allow_non_loopback: false,
        };
        assert!(c.validate().is_ok());
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod takeover_cfg_tests {
    use super::*;
    fn base() -> Config {
        Config::parse(
            r#"
[listen]
addr = "127.0.0.1:1080"
[auth]
[[auth.users]]
username = "u"
password = "p"
[upstream]
socks5_addr = "127.0.0.1:9000"
[dns]
listen_addr = "127.0.0.1:1053"
upstream = "1.1.1.1:53"
"#,
        )
        .expect("base")
    }
    #[test]
    fn takeover_defaults_ok() {
        let c = base();
        assert!(!c.takeover.enabled);
        assert_eq!(c.takeover.tun_name, "tl0");
        assert_eq!(c.takeover.tun_mtu, 1500);
    }
    #[test]
    fn takeover_rejects_bad_cidr() {
        let mut c = base();
        c.takeover.enabled = true;
        c.takeover.selectors.uids = vec![1000];
        c.takeover.tun_addr = "bad".to_string();
        let e = c.takeover.validate().expect_err("bad cidr");
        assert!(e.to_string().contains("CIDR") || e.to_string().contains("tun_addr"));
    }
    #[test]
    fn takeover_rejects_bad_mtu_and_empty_subject() {
        let mut c = base();
        c.takeover.enabled = true;
        c.takeover.selectors.uids = vec![1000];
        c.takeover.tun_mtu = 100;
        assert!(c.takeover.validate().is_err());
        c.takeover.tun_mtu = 1500;
        c.takeover.subject = "".to_string();
        assert!(c.takeover.validate().is_err());
    }
}
