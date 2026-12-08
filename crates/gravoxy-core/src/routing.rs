//! Host mode extensions: Proxy, Redirection, and 404 hosts.

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};

/// Routing mode for a hostname entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostType {
    /// Standard reverse proxy host (single upstream or load-balanced pool).
    #[default]
    Proxy,
    /// HTTP redirect host (`301`/`302`/`307`/`308`).
    Redirect,
    /// Explicit `404 Not Found` host (optionally with TLS termination).
    NotFound,
}

/// Target scheme for redirection hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RedirectScheme {
    /// Match incoming request scheme (`http` or `https`).
    #[default]
    Auto,
    /// Force `http://`.
    Http,
    /// Force `https://`.
    Https,
}

impl RedirectScheme {
    /// Resolve the effective scheme given whether the client arrived on TLS.
    pub const fn resolve(self, is_tls: bool) -> &'static str {
        match self {
            Self::Auto => {
                if is_tls {
                    "https"
                } else {
                    "http"
                }
            }
            Self::Http => "http",
            Self::Https => "https",
        }
    }
}

/// Settings for a `HostType::Redirect` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedirectConfig {
    /// Scheme to use in the `Location` header.
    #[serde(default)]
    pub forward_scheme: RedirectScheme,
    /// Target host (optionally with `:port` or base path).
    pub forward_domain: String,
    /// HTTP redirect status (`301`, `302`, `307`, or `308`).
    #[serde(default = "default_redirect_code")]
    pub status_code: u16,
    /// Append original path and query string to target.
    #[serde(default = "default_preserve")]
    pub preserve_path: bool,
}

const fn default_redirect_code() -> u16 {
    301
}

const fn default_preserve() -> bool {
    true
}

impl RedirectConfig {
    /// Validate redirect status code and target domain.
    ///
    /// # Errors
    /// Returns 422 when `status_code` is unsupported or `forward_domain` is empty/unsafe.
    pub fn validate(&self) -> Result<()> {
        if !matches!(self.status_code, 301 | 302 | 307 | 308) {
            return Err(invalid("redirect status code must be 301, 302, 307, or 308"));
        }
        let target = self.forward_domain.trim();
        if target.is_empty() || target.contains("://") || target.chars().any(char::is_whitespace) {
            return Err(invalid(
                "redirect target must be a domain or host/path without scheme or spaces",
            ));
        }
        if target.contains('\r') || target.contains('\n') {
            return Err(invalid("redirect target contains invalid control characters"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn redirect_validate_should_accept_valid_and_reject_bad_status_or_scheme() {
        let ok = RedirectConfig {
            forward_scheme: RedirectScheme::Https,
            forward_domain: "target.example.com".to_string(),
            status_code: 308,
            preserve_path: true,
        };
        assert!(ok.validate().is_ok());

        let bad_code = RedirectConfig {
            status_code: 200,
            ..ok.clone()
        };
        assert!(bad_code.validate().is_err());

        let bad_target = RedirectConfig {
            forward_domain: "https://target.example.com".to_string(),
            ..ok
        };
        assert!(bad_target.validate().is_err());
    }
}
