//! Runtime configuration, read once at startup from the environment.
//!
//! The admin listener and the public listener are configured separately because
//! they have different trust levels (SYSTEM_ARCHITECTURE). The upstream policy
//! comes from the environment, never from the database, so a compromised admin
//! session cannot widen its own network reach (SEC-03).

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use gravoxy_core::policy::Network;
use gravoxy_core::{StreamPortPolicy, UpstreamPolicy};

/// Policy controlling the `Secure` attribute on session cookies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CookieSecureMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl CookieSecureMode {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "true" | "1" | "always" => Ok(Self::Always),
            "false" | "0" | "never" => Ok(Self::Never),
            other => bail!("GRAVOXY_COOKIE_SECURE must be auto, true, or false (got {other})"),
        }
    }
}

/// Everything the process needs to start.
#[derive(Debug, Clone)]
pub struct Config {
    /// Where the database, snapshots and TLS material live.
    pub data_dir: PathBuf,
    /// Private listener serving the SPA and the API.
    pub admin_addr: SocketAddr,
    /// Public listener serving proxied traffic (HTTP-only when `proxy_tls_addr` is set).
    pub proxy_addr: SocketAddr,
    /// Optional dedicated TLS listener (e.g. `0.0.0.0:8443` or `127.0.0.1:443`).
    pub proxy_tls_addr: Option<SocketAddr>,
    /// Operator-owned destination policy.
    pub upstream_policy: UpstreamPolicy,
    /// Operator-owned stream listener port allowlist.
    pub stream_ports: StreamPortPolicy,
    /// Operator-owned reverse-proxy CIDRs allowed to supply forwarding IP headers (SEC-04).
    pub trusted_proxies: Vec<Network>,
    /// Optional path to a local GeoLite2-City `.mmdb` database.
    pub geoip_city_path: Option<PathBuf>,
    /// Optional path to a local GeoLite2-ASN `.mmdb` database.
    pub geoip_asn_path: Option<PathBuf>,
    /// Allowed browser origins, used for the Origin check on mutations.
    pub allowed_origins: Vec<String>,
    /// True when `GRAVOXY_ALLOWED_ORIGINS` was explicitly provided by the operator.
    pub explicit_allowed_origins: bool,
    /// Controls `Secure` flag on session cookies.
    pub cookie_secure: CookieSecureMode,
    /// Optional one-time token required for `POST /api/bootstrap`.
    pub bootstrap_token: Option<String>,
    /// Generate and log a one-time bootstrap token on startup when no admin exists.
    pub bootstrap_auto_token: bool,
    /// Optional Pingora worker thread count override (`GRAVOXY_WORKERS`).
    pub workers: Option<usize>,
    /// TTL in seconds for the SSRF-validated upstream DNS cache (`GRAVOXY_DNS_CACHE_TTL_SECS`).
    pub dns_cache_ttl_secs: u64,
    /// Pingora upstream keep-alive connection pool size (`GRAVOXY_UPSTREAM_POOL_SIZE`).
    pub upstream_pool_size: usize,
    /// Pingora multi-thread work-stealing runtime toggle (`GRAVOXY_WORK_STEALING`).
    pub work_stealing: bool,
}

