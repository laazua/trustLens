use crate::core::{CoreError, SessionId, SubjectId};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct SessionContext {
    pub session_id: SessionId,
    pub subject_id: SubjectId,
    pub created_at: Instant,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("无法生成 session id: {0}")]
    IdGeneration(String),
    #[error("session 无效: {0}")]
    Invalid(#[from] CoreError),
}

pub fn new_session(subject_id: SubjectId) -> Result<SessionContext, SessionError> {
    let session_id = generate_session_id()?;
    Ok(SessionContext {
        session_id,
        subject_id,
        created_at: Instant::now(),
    })
}

fn generate_session_id() -> Result<SessionId, SessionError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| SessionError::IdGeneration(e.to_string()))?;
    let value = u128::from_le_bytes(bytes);
    // 0 极低概率；若出现则重试一次
    if value == 0 {
        getrandom::fill(&mut bytes).map_err(|e| SessionError::IdGeneration(e.to_string()))?;
        let value = u128::from_le_bytes(bytes);
        return Ok(SessionId::from_u128(value)?);
    }
    Ok(SessionId::from_u128(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_session_bound_to_subject() {
        let subject = SubjectId::new("alice").unwrap_or_else(|e| panic!("{e}"));
        let s = new_session(subject.clone()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(s.subject_id, subject);
        assert_ne!(s.session_id.as_u128(), 0);
    }

    #[test]
    fn session_ids_are_opaque_and_distinct() {
        let subject = SubjectId::new("alice").unwrap_or_else(|e| panic!("{e}"));
        let a = new_session(subject.clone()).unwrap_or_else(|e| panic!("{e}"));
        let b = new_session(subject).unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(a.session_id, b.session_id);
    }
}
