use std::fmt;
use std::net::SocketAddr;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SubjectId(String);

impl SubjectId {
    pub fn new(value: impl Into<String>) -> Result<Self, CoreError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(CoreError::EmptySubjectId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SubjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(u128);

impl SessionId {
    pub fn from_u128(value: u128) -> Result<Self, CoreError> {
        if value == 0 {
            return Err(CoreError::ZeroSessionId);
        }
        Ok(Self(value))
    }

    pub fn as_u128(&self) -> u128 {
        self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TargetAddr {
    Domain { host: String, port: u16 },
    Ip(SocketAddr),
}

impl TargetAddr {
    pub fn domain(host: impl Into<String>, port: u16) -> Result<Self, CoreError> {
        let host = host.into();
        let trimmed = host.trim();
        if trimmed.is_empty() {
            return Err(CoreError::Target("host 为空".to_string()));
        }
        if port == 0 {
            return Err(CoreError::Target("port 无效".to_string()));
        }
        Ok(Self::Domain {
            host: trimmed.to_ascii_lowercase(),
            port,
        })
    }

    pub fn ip(addr: SocketAddr) -> Result<Self, CoreError> {
        if addr.port() == 0 {
            return Err(CoreError::Target("port 无效".to_string()));
        }
        Ok(Self::Ip(addr))
    }

    pub fn port(&self) -> u16 {
        match self {
            Self::Domain { port, .. } => *port,
            Self::Ip(addr) => addr.port(),
        }
    }
}

impl fmt::Display for TargetAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain { host, port } => write!(f, "{host}:{port}"),
            Self::Ip(addr) => write!(f, "{addr}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectionState {
    Init,
    PolicyReady,
    Up,
    Degraded,
    Blocked,
    Shutdown,
}

impl ProtectionState {
    pub fn can_forward_protected(self) -> bool {
        matches!(self, Self::Up)
    }

    pub fn guard_forward(self) -> Result<(), DecisionReason> {
        if self.can_forward_protected() {
            Ok(())
        } else {
            Err(match self {
                Self::Init | Self::PolicyReady => DecisionReason::PolicyUnavailable,
                Self::Degraded | Self::Blocked => DecisionReason::UpstreamUnavailable,
                Self::Shutdown => DecisionReason::PolicyUnavailable,
                Self::Up => DecisionReason::PolicyUnavailable,
            })
        }
    }

    pub fn transition(self, event: StateEvent) -> Self {
        match (self, event) {
            (Self::Init, StateEvent::PolicyLoaded) => Self::PolicyReady,
            (Self::Init | Self::PolicyReady, StateEvent::PolicyInvalid) => Self::Blocked,
            (Self::PolicyReady, StateEvent::UpstreamHealthy) => Self::Up,
            (Self::Up, StateEvent::UpstreamDegraded) => Self::Degraded,
            (Self::Up, StateEvent::PolicyInvalid | StateEvent::UpstreamUnavailable) => {
                Self::Blocked
            }
            (Self::Degraded, StateEvent::UpstreamHealthy) => Self::Up,
            (Self::Degraded, StateEvent::UpstreamUnavailable | StateEvent::PolicyInvalid) => {
                Self::Blocked
            }
            (Self::Blocked, StateEvent::Recovered) => Self::PolicyReady,
            (_, StateEvent::Shutdown) => Self::Shutdown,
            (state, _) => state,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateEvent {
    PolicyLoaded,
    UpstreamHealthy,
    UpstreamDegraded,
    UpstreamUnavailable,
    PolicyInvalid,
    Recovered,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    Allow { reason: DecisionReason },
    Deny { reason: DecisionReason },
}

impl PolicyDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow { .. })
    }

    pub fn reason(&self) -> DecisionReason {
        match self {
            Self::Allow { reason } | Self::Deny { reason } => *reason,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionReason {
    ExplicitAllow,
    DefaultDeny,
    MissingPolicy,
    PolicyConflict,
    PolicyUnavailable,
    UpstreamUnavailable,
    DnsFailure,
    Unauthorized,
    InvalidRequest,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("subject id 无效")]
    EmptySubjectId,
    #[error("session id 无效")]
    ZeroSessionId,
    #[error("目标地址无效: {0}")]
    Target(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    #[test]
    fn subject_id_rejects_empty() {
        let err = SubjectId::new("   ").err();
        assert_eq!(err, Some(CoreError::EmptySubjectId));
    }

    #[test]
    fn session_id_rejects_zero() {
        let err = SessionId::from_u128(0).err();
        assert_eq!(err, Some(CoreError::ZeroSessionId));
    }

    #[test]
    fn target_domain_normalizes_and_validates() {
        let target = TargetAddr::domain("Example.COM", 443);
        assert_eq!(
            target.ok(),
            Some(TargetAddr::Domain {
                host: "example.com".to_string(),
                port: 443
            })
        );
        assert!(TargetAddr::domain("", 443).is_err());
    }

    #[test]
    fn state_machine_blocks_on_upstream_failure() {
        let state = ProtectionState::Init
            .transition(StateEvent::PolicyLoaded)
            .transition(StateEvent::UpstreamHealthy);
        assert_eq!(state, ProtectionState::Up);
        let blocked = state.transition(StateEvent::UpstreamUnavailable);
        assert_eq!(blocked, ProtectionState::Blocked);
        assert!(!blocked.can_forward_protected());
    }

    #[test]
    fn state_machine_rejects_forward_when_not_up() {
        assert!(!ProtectionState::Init.can_forward_protected());
        assert!(!ProtectionState::PolicyReady.can_forward_protected());
        assert!(!ProtectionState::Degraded.can_forward_protected());
        assert!(!ProtectionState::Blocked.can_forward_protected());
        assert!(!ProtectionState::Shutdown.can_forward_protected());
        assert!(ProtectionState::Up.can_forward_protected());
    }

    #[test]
    fn policy_decision_reason_accessible() {
        let deny = PolicyDecision::Deny {
            reason: DecisionReason::DefaultDeny,
        };
        assert!(!deny.is_allowed());
        assert_eq!(deny.reason(), DecisionReason::DefaultDeny);
        let allow = PolicyDecision::Allow {
            reason: DecisionReason::ExplicitAllow,
        };
        assert!(allow.is_allowed());
    }

    #[test]
    fn target_ip_rejects_zero_port() {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        assert!(TargetAddr::ip(addr).is_err());
    }

    #[test]
    fn guard_blocks_non_up_states() {
        assert_eq!(
            ProtectionState::Init.guard_forward(),
            Err(DecisionReason::PolicyUnavailable)
        );
        assert_eq!(
            ProtectionState::Blocked.guard_forward(),
            Err(DecisionReason::UpstreamUnavailable)
        );
        assert!(ProtectionState::Up.guard_forward().is_ok());
    }

    #[test]
    fn policy_invalid_transitions_to_blocked() {
        let state = ProtectionState::Init.transition(StateEvent::PolicyInvalid);
        assert_eq!(state, ProtectionState::Blocked);
        assert!(!state.can_forward_protected());
    }
}
