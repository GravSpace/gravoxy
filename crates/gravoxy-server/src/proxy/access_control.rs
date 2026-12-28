//! Data-plane Access List enforcement (CIDR allow/deny + HTTP Basic Auth).

use std::net::IpAddr;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use gravoxy_core::access_list::{evaluate_ip, AccessAuthUser, AccessList};
use hyper::header::{HeaderMap, AUTHORIZATION};

use crate::auth::{constant_time_eq, verify_password};

/// Decision from checking a request against a host's Access List.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessVerdict {
    /// Request is allowed; includes whether to strip `Authorization` and matched username.
    Allow {
        strip_auth: bool,
        auth_user: Option<String>,
    },
    /// Client IP is denied (403).
    Forbidden { attempted_user: Option<String> },
    /// HTTP Basic Auth missing or invalid (401 + WWW-Authenticate).
    Unauthorized { attempted_user: Option<String> },
}

/// Evaluate `peer_ip` and request `headers` against `acl`.
pub fn evaluate_access(acl: &AccessList, peer_ip: IpAddr, headers: &HeaderMap) -> AccessVerdict {
    let has_ip = !acl.clients.is_empty();
    let has_auth = !acl.auth_users.is_empty();

    if !has_ip && !has_auth {
        return AccessVerdict::Allow {
            strip_auth: !acl.pass_auth,
            auth_user: None,
        };
    }

    let ip_allowed = evaluate_ip(peer_ip, &acl.clients).unwrap_or(false);
    let (auth_user, attempted_user) = verify_basic_header(headers, &acl.auth_users);
    let auth_allowed = auth_user.is_some();
    let strip_auth = !acl.pass_auth;

    match (has_ip, has_auth, acl.satisfy_any) {
        (true, false, _) => {
            if ip_allowed {
                AccessVerdict::Allow {
                    strip_auth,
                    auth_user: None,
                }
            } else {
                AccessVerdict::Forbidden { attempted_user }
            }
        }
        (false, true, _) => {
            if auth_allowed {
                AccessVerdict::Allow {
                    strip_auth,
                    auth_user,
                }
            } else {
                AccessVerdict::Unauthorized { attempted_user }
            }
        }
        (true, true, true) => {
            if ip_allowed || auth_allowed {
                AccessVerdict::Allow {
                    strip_auth,
                    auth_user,
                }
            } else {
                AccessVerdict::Unauthorized { attempted_user }
            }
        }
        (true, true, false) => {
            if !ip_allowed {
                AccessVerdict::Forbidden { attempted_user }
            } else if !auth_allowed {
                AccessVerdict::Unauthorized { attempted_user }
            } else {
                AccessVerdict::Allow {
                    strip_auth,
                    auth_user,
                }
            }
        }
        (false, false, _) => AccessVerdict::Allow {
            strip_auth,
            auth_user: None,
        },
    }
}

fn verify_basic_header(headers: &HeaderMap, users: &[AccessAuthUser]) -> (Option<String>, Option<String>) {
    let Some(raw) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
        return (None, None);
    };
    let Some(encoded) = raw.strip_prefix("Basic ") else {
        return (None, None);
    };
    let Ok(decoded) = B64.decode(encoded.trim()) else {
        return (None, None);
    };
    let Ok(creds) = std::str::from_utf8(&decoded) else {
        return (None, None);
    };
    let Some((user, pass)) = creds.split_once(':') else {
        return (None, None);
    };
    let matched = users
        .iter()
        .any(|entry| constant_time_eq(&entry.username, user) && verify_password(pass, &entry.password_hash));
    if matched {
        (Some(user.to_string()), Some(user.to_string()))
    } else {
        (None, Some(user.to_string()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use gravoxy_core::access_list::{IpAction, IpRule};
    use gravoxy_core::ids::AccessListId;
    use hyper::header::HeaderValue;

    #[test]
    fn evaluate_access_should_enforce_ip_and_basic_auth() {
        let hash = crate::auth::hash_password("hunter2-secret-pass").unwrap();
        let acl = AccessList {
            id: AccessListId::generate(),
            name: "admin-only".to_string(),
            satisfy_any: false,
            pass_auth: false,
            clients: vec![IpRule {
                action: IpAction::Allow,
                cidr: "10.0.0.0/8".to_string(),
            }],
            auth_users: vec![AccessAuthUser {
                username: "alice".to_string(),
                password_hash: hash,
            }],
        };

        let empty = HeaderMap::new();
        assert_eq!(
            evaluate_access(&acl, "192.168.1.5".parse().unwrap(), &empty),
            AccessVerdict::Forbidden {
                attempted_user: None
            }
        );
        assert_eq!(
            evaluate_access(&acl, "10.0.0.5".parse().unwrap(), &empty),
            AccessVerdict::Unauthorized {
                attempted_user: None
            }
        );

        let mut good = HeaderMap::new();
        let token = B64.encode("alice:hunter2-secret-pass");
        good.insert(AUTHORIZATION, HeaderValue::from_str(&format!("Basic {token}")).unwrap());
        assert_eq!(
            evaluate_access(&acl, "10.0.0.5".parse().unwrap(), &good),
            AccessVerdict::Allow {
                strip_auth: true,
                auth_user: Some("alice".to_string()),
            }
        );
    }
}
