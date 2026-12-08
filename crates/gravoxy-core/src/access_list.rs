//! Access list policies: CIDR IP allow/deny rules and Basic Auth credentials.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};
use crate::ids::AccessListId;
use crate::policy::Network;

/// Action taken when a client IP matches a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpAction {
    /// Permit the client IP.
    Allow,
    /// Reject the client IP.
    Deny,
}

/// Ordered IP/CIDR rule in an access list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpRule {
    /// Whether matching addresses are allowed or denied.
    pub action: IpAction,
    /// CIDR or single IP string, e.g. `192.168.1.0/24` or `10.0.0.5`.
    pub cidr: String,
}

impl IpRule {
    /// Validate that `cidr` parses as a valid IPv4/IPv6 network.
    ///
    /// # Errors
    /// Returns 422 when `cidr` is not a valid network address.
    pub fn validate(&self) -> Result<Network> {
        Network::parse(&self.cidr)
    }
}

/// A Basic Auth credential stored as an Argon2id hash (never plaintext).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessAuthUser {
    /// Login name for HTTP Basic Auth.
    pub username: String,
    /// Argon2id PHC hash string.
    pub password_hash: String,
}

/// Reusable access policy attached to proxy hosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessList {
    /// Stable access list identifier.
    pub id: AccessListId,
    /// Operator-facing name.
    pub name: String,
    /// When true, passing either IP rules OR Basic Auth grants access.
    #[serde(default)]
    pub satisfy_any: bool,
    /// Whether to forward the client `Authorization` header to the upstream.
    #[serde(default)]
    pub pass_auth: bool,
    /// Ordered IP/CIDR rules.
    #[serde(default)]
    pub clients: Vec<IpRule>,
    /// Basic Auth user entries (hashed).
    #[serde(default)]
    pub auth_users: Vec<AccessAuthUser>,
}

impl AccessList {
    /// Validate access list invariants.
    ///
    /// # Errors
    /// Returns 422 when the name is empty, any CIDR fails to parse, or an auth user is invalid.
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() || self.name.len() > 80 {
            return Err(invalid("access list name must be 1 to 80 characters"));
        }
        for rule in &self.clients {
            rule.validate()?;
        }
        for user in &self.auth_users {
            if user.username.trim().is_empty() || user.username.contains(':') {
                return Err(invalid("access list username cannot be empty or contain ':'"));
            }
            if !user.password_hash.starts_with("$argon2") {
                return Err(invalid("access list password hash must use argon2"));
            }
        }
        Ok(())
    }
}

/// Evaluate ordered IP rules against `peer_ip`.
///
/// Returns `Some(true)` if explicitly allowed, `Some(false)` if explicitly denied,
/// or `None` when no rule matched (callers treat unmatched non-empty lists as denied).
pub fn evaluate_ip(peer_ip: IpAddr, rules: &[IpRule]) -> Option<bool> {
    for rule in rules {
        if let Ok(net) = Network::parse(&rule.cidr) {
            if net.contains(peer_ip) {
                return Some(rule.action == IpAction::Allow);
            }
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_ip_should_respect_first_matching_rule() {
        let rules = vec![
            IpRule {
                action: IpAction::Deny,
                cidr: "192.168.1.50/32".to_string(),
            },
            IpRule {
                action: IpAction::Allow,
                cidr: "192.168.1.0/24".to_string(),
            },
        ];
        assert_eq!(evaluate_ip("192.168.1.50".parse().unwrap(), &rules), Some(false));
        assert_eq!(evaluate_ip("192.168.1.10".parse().unwrap(), &rules), Some(true));
        assert_eq!(evaluate_ip("10.0.0.1".parse().unwrap(), &rules), None);
    }

    #[test]
    fn access_list_validate_should_reject_bad_cidr_and_colon_user() {
        let bad = AccessList {
            id: AccessListId::generate(),
            name: "internal".to_string(),
            satisfy_any: false,
            pass_auth: false,
            clients: vec![IpRule {
                action: IpAction::Allow,
                cidr: "not-a-cidr".to_string(),
            }],
            auth_users: Vec::new(),
        };
        assert!(bad.validate().is_err());

        let bad_user = AccessList {
            id: AccessListId::generate(),
            name: "internal".to_string(),
            satisfy_any: false,
            pass_auth: false,
            clients: Vec::new(),
            auth_users: vec![AccessAuthUser {
                username: "bad:user".to_string(),
                password_hash: "$argon2id$v=19$m=19456,t=2,p=1$abc$def".to_string(),
            }],
        };
        assert!(bad_user.validate().is_err());
    }
}