impl Config {
    /// Read configuration from the environment, applying documented defaults.
    ///
    /// # Errors
    /// Returns an error when a value cannot be parsed, when the policy lists are
    /// empty, or when the admin listener would be reachable off-host without a
    /// TLS terminator in front of it.
    pub fn from_env() -> Result<Self> {
        let data_dir = std::env::var("GRAVOXY_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("data"));

        let admin_addr = parse_addr("GRAVOXY_ADMIN_ADDR", "127.0.0.1:8787")?;
        let proxy_addr = parse_addr("GRAVOXY_PROXY_ADDR", "0.0.0.0:8088")?;
        let proxy_tls_addr = parse_optional_addr("GRAVOXY_PROXY_TLS_ADDR")?;

        // Default policy: the operator's private ranges, common web ports. This is
        // a starting point, not a recommendation; real deployments set both vars.
        let networks = env_list("GRAVOXY_UPSTREAM_NETWORKS").unwrap_or_else(|| {
            vec![
                "10.0.0.0/8".to_string(),
                "172.16.0.0/12".to_string(),
                "192.168.0.0/16".to_string(),
            ]
        });
        let ports = match std::env::var("GRAVOXY_UPSTREAM_PORTS") {
            Ok(raw) => raw
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<u16>().context("GRAVOXY_UPSTREAM_PORTS entry"))
                .collect::<Result<Vec<u16>>>()?,
            Err(_) => vec![80, 443, 8080, 8443],
        };
        let upstream_policy =
            UpstreamPolicy::new(&networks, &ports).context("upstream policy")?;

        let configured_origins = env_list("GRAVOXY_ALLOWED_ORIGINS").filter(|v| !v.is_empty());
        let explicit_allowed_origins = configured_origins.is_some();
        let allowed_origins = configured_origins.unwrap_or_else(|| default_allowed_origins(admin_addr));

        // Gravoxy must never be pointed at itself through the public proxy
        // (SEC-01, SEC-03). All listeners are denied as destinations.
        let mut denied_listeners = vec![admin_addr, proxy_addr];
        let mut denied_ports = vec![admin_addr.port(), proxy_addr.port()];
        if let Some(tls_addr) = proxy_tls_addr {
            denied_listeners.push(tls_addr);
            denied_ports.push(tls_addr.port());
        }
        let upstream_policy = upstream_policy.deny_listeners(&denied_listeners);

        let stream_entries = env_list("GRAVOXY_STREAM_PORTS").unwrap_or_default();
        let stream_ports = StreamPortPolicy::parse_entries(&stream_entries)
            .context("stream port policy")?
            .deny_ports(&denied_ports);

        let trusted_proxies = env_list("GRAVOXY_TRUSTED_PROXIES")
            .unwrap_or_default()
            .iter()
            .map(|raw| Network::parse(raw))
            .collect::<Result<Vec<_>, _>>()
            .context("GRAVOXY_TRUSTED_PROXIES")?;

        let geoip_city_path = resolve_mmdb_path(
            &["GRAVOXY_GEOIP_CITY_DB", "GRAVOXY_GEOIP_DB"],
            data_dir.join("geoip").join("GeoLite2-City.mmdb"),
        );
        let geoip_asn_path = resolve_mmdb_path(
            &["GRAVOXY_GEOIP_ASN_DB"],
            data_dir.join("geoip").join("GeoLite2-ASN.mmdb"),
        );

        let cookie_secure = match std::env::var("GRAVOXY_COOKIE_SECURE") {
            Ok(raw) => CookieSecureMode::parse(&raw)?,
            Err(_) => CookieSecureMode::Auto,
        };
        let bootstrap_token = std::env::var("GRAVOXY_BOOTSTRAP_TOKEN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let bootstrap_auto_token =
            std::env::var("GRAVOXY_BOOTSTRAP_AUTO_TOKEN").as_deref() == Ok("1");
        let workers = std::env::var("GRAVOXY_WORKERS")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&n| n > 0);
        let dns_cache_ttl_secs = std::env::var("GRAVOXY_DNS_CACHE_TTL_SECS")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(30);
        let upstream_pool_size = std::env::var("GRAVOXY_UPSTREAM_POOL_SIZE")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(128);
        let work_stealing = match std::env::var("GRAVOXY_WORK_STEALING") {
            Ok(raw) => !matches!(raw.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no" | "off"),
            Err(_) => true,
        };

        let config = Self {
            data_dir,
            admin_addr,
            proxy_addr,
            proxy_tls_addr,
            upstream_policy,
            stream_ports,
            trusted_proxies,
            geoip_city_path,
            geoip_asn_path,
            allowed_origins,
            explicit_allowed_origins,
            cookie_secure,
            bootstrap_token,
            bootstrap_auto_token,
            workers,
            dns_cache_ttl_secs,
            upstream_pool_size,
            work_stealing,
        };
        config.check_listeners()?;
        Ok(config)
    }

    /// Refuse an admin listener that is reachable off-host without TLS.
    ///
    /// SEC-01 asks for a private listener with TLS. This build terminates TLS in
    /// front of the process (a reverse proxy on the same host) rather than in it,
    /// so the process refuses to be the off-host exposure point itself: a public
    /// bind would otherwise publish passwords and session cookies in clear text.
    fn check_listeners(&self) -> Result<()> {
        let loopback = self.admin_addr.ip().is_loopback()
            || std::env::var("GRAVOXY_ALLOW_PUBLIC_ADMIN").as_deref() == Ok("1");
        if !loopback {
            bail!(
                "refusing to bind the admin listener to {} without TLS in front of it; \
                 keep it on loopback and put a TLS terminator in front, or set \
                 GRAVOXY_ALLOW_PUBLIC_ADMIN=1 if that terminator already exists",
                self.admin_addr
            );
        }
        if self.admin_addr == self.proxy_addr {
            bail!("the admin and proxy listeners must not share an address");
        }
        if let Some(tls_addr) = self.proxy_tls_addr {
            if tls_addr == self.admin_addr || tls_addr == self.proxy_addr {
                bail!("the proxy TLS listener must not share an address with admin or HTTP proxy");
            }
        }
        Ok(())
    }

    /// Directory holding the active snapshot file.
    pub fn snapshot_dir(&self) -> PathBuf {
        self.data_dir.join("snapshots")
    }

    /// Directory holding TLS material, referenced but never copied into a revision.
    pub fn tls_dir(&self) -> PathBuf {
        self.data_dir.join("tls")
    }

    /// Directory holding private API tokens (e.g. Cloudflare) with 0600 permissions.
    pub fn secrets_dir(&self) -> PathBuf {
        self.data_dir.join("secrets")
    }

    /// Directory holding redacted runtime log files.
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// Path of the libSQL database file.
    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("gravoxy.db")
    }
}

