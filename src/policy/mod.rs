use crate::config::PolicyConfig;
use crate::core::{DecisionReason, PolicyDecision, TargetAddr};

#[derive(Debug, Clone)]
pub struct PolicyEngine {
    rules: Vec<AllowRule>,
}

#[derive(Debug, Clone)]
enum AllowRule {
    ExactHost { host: String, port: u16 },
    Suffix { suffix: String, port: u16 },
    ExactIp { ip: std::net::IpAddr, port: u16 },
}

impl PolicyEngine {
    pub fn from_config(config: &PolicyConfig) -> Result<Self, PolicyError> {
        let mut rules = Vec::new();
        for raw in &config.allow_targets {
            rules.push(parse_rule(raw)?);
        }
        // 冲突检测：同一条规则重复出现视为配置冲突（保守拒绝）
        for i in 0..rules.len() {
            for j in (i + 1)..rules.len() {
                if rules[i] == rules[j] {
                    return Err(PolicyError::Conflict(raw_for_dup(&config.allow_targets, i)));
                }
            }
        }
        Ok(Self { rules })
    }

    pub fn evaluate_target(&self, target: &TargetAddr) -> PolicyDecision {
        if self.rules.is_empty() {
            return PolicyDecision::Deny {
                reason: DecisionReason::DefaultDeny,
            };
        }
        let matched = self.rules.iter().any(|r| r.matches(target));
        if matched {
            PolicyDecision::Allow {
                reason: DecisionReason::ExplicitAllow,
            }
        } else {
            PolicyDecision::Deny {
                reason: DecisionReason::DefaultDeny,
            }
        }
    }
}

impl AllowRule {
    fn matches(&self, target: &TargetAddr) -> bool {
        match (self, target) {
            (Self::ExactHost { host, port }, TargetAddr::Domain { host: th, port: tp }) => {
                host == th && port == tp
            }
            (Self::Suffix { suffix, port }, TargetAddr::Domain { host: th, port: tp }) => {
                port == tp && (th == suffix || th.ends_with(&format!(".{suffix}")))
            }
            (Self::ExactIp { ip, port }, TargetAddr::Ip(addr)) => {
                ip == &addr.ip() && *port == addr.port()
            }
            _ => false,
        }
    }
}

impl PartialEq for AllowRule {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::ExactHost { host: a, port: pa }, Self::ExactHost { host: b, port: pb }) => {
                a == b && pa == pb
            }
            (
                Self::Suffix {
                    suffix: a,
                    port: pa,
                },
                Self::Suffix {
                    suffix: b,
                    port: pb,
                },
            ) => a == b && pa == pb,
            (Self::ExactIp { ip: a, port: pa }, Self::ExactIp { ip: b, port: pb }) => {
                a == b && pa == pb
            }
            _ => false,
        }
    }
}

fn parse_rule(raw: &str) -> Result<AllowRule, PolicyError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(PolicyError::InvalidRule(raw.to_string()));
    }
    let (host_part, port_part) = s
        .rsplit_once(':')
        .ok_or_else(|| PolicyError::InvalidRule(raw.to_string()))?;
    let port: u16 = port_part
        .parse()
        .map_err(|_| PolicyError::InvalidRule(raw.to_string()))?;
    if port == 0 {
        return Err(PolicyError::InvalidRule(raw.to_string()));
    }
    let host_part = host_part.trim().to_ascii_lowercase();
    if host_part.is_empty() {
        return Err(PolicyError::InvalidRule(raw.to_string()));
    }
    if let Some(suffix) = host_part.strip_prefix("*.") {
        if suffix.is_empty() || suffix.contains('*') {
            return Err(PolicyError::InvalidRule(raw.to_string()));
        }
        return Ok(AllowRule::Suffix {
            suffix: suffix.to_string(),
            port,
        });
    }
    if host_part.contains('*') {
        return Err(PolicyError::InvalidRule(raw.to_string()));
    }
    if let Ok(ip) = host_part.parse::<std::net::IpAddr>() {
        return Ok(AllowRule::ExactIp { ip, port });
    }
    Ok(AllowRule::ExactHost {
        host: host_part,
        port,
    })
}

fn raw_for_dup(items: &[String], idx: usize) -> String {
    items.get(idx).cloned().unwrap_or_default()
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PolicyError {
    #[error("无效策略规则: {0}")]
    InvalidRule(String),
    #[error("策略冲突: 重复规则 {0}")]
    Conflict(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PolicyConfig;

    fn cfg(rules: &[&str]) -> PolicyConfig {
        PolicyConfig {
            allow_targets: rules.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn default_deny_when_no_rules() {
        let engine = PolicyEngine::from_config(&cfg(&[])).unwrap_or_else(|e| panic!("{e}"));
        let target = TargetAddr::domain("example.com", 443).unwrap_or_else(|e| panic!("{e}"));
        let d = engine.evaluate_target(&target);
        assert_eq!(d.reason(), DecisionReason::DefaultDeny);
        assert!(!d.is_allowed());
    }

    #[test]
    fn explicit_allow_match() {
        let engine =
            PolicyEngine::from_config(&cfg(&["example.com:443"])).unwrap_or_else(|e| panic!("{e}"));
        let target = TargetAddr::domain("example.com", 443).unwrap_or_else(|e| panic!("{e}"));
        let d = engine.evaluate_target(&target);
        assert!(d.is_allowed());
        assert_eq!(d.reason(), DecisionReason::ExplicitAllow);
    }

    #[test]
    fn deny_unmatched_target() {
        let engine =
            PolicyEngine::from_config(&cfg(&["example.com:443"])).unwrap_or_else(|e| panic!("{e}"));
        let target = TargetAddr::domain("other.com", 443).unwrap_or_else(|e| panic!("{e}"));
        let d = engine.evaluate_target(&target);
        assert!(!d.is_allowed());
    }

    #[test]
    fn suffix_rule_matches() {
        let engine = PolicyEngine::from_config(&cfg(&["*.example.com:443"]))
            .unwrap_or_else(|e| panic!("{e}"));
        let target = TargetAddr::domain("api.example.com", 443).unwrap_or_else(|e| panic!("{e}"));
        assert!(engine.evaluate_target(&target).is_allowed());
    }

    #[test]
    fn invalid_rule_rejected() {
        let err = PolicyEngine::from_config(&cfg(&["bad-rule"])).err();
        assert!(matches!(err, Some(PolicyError::InvalidRule(_))));
    }

    #[test]
    fn duplicate_rule_conflict() {
        let err = PolicyEngine::from_config(&cfg(&["example.com:443", "example.com:443"])).err();
        assert!(matches!(err, Some(PolicyError::Conflict(_))));
    }

    #[test]
    fn ip_target_denied_by_domain_rules() {
        let engine =
            PolicyEngine::from_config(&cfg(&["example.com:443"])).unwrap_or_else(|e| panic!("{e}"));
        let target = TargetAddr::ip("127.0.0.1:443".parse().unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!engine.evaluate_target(&target).is_allowed());
    }
}
