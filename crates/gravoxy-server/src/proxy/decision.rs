//! Pure routing decisions over an immutable snapshot.

use gravoxy_core::custom_config::CustomDirectives;
use gravoxy_core::load_balance::LoadBalanceConfig;
use gravoxy_core::routing::{HostType, RedirectConfig};
use gravoxy_core::snapshot::Snapshot;
use gravoxy_core::Hostname;

/// One request decision. Exposed to tests so the routing rules are verifiable
/// without a socket.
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

/// Decide with request URI path/query for Redirect preserve_path and exploit blocking.
pub fn decide_request(
    snapshot: Option<&Snapshot>,
    host_header: Option<&str>,
    path_and_query: &str,
    is_tls: bool,
    sni: Option<&str>,
) -> Decision {
    let Some(snapshot) = snapshot else {
        return Decision::NotReady;
    };

    let Some(raw) = host_header else {
        return Decision::AmbiguousAuthority;
    };

    if raw.contains("://") || raw.contains('/') {
        return Decision::AmbiguousAuthority;
    }

    let authority = match raw.rsplit_once(':') {
        None => raw,
        Some((host, _port)) => {
            if host.contains(':') {
                return Decision::AmbiguousAuthority;
            }
            host
        }
    };

    let Ok(hostname) = Hostname::parse(authority) else {
        return Decision::UnknownHost;
    };

    if let Some(sni_name) = sni {
        let sni_canonical = sni_name.trim_end_matches('.').to_ascii_lowercase();
        if sni_canonical != hostname.as_str() {
            return Decision::AmbiguousAuthority;
        }
    }

    let Some(route) = snapshot.lookup(hostname.as_str()) else {
        return Decision::UnknownHost;
    };

    if route.block_exploits && looks_like_exploit(path_and_query) {
        return Decision::ExploitBlocked;
    }

    if route.force_https && !is_tls {
        return Decision::RedirectToHttps {
            host: hostname.to_string(),
        };
    }

    match route.host_type {
        HostType::NotFound => Decision::HostNotFound,
        HostType::Redirect => match &route.redirect {
            Some(cfg) => build_redirect(cfg, path_and_query, is_tls),
            None => Decision::HostNotFound,
        },
        HostType::Proxy => Decision::Forward {
            host: hostname.to_string(),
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

fn build_redirect(cfg: &RedirectConfig, path_and_query: &str, is_tls: bool) -> Decision {
    let scheme = cfg.forward_scheme.resolve(is_tls);
    let base = cfg.forward_domain.trim().trim_end_matches('/');
    let suffix = if cfg.preserve_path && path_and_query != "/" {
        path_and_query
    } else {
        ""
    };
    Decision::Redirect {
        status: cfg.status_code,
        location: format!("{scheme}://{base}{suffix}"),
    }
}

/// Check conservative exploit and sensitive-file probe patterns.
pub(crate) fn looks_like_exploit(path_and_query: &str) -> bool {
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
