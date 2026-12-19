use crate::config::AuthConfig;
use crate::core::{CoreError, SubjectId};

#[derive(Debug, Clone)]
pub struct Authenticator {
    users: Vec<(String, String)>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AuthError {
    #[error("认证失败")]
    InvalidCredentials,
    #[error("subject 无效: {0}")]
    InvalidSubject(#[from] CoreError),
}

impl Authenticator {
    pub fn from_config(config: &AuthConfig) -> Self {
        let users = config
            .users
            .iter()
            .map(|u| (u.username.clone(), u.password.clone()))
            .collect();
        Self { users }
    }

    pub fn authenticate(&self, username: &str, password: &str) -> Result<SubjectId, AuthError> {
        let ok = self
            .users
            .iter()
            .any(|(u, p)| u == username && p == password);
        if !ok {
            return Err(AuthError::InvalidCredentials);
        }
        // subject 以配置用户名为稳定标识（不透传到目标站点）
        let subject = SubjectId::new(username)?;
        Ok(subject)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AuthConfig, UserCredential};

    fn auth() -> Authenticator {
        Authenticator::from_config(&AuthConfig {
            users: vec![UserCredential {
                username: "alice".to_string(),
                password: "secret".to_string(),
            }],
        })
    }

    #[test]
    fn valid_credentials_pass() {
        let a = auth();
        let s = a.authenticate("alice", "secret");
        assert_eq!(
            s.ok().map(|v| v.as_str().to_string()),
            Some("alice".to_string())
        );
    }

    #[test]
    fn invalid_password_rejected() {
        let a = auth();
        let err = a.authenticate("alice", "wrong").err();
        assert_eq!(err, Some(AuthError::InvalidCredentials));
    }

    #[test]
    fn missing_user_rejected() {
        let a = auth();
        let err = a.authenticate("bob", "secret").err();
        assert_eq!(err, Some(AuthError::InvalidCredentials));
    }
}
