//! Stable, secret-free error codes shared by the admin API and the data plane.
//!
//! Every variant maps to one HTTP status and one stable machine code. Messages
//! never carry hostnames of TLS material, keys, tokens or passwords (SEC-05).

use serde::Serialize;

/// Machine-readable reason attached to every rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// 401 — no session, or a session that could not be validated.
    Unauthenticated,
    /// 403 — the caller is known but the policy denies it.
    Forbidden,
    /// 409 — stale base revision, duplicate hostname, revision conflict.
    Conflict,
    /// 422 — input failed validation.
    InvalidInput,
    /// 404 — no such host, revision or certificate.
    NotFound,
    /// 503 — a dependency (database, snapshot) is unavailable.
    Unavailable,
    /// 500 — an invariant broke; details stay in the log, not the response.
    Internal,
}

impl Code {
    /// HTTP status this code is answered with.
    pub const fn status(self) -> u16 {
        match self {
            Self::Unauthenticated => 401,
            Self::Forbidden => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::InvalidInput => 422,
            Self::Unavailable => 503,
            Self::Internal => 500,
        }
    }
}

/// A rejection carrying a stable code, a public message and a correlation id.
#[derive(Debug, Clone, Serialize)]
pub struct Error {
    /// Stable reason the request was rejected.
    pub code: Code,
    /// Human-readable explanation, already free of secrets.
    pub message: String,
    /// Correlation id echoed by the API so a user can quote it in an audit trail.
    pub correlation: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The correlation id is included when present so a log line and the UI
        // can be matched without the message itself carrying any secret.
        if self.correlation.is_empty() {
            write!(f, "{} ({}): {}", self.code.status(), code_str(self.code), self.message)
        } else {
            write!(
                f,
                "{} ({}): {} [{}]",
                self.code.status(),
                code_str(self.code),
                self.message,
                self.correlation
            )
        }
    }
}

impl std::error::Error for Error {}

fn code_str(code: Code) -> &'static str {
    match code {
        Code::Unauthenticated => "unauthenticated",
        Code::Forbidden => "forbidden",
        Code::NotFound => "not_found",
        Code::Conflict => "conflict",
        Code::InvalidInput => "invalid_input",
        Code::Unavailable => "unavailable",
        Code::Internal => "internal",
    }
}

impl Error {
    /// Build a rejection. `message` must already be free of secrets.
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            correlation: String::new(),
        }
    }

    /// Attach the correlation id assigned by the request layer.
    pub fn with_correlation(mut self, id: impl Into<String>) -> Self {
        self.correlation = id.into();
        self
    }
}

/// Ergonomic result alias for domain operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Shorthand for a validation rejection (422).
pub fn invalid(message: impl Into<String>) -> Error {
    Error::new(Code::InvalidInput, message)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn status_matches_documented_contract() {
        assert_eq!(Code::Unauthenticated.status(), 401);
        assert_eq!(Code::Forbidden.status(), 403);
        assert_eq!(Code::Conflict.status(), 409);
        assert_eq!(Code::InvalidInput.status(), 422);
        assert_eq!(Code::Unavailable.status(), 503);
    }
}