fn default_allowed_origins(admin_addr: SocketAddr) -> Vec<String> {
    let mut origins = vec![format!("http://{admin_addr}"), format!("https://{admin_addr}")];
    if is_loopback(admin_addr.ip()) {
        let port = admin_addr.port();
        for host in ["127.0.0.1", "localhost", "[::1]"] {
            for scheme in ["http", "https"] {
                let candidate = format!("{scheme}://{host}:{port}");
                if !origins.iter().any(|o| o == &candidate) {
                    origins.push(candidate);
                }
            }
        }
    }
    origins
}

fn parse_addr(var: &str, default: &str) -> Result<SocketAddr> {
    let raw = std::env::var(var).unwrap_or_else(|_| default.to_string());
    raw.parse()
        .with_context(|| format!("{var} must be an address like 127.0.0.1:8787, got {raw}"))
}

fn resolve_mmdb_path(env_vars: &[&str], default_path: PathBuf) -> Option<PathBuf> {
    for var in env_vars {
        if let Ok(raw) = std::env::var(var) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed));
            }
        }
    }
    default_path.exists().then_some(default_path)
}

fn parse_optional_addr(var: &str) -> Result<Option<SocketAddr>> {
    match std::env::var(var) {
        Ok(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(
                    trimmed
                        .parse::<SocketAddr>()
                        .with_context(|| format!("{var} must be host:port (got {trimmed})"))?,
                ))
            }
        }
        Err(_) => Ok(None),
    }
}

fn env_list(var: &str) -> Option<Vec<String>> {
    std::env::var(var).ok().map(|raw| {
        raw.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    })
}

/// Where the built SPA lives. Missing in development, where Vite serves it.
pub fn static_dir(data_dir: &Path) -> PathBuf {
    let from_env = std::env::var("GRAVOXY_STATIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("web/dist"));
    if from_env.exists() {
        return from_env;
    }
    let beside_data = data_dir.join("public");
    if beside_data.exists() {
        return beside_data;
    }
    from_env
}

/// Whether an address counts as loopback for the bootstrap gate.
pub fn is_loopback(addr: IpAddr) -> bool {
    match addr {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback()) || v6.is_loopback(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn is_loopback_should_accept_v4_and_mapped_v6() {
        assert!(is_loopback("127.0.0.1".parse().unwrap()));
        assert!(is_loopback("::1".parse().unwrap()));
        assert!(is_loopback("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_loopback("10.0.0.1".parse().unwrap()));
        assert!(!is_loopback("::ffff:10.0.0.1".parse().unwrap()));
    }

    #[test]
    fn snapshot_paths_should_live_under_data_dir() {
        let cfg = Config {
            data_dir: PathBuf::from("/var/lib/gravoxy"),
            admin_addr: "127.0.0.1:8787".parse().unwrap(),
            proxy_addr: "0.0.0.0:8088".parse().unwrap(),
            proxy_tls_addr: None,
            upstream_policy: UpstreamPolicy::new(&["10.0.0.0/8".to_string()], &[80]).unwrap(),
            stream_ports: StreamPortPolicy::default(),
            trusted_proxies: Vec::new(),
            geoip_city_path: None,
            geoip_asn_path: None,
            allowed_origins: Vec::new(),
            explicit_allowed_origins: false,
            cookie_secure: CookieSecureMode::Auto,
            bootstrap_token: None,
            bootstrap_auto_token: false,
            workers: None,
            dns_cache_ttl_secs: 30,
            upstream_pool_size: 128,
            work_stealing: true,
        };
        assert_eq!(
            cfg.snapshot_dir(),
            PathBuf::from("/var/lib/gravoxy/snapshots")
        );
        assert_eq!(cfg.tls_dir(), PathBuf::from("/var/lib/gravoxy/tls"));
        assert_eq!(cfg.database_path(), PathBuf::from("/var/lib/gravoxy/gravoxy.db"));
    }

    #[test]
    fn check_listeners_should_reject_tls_listener_collisions() {
        let base = Config {
            data_dir: PathBuf::from("/tmp/gravoxy"),
            admin_addr: "127.0.0.1:8787".parse().unwrap(),
            proxy_addr: "0.0.0.0:8088".parse().unwrap(),
            proxy_tls_addr: Some("0.0.0.0:8088".parse().unwrap()),
            upstream_policy: UpstreamPolicy::new(&["10.0.0.0/8".to_string()], &[80]).unwrap(),
            stream_ports: StreamPortPolicy::default(),
            trusted_proxies: Vec::new(),
            geoip_city_path: None,
            geoip_asn_path: None,
            allowed_origins: Vec::new(),
            explicit_allowed_origins: false,
            cookie_secure: CookieSecureMode::Auto,
            bootstrap_token: None,
            bootstrap_auto_token: false,
            workers: None,
            dns_cache_ttl_secs: 30,
            upstream_pool_size: 128,
            work_stealing: true,
        };
        assert!(base.check_listeners().is_err());

        let mut admin_clash = base.clone();
        admin_clash.proxy_tls_addr = Some("127.0.0.1:8787".parse().unwrap());
        assert!(admin_clash.check_listeners().is_err());

        let mut ok_cfg = base;
        ok_cfg.proxy_tls_addr = Some("0.0.0.0:8443".parse().unwrap());
        assert!(ok_cfg.check_listeners().is_ok());
    }
}
