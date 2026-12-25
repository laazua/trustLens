use serde::{Deserialize, Serialize};

pub mod dataplane;
pub mod exec;
pub mod nft;
pub mod tun;

pub const CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HelperAction {
    Apply,
    Rollback,
    Status,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HelperRequest {
    pub version: u32,
    pub action: HelperAction,
    /// Opaque config payload for apply; ignored for status/rollback.
    #[serde(default)]
    pub config: Option<TakeoverApplyConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TakeoverApplyConfig {
    #[serde(default)]
    pub uids: Vec<u32>,
    #[serde(default)]
    pub cgroups: Vec<String>,
    #[serde(default)]
    pub fwmarks: Vec<u32>,
    #[serde(default)]
    pub exempt_ports: Vec<u16>,
    #[serde(default)]
    pub dns_redirect_port: u16,
    #[serde(default)]
    pub block_dot: bool,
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
    #[serde(default = "default_subject")]
    pub subject: String,
}

impl Default for TakeoverApplyConfig {
    fn default() -> Self {
        Self {
            uids: vec![],
            cgroups: vec![],
            fwmarks: vec![],
            exempt_ports: vec![],
            dns_redirect_port: 1053,
            block_dot: true,
            tun_name: default_tun_name(),
            tun_addr: default_tun_addr(),
            tun_mtu: 1500,
            route_table: 100,
            fwmark: 1,
            subject: default_subject(),
        }
    }
}
fn default_tun_name() -> String {
    "tl0".to_string()
}
fn default_tun_addr() -> String {
    "10.77.0.1/30".to_string()
}
fn default_tun_mtu() -> u16 {
    1500
}
fn default_route_table() -> u32 {
    100
}
fn default_fwmark() -> u32 {
    1
}
fn default_subject() -> String {
    "takeover-subject".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HelperResult {
    Ok,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HelperResponse {
    pub version: u32,
    pub result: HelperResult,
    pub message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ContractError {
    #[error("json 无效: {0}")]
    Json(#[from] serde_json::Error),
    #[error("不支持的版本: {0}")]
    Version(u32),
    #[error("apply 缺少 config")]
    MissingConfig,
    #[error("config 无效: {0}")]
    InvalidConfig(String),
}

impl HelperRequest {
    pub fn parse_json(input: &str) -> Result<Self, ContractError> {
        let req: Self = serde_json::from_str(input)?;
        req.validate()?;
        Ok(req)
    }

    pub fn validate(&self) -> Result<(), ContractError> {
        if self.version != CONTRACT_VERSION {
            return Err(ContractError::Version(self.version));
        }
        if self.action == HelperAction::Apply {
            let cfg = self.config.as_ref().ok_or(ContractError::MissingConfig)?;
            if cfg.uids.is_empty() && cfg.cgroups.is_empty() && cfg.fwmarks.is_empty() {
                return Err(ContractError::InvalidConfig("selector 为空".to_string()));
            }
            if cfg.dns_redirect_port == 0 {
                return Err(ContractError::InvalidConfig(
                    "dns_redirect_port 无效".to_string(),
                ));
            }
            if cfg.tun_name.trim().is_empty() || cfg.tun_name.contains('/') {
                return Err(ContractError::InvalidConfig("tun_name 无效".to_string()));
            }
            if cfg.tun_mtu < 576 {
                return Err(ContractError::InvalidConfig("tun_mtu 无效".to_string()));
            }
            if cfg.route_table == 0 || cfg.fwmark == 0 {
                return Err(ContractError::InvalidConfig(
                    "route/fwmark 无效".to_string(),
                ));
            }
            if cfg.subject.trim().is_empty() {
                return Err(ContractError::InvalidConfig("subject 为空".to_string()));
            }
            if !cfg.tun_addr.contains('/') {
                return Err(ContractError::InvalidConfig("tun_addr 无效".to_string()));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecMode {
    DryRefuse,
    Authorized,
}

fn exec_authorized() -> bool {
    std::env::var("TRUSTLENS_TAKEOVER_EXEC").ok().as_deref() == Some("authorized")
}

/// 最小权限入口：默认拒绝宿主机网络变更；仅显式授权路径可执行白名单动作。
pub fn handle_request(req: &HelperRequest, mode: ExecMode) -> HelperResponse {
    match req.action {
        HelperAction::Status => {
            tracing::info!(action = "status", "takeover helper");
            let s = nft::status_in_current_netns();
            HelperResponse {
                version: CONTRACT_VERSION,
                result: HelperResult::Ok,
                message: if s.ok {
                    format!(
                        "status: applied ({})",
                        s.message.lines().next().unwrap_or("ok")
                    )
                } else {
                    "status: not applied".to_string()
                },
            }
        }
        HelperAction::Apply => {
            if mode != ExecMode::Authorized {
                tracing::warn!(action = "apply", "takeover helper refused (not authorized)");
                return HelperResponse { version: CONTRACT_VERSION, result: HelperResult::Error, message: "apply refused: explicit authorized execution required (set TRUSTLENS_TAKEOVER_EXEC=authorized)".to_string() };
            }
            let Some(cfg) = &req.config else {
                return HelperResponse {
                    version: CONTRACT_VERSION,
                    result: HelperResult::Error,
                    message: "apply missing config".to_string(),
                };
            };
            tracing::info!(action = "apply", "takeover helper executing");
            match apply_authorized(cfg) {
                Ok(msg) => HelperResponse {
                    version: CONTRACT_VERSION,
                    result: HelperResult::Ok,
                    message: msg,
                },
                Err(msg) => {
                    tracing::error!(action = "apply", reason = %msg, "apply failed, rolled back");
                    HelperResponse {
                        version: CONTRACT_VERSION,
                        result: HelperResult::Error,
                        message: msg,
                    }
                }
            }
        }
        HelperAction::Rollback => {
            if mode != ExecMode::Authorized {
                tracing::info!(action = "rollback", "takeover helper dry rollback");
                return HelperResponse {
                    version: CONTRACT_VERSION,
                    result: HelperResult::Ok,
                    message: "rollback: no-op (not authorized execution mode)".to_string(),
                };
            }
            tracing::info!(action = "rollback", "takeover helper executing rollback");
            let msg = rollback_authorized(None);
            HelperResponse {
                version: CONTRACT_VERSION,
                result: HelperResult::Ok,
                message: msg,
            }
        }
    }
}

fn apply_authorized(cfg: &TakeoverApplyConfig) -> Result<String, String> {
    if cfg.tun_name.trim().is_empty() {
        return Err("invalid tun_name".to_string());
    }
    let _ = rollback_authorized(Some(cfg));
    let t = tun::create_tun(&cfg.tun_name);
    if !t.ok {
        let _ = rollback_authorized(Some(cfg));
        return Err(format!("tun create failed: {}", t.message));
    }
    let up = tun::up_tun(&cfg.tun_name, &cfg.tun_addr);
    if !up.ok {
        let _ = rollback_authorized(Some(cfg));
        return Err(format!("tun up failed: {}", up.message));
    }
    let rt = tun::add_fwmark_route(cfg.route_table, cfg.fwmark, &cfg.tun_name);
    if !rt.ok {
        let _ = rollback_authorized(Some(cfg));
        return Err(format!("route failed: {}", rt.message));
    }
    let nf = nft::apply_in_current_netns(cfg, cfg.dns_redirect_port, cfg.fwmark);
    if !nf.ok {
        let _ = rollback_authorized(Some(cfg));
        return Err(format!("nft apply failed: {}", nf.message));
    }
    Ok("applied".to_string())
}

fn rollback_authorized(cfg: Option<&TakeoverApplyConfig>) -> String {
    let _ = nft::rollback_in_current_netns();
    if let Some(c) = cfg {
        let _ = tun::rollback_tun(&c.tun_name, c.route_table, c.fwmark);
    } else {
        let _ = tun::rollback_tun("tl0", 100, 1);
    }
    "rolled back".to_string()
}

pub fn takeover_ready(cfg: &crate::config::TakeoverConfig) -> Result<(), String> {
    if !cfg.enabled {
        return Ok(());
    }
    // Enabled takeover: startup may proceed, but forwarding remains blocked until dataplane is ready.
    Ok(())
}

pub fn run_helper_stdio(input: &str) -> String {
    let mode = if exec_authorized() {
        ExecMode::Authorized
    } else {
        ExecMode::DryRefuse
    };
    match HelperRequest::parse_json(input) {
        Ok(req) => serde_json::to_string(&handle_request(&req, mode)).unwrap_or_else(|_| {
            "{\"version\":1,\"result\":\"error\",\"message\":\"serialize error\"}".to_string()
        }),
        Err(e) => serde_json::to_string(&HelperResponse {
            version: CONTRACT_VERSION,
            result: HelperResult::Error,
            message: e.to_string(),
        })
        .unwrap_or_else(|_| {
            "{\"version\":1,\"result\":\"error\",\"message\":\"invalid request\"}".to_string()
        }),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parse_apply_ok() {
        let input = r#"{"version":1,"action":"apply","config":{"uids":[1000],"cgroups":[],"fwmarks":[],"exempt_ports":[22],"dns_redirect_port":1053,"block_dot":true}}"#;
        let req = HelperRequest::parse_json(input).expect("parse");
        assert_eq!(req.action, HelperAction::Apply);
    }

    #[test]
    fn reject_unknown_action() {
        let input = r#"{"version":1,"action":"reboot"}"#;
        let err = HelperRequest::parse_json(input).err();
        assert!(err.is_some());
    }

    #[test]
    fn reject_missing_config_for_apply() {
        let input = r#"{"version":1,"action":"apply"}"#;
        let err = HelperRequest::parse_json(input).expect_err("err");
        assert!(matches!(err, ContractError::MissingConfig));
    }

    #[test]
    fn reject_bad_version() {
        let input = r#"{"version":2,"action":"status"}"#;
        let err = HelperRequest::parse_json(input).expect_err("err");
        assert!(matches!(err, ContractError::Version(2)));
    }

    #[test]
    fn status_without_config_ok() {
        let input = r#"{"version":1,"action":"status"}"#;
        let req = HelperRequest::parse_json(input).expect("parse");
        assert_eq!(req.action, HelperAction::Status);
    }

    #[test]
    fn handle_apply_is_refused_no_side_effect() {
        let req = HelperRequest::parse_json(r#"{"version":1,"action":"apply","config":{"uids":[1000],"cgroups":[],"fwmarks":[],"exempt_ports":[],"dns_redirect_port":1053,"block_dot":true}}"#).expect("parse");
        let resp = handle_request(&req, ExecMode::DryRefuse);
        assert_eq!(resp.result, HelperResult::Error);
        assert!(resp.message.contains("refused"));
    }

    #[test]
    fn handle_status_ok() {
        let req = HelperRequest::parse_json(r#"{"version":1,"action":"status"}"#).expect("parse");
        let resp = handle_request(&req, ExecMode::DryRefuse);
        assert_eq!(resp.result, HelperResult::Ok);
    }

    #[test]
    fn stdio_rejects_unknown_action() {
        let out = run_helper_stdio(r#"{"version":1,"action":"reboot"}"#);
        assert!(out.contains("error"));
        assert!(!out.contains("\"ok\""));
    }

    #[test]
    fn takeover_ready_allows_start_when_enabled() {
        // startup allowed; runtime stays blocked until dataplane is ready
        let cfg = crate::config::TakeoverConfig {
            enabled: true,
            ..Default::default()
        };
        assert!(takeover_ready(&cfg).is_ok());
    }

    #[test]
    fn takeover_ready_ok_when_disabled() {
        let cfg = crate::config::TakeoverConfig::default();
        assert!(takeover_ready(&cfg).is_ok());
    }
}
