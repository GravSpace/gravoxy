//! Pure routing decisions over an immutable snapshot.

use std::borrow::Cow;

#[cfg(test)]
use gravoxy_core::custom_config::CustomDirectives;
#[cfg(test)]
use gravoxy_core::load_balance::LoadBalanceConfig;
use gravoxy_core::routing::{HostType, RedirectConfig};
use gravoxy_core::snapshot::{Route, Snapshot};
#[cfg(test)]
use gravoxy_core::Hostname;

/// One request decision. Exposed to tests so the routing rules are verifiable
/// without a socket.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    NotReady,
    UnknownHost,
    AmbiguousAuthority,
    ExploitBlocked,
    HostNotFound,
    Redirect {
        status: u16,
        location: String,
    },
    RedirectToHttps {
        host: String,
    },
    Forward {
        host: String,
        upstream_host: String,
        upstream_port: u16,
        https: bool,
        load_balance: Option<LoadBalanceConfig>,
        access_list: Option<String>,
        websockets: bool,
        block_exploits: bool,
        hsts: bool,
        custom_config: Option<String>,
        parsed_custom: Option<Box<CustomDirectives>>,
    },
}

/// Decide what to do with a request, checking SNI against the authority (SEC-04).
#[cfg(test)]
pub fn decide_with_sni(
    snapshot: Option<&Snapshot>,
    host_header: Option<&str>,
    is_tls: bool,
    sni: Option<&str>,
) -> Decision {
    decide_request(snapshot, host_header, "/", is_tls, sni)
}

/// Borrowed routing decision avoiding per-request clones on the hot path.
pub(crate) enum RouteDecision<'a> {
    NotReady,
    UnknownHost,
    AmbiguousAuthority,
    ExploitBlocked,
    HostNotFound,
    Redirect {
        status: u16,
        location: String,
    },
    RedirectToHttps {
        host: String,
    },
    Forward {
        route: &'a Route,
    },
}

/// Decide with request URI path/query while borrowing directly from `snapshot`.
pub(crate) fn match_route<'a>(
    snapshot: Option<&'a Snapshot>,
    host_header: Option<&str>,
    path_and_query: &str,
    is_tls: bool,
    sni: Option<&str>,
) -> RouteDecision<'a> {
    let Some(snapshot) = snapshot else {
        return RouteDecision::NotReady;
    };

    let Some(raw) = host_header else {
        return RouteDecision::AmbiguousAuthority;
    };

    if raw.contains("://") || raw.contains('/') {
        return RouteDecision::AmbiguousAuthority;
    }

    let authority = match raw.rsplit_once(':') {
        None => raw,
        Some((host, _port)) => {
            if host.contains(':') {
                return RouteDecision::AmbiguousAuthority;
            }
            host
        }
    };

    let Some(hostname) = parse_hostname_cow(authority) else {
        return RouteDecision::UnknownHost;
    };

    if let Some(sni_name) = sni {
        if !sni_name.trim_end_matches('.').eq_ignore_ascii_case(hostname.as_ref()) {
            return RouteDecision::AmbiguousAuthority;
        }
    }

    let Some(route) = snapshot.lookup(hostname.as_ref()) else {
        return RouteDecision::UnknownHost;
    };

    if route.block_exploits && looks_like_exploit(path_and_query) {
        return RouteDecision::ExploitBlocked;
    }

    if route.force_https && !is_tls {
        return RouteDecision::RedirectToHttps {
            host: hostname.into_owned(),
        };
    }

    match route.host_type {
        HostType::NotFound => RouteDecision::HostNotFound,
        HostType::Redirect => match &route.redirect {
            Some(cfg) => {
                let (status, location) = build_redirect_parts(cfg, path_and_query, is_tls);
                RouteDecision::Redirect { status, location }
            }
            None => RouteDecision::HostNotFound,
        },
        HostType::Proxy => RouteDecision::Forward { route },
    }
}

/// Decide with request URI path/query for Redirect preserve_path and exploit blocking.
#[cfg(test)]
pub fn decide_request(
    snapshot: Option<&Snapshot>,
    host_header: Option<&str>,
    path_and_query: &str,
    is_tls: bool,
    sni: Option<&str>,
) -> Decision {
    match match_route(snapshot, host_header, path_and_query, is_tls, sni) {
        RouteDecision::NotReady => Decision::NotReady,
        RouteDecision::UnknownHost => Decision::UnknownHost,
        RouteDecision::AmbiguousAuthority => Decision::AmbiguousAuthority,
        RouteDecision::ExploitBlocked => Decision::ExploitBlocked,
        RouteDecision::HostNotFound => Decision::HostNotFound,
        RouteDecision::Redirect { status, location } => Decision::Redirect { status, location },
        RouteDecision::RedirectToHttps { host } => Decision::RedirectToHttps { host },
        RouteDecision::Forward { route } => Decision::Forward {
            host: route.hostname.to_string(),
            upstream_host: route.upstream_host.clone(),
            upstream_port: route.upstream_port,
            https: route.scheme == gravoxy_core::Scheme::Https,
            load_balance: route.load_balance.clone(),
            access_list: route.access_list.as_ref().map(ToString::to_string),
            websockets: route.websockets,
            block_exploits: route.block_exploits,
            hsts: route.hsts,
            custom_config: route.custom_config.clone(),
            parsed_custom: route.parsed_custom.clone().map(Box::new),
        },
    }
}

