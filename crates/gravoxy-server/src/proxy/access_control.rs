//! Data-plane Access List enforcement (CIDR allow/deny + HTTP Basic Auth).

use std::net::IpAddr;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use gravoxy_core::access_list::{evaluate_ip, AccessAuthUser, AccessList};
use hyper::header::{HeaderMap, AUTHORIZATION};

use crate::auth::{constant_time_eq, verify_password, verify_password_async};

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

/// Evaluate `peer_ip` and request `headers` against `acl` without blocking Tokio workers.
pub async fn evaluate_access_async(
    acl: &AccessList,
    peer_ip: IpAddr,
    headers: &HeaderMap,
) -> AccessVerdict {
    let has_ip = !acl.clients.is_empty();
    let has_auth = !acl.auth_users.is_empty();
    if !has_ip && !has_auth {
        return AccessVerdict::Allow {
            strip_auth: !acl.pass_auth,
            auth_user: None,
        };
    }

    let ip_allowed = evaluate_ip(peer_ip, &acl.clients).unwrap_or(false);
    let (auth_user, attempted_user) = if has_auth {
        verify_basic_header_async(headers, &acl.auth_users).await
    } else {
        (None, None)
    };
    let strip_auth = !acl.pass_auth;
    decide_verdict(has_ip, has_auth, acl.satisfy_any, ip_allowed, auth_user, attempted_user, strip_auth)
}

/// Evaluate `peer_ip` and request `headers` against `acl`.
#[cfg_attr(not(test), allow(dead_code))]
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
    let strip_auth = !acl.pass_auth;
    decide_verdict(has_ip, has_auth, acl.satisfy_any, ip_allowed, auth_user, attempted_user, strip_auth)
}

fn decide_verdict(
    has_ip: bool,
    has_auth: bool,
    satisfy_any: bool,
    ip_allowed: bool,
    auth_user: Option<String>,
    attempted_user: Option<String>,
    strip_auth: bool,
) -> AccessVerdict {
    let auth_allowed = auth_user.is_some();
    match (has_ip, has_auth, satisfy_any) {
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

fn parse_basic_creds(headers: &HeaderMap) -> Option<(String, String)> {
    let raw = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok())?;
    let encoded = raw.strip_prefix("Basic ")?;
    let decoded = B64.decode(encoded.trim()).ok()?;
    let creds = std::str::from_utf8(&decoded).ok()?;
    let (user, pass) = creds.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}

async fn verify_basic_header_async(
    headers: &HeaderMap,
    users: &[AccessAuthUser],
) -> (Option<String>, Option<String>) {
    let Some((user, pass)) = parse_basic_creds(headers) else {
        return (None, None);
    };
    let mut matched = false;
    for entry in users {
        if constant_time_eq(&entry.username, &user)
            && verify_password_async(pass.clone(), entry.password_hash.clone()).await
        {
            matched = true;
            break;
        }
    }
    if matched {
        (Some(user.clone()), Some(user))
    } else {
        (None, Some(user))
    }
}

#[cfg_attr(not(test), allow(dead_code))]
fn verify_basic_header(headers: &HeaderMap, users: &[AccessAuthUser]) -> (Option<String>, Option<String>) {
    let Some((user, pass)) = parse_basic_creds(headers) else {
        return (None, None);
    };
    let matched = users
        .iter()
        .any(|entry| constant_time_eq(&entry.username, &user) && verify_password(&pass, &entry.password_hash));
    if matched {
        (Some(user.clone()), Some(user))
    } else {
        (None, Some(user))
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
