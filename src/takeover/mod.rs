use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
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
        }
        Ok(())
    }
}

/// 最小权限入口：仅处理白名单动作；默认不修改宿主机网络。
pub fn handle_request(req: &HelperRequest) -> HelperResponse {
    match req.action {
        HelperAction::Status => {
            tracing::info!(action = "status", "takeover helper");
            HelperResponse {
                version: CONTRACT_VERSION,
                result: HelperResult::Ok,
                message: "status: takeover not applied (no host changes)".to_string(),
            }
        }
        HelperAction::Apply => {
            tracing::warn!(
                action = "apply",
                "takeover helper refused (host changes disabled)"
            );
            HelperResponse {
                version: CONTRACT_VERSION,
                result: HelperResult::Error,
                message: "apply refused: host network changes require explicit isolated execution path (not enabled)".to_string(),
            }
        }
        HelperAction::Rollback => {
            tracing::info!(action = "rollback", "takeover helper no-op");
            HelperResponse {
                version: CONTRACT_VERSION,
                result: HelperResult::Ok,
                message: "rollback: no-op (no takeover state applied)".to_string(),
            }
        }
    }
}

pub fn takeover_ready(cfg: &crate::config::TakeoverConfig) -> Result<(), String> {
    if !cfg.enabled {
        return Ok(());
    }
    // Fail closed: enabled takeover requires explicit applied+verified state.
    // M2 helper currently does not auto-apply host changes.
    Err("takeover enabled but not applied/verified".to_string())
}

pub fn run_helper_stdio(input: &str) -> String {
    match HelperRequest::parse_json(input) {
        Ok(req) => serde_json::to_string(&handle_request(&req)).unwrap_or_else(|_| {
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
        let resp = handle_request(&req);
        assert_eq!(resp.result, HelperResult::Error);
        assert!(resp.message.contains("refused"));
    }

    #[test]
    fn handle_status_ok() {
        let req = HelperRequest::parse_json(r#"{"version":1,"action":"status"}"#).expect("parse");
        let resp = handle_request(&req);
        assert_eq!(resp.result, HelperResult::Ok);
    }

    #[test]
    fn stdio_rejects_unknown_action() {
        let out = run_helper_stdio(r#"{"version":1,"action":"reboot"}"#);
        assert!(out.contains("error"));
        assert!(!out.contains("\"ok\""));
    }

    #[test]
    fn takeover_ready_blocks_when_enabled() {
        let cfg = crate::config::TakeoverConfig {
            enabled: true,
            ..Default::default()
        };
        let err = takeover_ready(&cfg).expect_err("must fail closed");
        assert!(err.contains("not applied"));
    }

    #[test]
    fn takeover_ready_ok_when_disabled() {
        let cfg = crate::config::TakeoverConfig::default();
        assert!(takeover_ready(&cfg).is_ok());
    }
}