fn build_redirect_parts(cfg: &RedirectConfig, path_and_query: &str, is_tls: bool) -> (u16, String) {
    let scheme = cfg.forward_scheme.resolve(is_tls);
    let base = cfg.forward_domain.trim().trim_end_matches('/');
    let suffix = if cfg.preserve_path && path_and_query != "/" {
        path_and_query
    } else {
        ""
    };
    (cfg.status_code, format!("{scheme}://{base}{suffix}"))
}

/// Check conservative exploit and sensitive-file probe patterns.
pub(crate) fn looks_like_exploit(path_and_query: &str) -> bool {
    // Every pattern below contains at least one of '.', '%', '\\', or '\0'.
    if !path_and_query
        .bytes()
        .any(|b| matches!(b, b'.' | b'%' | b'\\' | 0))
    {
        return false;
    }
    let lower = path_and_query.to_ascii_lowercase();
    let path_only = lower.split(['?', '#']).next().unwrap_or(&lower);
    let sensitive_path = path_only == "/.env"
        || path_only.starts_with("/.env.")
        || path_only.starts_with("/.git/")
        || path_only == "/.git"
        || path_only.ends_with("/wp-config.php")
        || path_only.contains("/.htaccess");
    let traversal = lower.contains('\0')
        || lower.contains("%00")
        || lower.contains("/../")
        || lower.contains("\\..\\")
        || lower.contains("..%2f")
        || lower.contains("..%5c")
        || lower.contains("%2e%2e/")
        || lower.contains("%2e%2e%2f")
        || lower.contains("%252e%252e");
    sensitive_path || traversal
}

/// Zero-allocation canonical hostname parser mirroring `Hostname::parse` rules.
///
/// Borrows directly from `raw` when already lowercase ASCII without a trailing dot.
pub(crate) fn parse_hostname_cow(raw: &str) -> Option<Cow<'_, str>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("://")
        || trimmed.contains('/')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains('@')
        || trimmed.starts_with('[')
        || trimmed.contains(':')
    {
        return None;
    }
    let without_root = trimmed.strip_suffix('.').unwrap_or(trimmed);
    if without_root.is_empty() || without_root.len() > 253 || !without_root.contains('.') {
        return None;
    }
    let mut has_upper = false;
    let mut all_digit_or_dot = true;
    for b in without_root.bytes() {
        if b.is_ascii_uppercase() {
            has_upper = true;
            all_digit_or_dot = false;
        } else if !(b.is_ascii_digit() || b == b'.') {
            all_digit_or_dot = false;
        }
    }
    if all_digit_or_dot {
        return None;
    }
    for label in without_root.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty()
            || bytes.len() > 63
            || bytes.first() == Some(&b'-')
            || bytes.last() == Some(&b'-')
            || !bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        {
            return None;
        }
    }
    let tld = without_root.rsplit('.').next()?;
    if !tld.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    if has_upper {
        Some(Cow::Owned(without_root.to_ascii_lowercase()))
    } else {
        Some(Cow::Borrowed(without_root))
    }
}

#[cfg(test)]
mod hostname_cow_tests {
    use super::*;

    #[test]
    fn parse_hostname_cow_should_match_hostname_parse_and_borrow_lowercase() {
        let ok = parse_hostname_cow("api.example.com").unwrap_or_else(|| unreachable!());
        assert!(matches!(ok, Cow::Borrowed("api.example.com")));
        for sample in [
            "App.Example.COM.",
            "  a.b.co  ",
            "",
            "localhost",
            "192.168.1.10",
            "[::1]",
            "api.example.com:8080",
            "https://api.example.com",
            "api..example.com",
            "-api.example.com",
            "api-.example.com",
            "_dmarc.example.com",
            "api.123",
            "user@api.example.com",
            "api.example.com/admin",
        ] {
            let expected = Hostname::parse(sample).ok().map(|h| h.to_string());
            let actual = parse_hostname_cow(sample).map(Cow::into_owned);
            assert_eq!(actual, expected, "mismatch for {sample:?}");
        }
    }
}
