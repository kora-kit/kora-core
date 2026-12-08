use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CommandError {
    #[error("no handler is registered for command `{0}`")]
    NoHandler(&'static str),
    #[error("a handler is already registered for command `{0}`")]
    AlreadyRegistered(&'static str),
    #[error("invalid input for `{command}`: {reason}")]
    InvalidInput { command: &'static str, reason: String },
    #[error("`{command}` is not supported: {reason}")]
    Unsupported { command: &'static str, reason: String },
    #[error("`{0}` was cancelled")]
    Cancelled(&'static str),
    #[error("`{command}` failed: {reason}")]
    Failed { command: &'static str, reason: String },
}

impl CommandError {
    pub fn invalid<C: crate::Command>(reason: impl Into<String>) -> Self {
        Self::InvalidInput {
            command: C::NAME,
            reason: reason.into(),
        }
    }

    pub fn unsupported<C: crate::Command>(reason: impl Into<String>) -> Self {
        Self::Unsupported {
            command: C::NAME,
            reason: reason.into(),
        }
    }

    pub fn failed<C: crate::Command>(reason: impl Into<String>) -> Self {
        Self::Failed {
            command: C::NAME,
            reason: reason.into(),
        }
    }
}
