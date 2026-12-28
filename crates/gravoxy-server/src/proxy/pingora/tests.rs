#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use base64::Engine;
use gravoxy_core::access_list::{AccessAuthUser, AccessList, IpAction, IpRule};
use gravoxy_core::ids::{AccessListId, CertificateId, RevisionId};
use gravoxy_core::load_balance::{LbStrategy, LoadBalanceConfig, UpstreamTarget};
use gravoxy_core::policy::UpstreamPolicy;
use gravoxy_core::stream::StreamPortPolicy;
use gravoxy_core::revision::{ProxyHost, RevisionPayload};
use gravoxy_core::routing::{RedirectConfig, RedirectScheme};
use gravoxy_core::snapshot::Snapshot;
use gravoxy_core::{Hostname, Upstream};
use pingora::listeners::tls::TlsSettings;
use pingora::listeners::TcpSocketOptions;
use pingora::proxy::http_proxy_service;
use pingora::server::configuration::{Opt, ServerConf};
use pingora::server::Server;
use time::OffsetDateTime;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use super::GravoxyProxy;
use crate::acme::ChallengeRegistry;
use crate::analytics::geo::GeoResolver;
use crate::analytics::AnalyticsSink;
use crate::config::{Config, CookieSecureMode};
use crate::proxy::dns_cache::DnsCache;
use crate::proxy::load_balancer::LbRuntime;
use crate::proxy::log_sink::LogSink;
use crate::proxy::rate_limit::RateLimiter;
use crate::proxy::ProxyState;
use crate::runtime_policy::RuntimePolicy;
use crate::runtime_settings::RuntimeSettings;
use crate::snapshot_store::SnapshotStore;
use crate::tls_listener::{CertificateCache, SniResolver};

const VALID_CHAIN: &str = include_str!("../../../tests/fixtures/valid.chain.pem");
const VALID_KEY: &str = include_str!("../../../tests/fixtures/valid.key.pem");

struct TestHarness {
    http_addr: SocketAddr,
    tls_addr: SocketAddr,
    snapshots: Arc<SnapshotStore>,
    upstream_addr: SocketAddr,
    dead_port: u16,
    lock: Mutex<()>,
}

fn pick_free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn spawn_mock_upstream() -> SocketAddr {
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std_listener.set_nonblocking(true).unwrap();
    let addr = std_listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let listener = TcpListener::from_std(std_listener).unwrap();
            while let Ok((mut sock, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let Ok(n) = sock.read(&mut buf).await else { return };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    if req.to_ascii_lowercase().contains("upgrade: websocket") {
                        let resp = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n";
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let mut echo = [0u8; 64];
                        if let Ok(m) = sock.read(&mut echo).await {
                            if m > 0 {
                                let _ = sock.write_all(&echo[..m]).await;
                            }
                        }
                        return;
                    }
                    let body = if req.starts_with("GET /big ") {
                        "x".repeat(4096)
                    } else {
                        req
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nServer: mock-origin\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });
    });
    addr
}

fn harness() -> &'static TestHarness {
    static HARNESS: OnceLock<TestHarness> = OnceLock::new();
    HARNESS.get_or_init(|| {
        let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
        let tls_dir = dir.path().join("tls");
        std::fs::create_dir_all(&tls_dir).unwrap();
        std::fs::write(tls_dir.join("cert_1234.chain.pem"), VALID_CHAIN).unwrap();
        std::fs::write(tls_dir.join("cert_1234.key.pem"), VALID_KEY).unwrap();

        let upstream_addr = spawn_mock_upstream();
        let dead_port = pick_free_port();
        let admin_addr: SocketAddr = ([127, 0, 0, 1], pick_free_port()).into();
        let http_addr: SocketAddr = ([127, 0, 0, 1], pick_free_port()).into();
        let tls_addr: SocketAddr = ([127, 0, 0, 1], pick_free_port()).into();

        let mut allowed_ports = vec![upstream_addr.port(), dead_port, admin_addr.port()];
        allowed_ports.sort_unstable();
        allowed_ports.dedup();
        let cfg = Config {
            data_dir: dir.path().to_path_buf(),
            admin_addr,
            proxy_addr: http_addr,
            proxy_tls_addr: Some(tls_addr),
            upstream_policy: UpstreamPolicy::new(&["127.0.0.0/8".into()], &allowed_ports)
                .unwrap()
                .deny_listeners(&[admin_addr, http_addr, tls_addr]),
            stream_ports: StreamPortPolicy::default(),
            trusted_proxies: Vec::new(),
            geoip_city_path: None,
            geoip_asn_path: None,
            allowed_origins: Vec::new(),
            explicit_allowed_origins: false,
            cookie_secure: CookieSecureMode::Auto,
            bootstrap_token: None,
            bootstrap_auto_token: false,
            workers: Some(2),
            dns_cache_ttl_secs: 30,
            upstream_pool_size: 16,
            work_stealing: true,
        };

        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let snapshots = Arc::new(store);
        let state = ProxyState {
            snapshots: Arc::clone(&snapshots),
            challenges: ChallengeRegistry::default(),
            lb: Arc::new(LbRuntime::default()),
            dns_cache: Arc::new(DnsCache::new(Duration::from_secs(30))),
            rate_limiter: Arc::new(RateLimiter::default()),
            logs: LogSink::default(),
            analytics: AnalyticsSink::default(),
            runtime_settings: Arc::new(RuntimeSettings::default()),
            runtime_policy: Arc::new(RuntimePolicy::new(&cfg, None)),
            geo: Arc::new(GeoResolver::open(None, None)),
        };
        let sni = SniResolver::new(Arc::clone(&snapshots), tls_dir, Arc::new(CertificateCache::default()));

        std::thread::spawn(move || {
            let conf = ServerConf {
                threads: 2,
                upstream_keepalive_pool_size: 16,
                ..ServerConf::default()
            };
            let mut server = Server::new_with_opt_and_conf(Opt::default(), conf);
            server.bootstrap();
            let mut svc = http_proxy_service(&server.configuration, GravoxyProxy { state });
            svc.add_tcp_with_settings(&http_addr.to_string(), TcpSocketOptions::default());
            let mut tls_settings = TlsSettings::with_callbacks(Box::new(sni)).unwrap();
            tls_settings.enable_h2();
            svc.add_tls_with_settings(&tls_addr.to_string(), Some(TcpSocketOptions::default()), tls_settings);
            server.add_service(svc);
            server.run_forever();
        });

        for _ in 0..50 {
            if std::net::TcpStream::connect(http_addr).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        // Verify empty snapshot returns 503 before any test publishes routes.
        {
            use std::io::{Read, Write};
            let mut sock = std::net::TcpStream::connect(http_addr).unwrap();
            sock.write_all(b"GET / HTTP/1.1\r\nHost: a.test\r\nConnection: close\r\n\r\n").unwrap();
            let mut out = Vec::new();
            let _ = sock.read_to_end(&mut out);
            let txt = String::from_utf8_lossy(&out);
            assert!(txt.starts_with("HTTP/1.1 503"), "empty snapshot got: {txt}");
        }

        TestHarness { http_addr, tls_addr, snapshots, upstream_addr, dead_port, lock: Mutex::new(()) }
    })
}

async fn send_raw(addr: SocketAddr, raw: &str) -> String {
    let mut sock = TcpStream::connect(addr).await.unwrap();
    sock.write_all(raw.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(3), sock.read_to_end(&mut out)).await;
    String::from_utf8_lossy(&out).to_string()
}

fn build_snapshot(hosts: Vec<ProxyHost>, acls: Vec<AccessList>) -> Snapshot {
    let mut payload = RevisionPayload::new(hosts);
    payload.access_lists = acls;
    Snapshot::build(&RevisionId::new("rev_aa01").unwrap(), &payload, OffsetDateTime::UNIX_EPOCH)
}

fn proxy_host(name: &str, upstream_url: &str) -> ProxyHost {
    ProxyHost::proxy(Hostname::parse(name).unwrap(), Upstream::parse(upstream_url).unwrap())
}

#[tokio::test]
async fn pingora_routing_redirects_exploits_and_ssrf() {
    let h = harness();
    let _g = h.lock.lock().await;
    let up = format!("http://127.0.0.1:{}", h.upstream_addr.port());
    let mut force_tls = proxy_host("tls-only.test", &up);
    force_tls.force_https = true;
    let mut exploited = proxy_host("sec.test", &up);
    exploited.block_exploits = true;
    let mut redir = proxy_host("old.test", &up);
    redir.host_type = gravoxy_core::routing::HostType::Redirect;
    redir.upstream = None;
    redir.redirect = Some(RedirectConfig { forward_scheme: RedirectScheme::Https, forward_domain: "new.test".into(), status_code: 301, preserve_path: true });
    let self_proxy = proxy_host("self.test", &format!("http://127.0.0.1:{}", h.http_addr.port()));

    h.snapshots.publish_blocking(&build_snapshot(vec![force_tls, exploited, redir, self_proxy], vec![])).unwrap();

    let unknown = send_raw(h.http_addr, "GET / HTTP/1.1\r\nHost: nope.test\r\nConnection: close\r\n\r\n").await;
    assert!(unknown.starts_with("HTTP/1.1 404"), "got: {unknown}");
    let r_https = send_raw(h.http_addr, "GET /x?a=1 HTTP/1.1\r\nHost: tls-only.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_https.starts_with("HTTP/1.1 308") && r_https.contains("https://tls-only.test/x?a=1"), "got: {r_https}");
    let r_redir = send_raw(h.http_addr, "GET /p HTTP/1.1\r\nHost: old.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_redir.starts_with("HTTP/1.1 301") && r_redir.contains("https://new.test/p"), "got: {r_redir}");
    let r_exp = send_raw(h.http_addr, "GET /.env HTTP/1.1\r\nHost: sec.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_exp.starts_with("HTTP/1.1 403"), "got: {r_exp}");
    let r_ssrf = send_raw(h.http_addr, "GET / HTTP/1.1\r\nHost: self.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_ssrf.starts_with("HTTP/1.1 502"), "got: {r_ssrf}");
}

#[tokio::test]
async fn pingora_acl_headers_directives_body_lb_and_ws() {
    let h = harness();
    let _g = h.lock.lock().await;
    let up = format!("http://127.0.0.1:{}", h.upstream_addr.port());

    let acl_id = AccessListId::new("acl_0001").unwrap();
    let hash = crate::auth::hash_password("secret-pw-123").unwrap();
    let acl = AccessList {
        id: acl_id.clone(), name: "Basic".into(), satisfy_any: false, pass_auth: false,
        clients: vec![IpRule { action: IpAction::Allow, cidr: "127.0.0.0/8".into() }],
        auth_users: vec![AccessAuthUser { username: "op".into(), password_hash: hash }],
    };
    let mut acl_host = proxy_host("acl.test", &up);
    acl_host.access_list = Some(acl_id);

    let mut dir_host = proxy_host("dir.test", &up);
    dir_host.custom_config = Some([
        "server_tokens off;",
        "proxy_set_header X-Custom yes;",
        "add_header X-Resp ok always;",
        "remove_header Server;",
        "client_max_body_size 1k;",
        "proxy_max_response_size 1k;",
        "rate_limit 2/m;",
        "location /old {\n    rewrite /old /new;\n}",
        "location = /ret {\n    return 200 \"pong\";\n}",
        "location /ro {\n    allow_methods GET;\n}",
    ].join("\n"));

    let mut lb_host = proxy_host("lb.test", &up);
    lb_host.load_balance = Some(LoadBalanceConfig {
        strategy: LbStrategy::RoundRobin, fail_cooldown_secs: 5,
        targets: vec![
            UpstreamTarget { upstream: Upstream::parse(&format!("http://127.0.0.1:{}", h.dead_port)).unwrap(), weight: 1 },
            UpstreamTarget { upstream: Upstream::parse(&up).unwrap(), weight: 1 },
        ],
    });
    let mut ws_host = proxy_host("ws.test", &up);
    ws_host.websockets = true;

    h.snapshots.publish_blocking(&build_snapshot(vec![acl_host, dir_host, lb_host, ws_host], vec![acl])).unwrap();

    let no_auth = send_raw(h.http_addr, "GET / HTTP/1.1\r\nHost: acl.test\r\nConnection: close\r\n\r\n").await;
    assert!(no_auth.starts_with("HTTP/1.1 401") && no_auth.to_ascii_lowercase().contains("www-authenticate"), "got: {no_auth}");
    let creds = base64::engine::general_purpose::STANDARD.encode("op:secret-pw-123");
    let ok_auth = send_raw(h.http_addr, &format!("GET / HTTP/1.1\r\nHost: acl.test\r\nAuthorization: Basic {creds}\r\nX-Forwarded-For: 9.9.9.9\r\nConnection: close\r\n\r\n")).await;
    assert!(ok_auth.starts_with("HTTP/1.1 200") && !ok_auth.contains("Basic ") && ok_auth.to_ascii_lowercase().contains("x-forwarded-host: acl.test"), "got: {ok_auth}");

    let r_ret = send_raw(h.http_addr, "GET /ret HTTP/1.1\r\nHost: dir.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_ret.starts_with("HTTP/1.1 200") && r_ret.ends_with("pong"), "got: {r_ret}");
    let r_rw = send_raw(h.http_addr, "GET /old/item HTTP/1.1\r\nHost: dir.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_rw.starts_with("HTTP/1.1 200") && r_rw.contains("GET /new/item") && r_rw.to_ascii_lowercase().contains("x-custom: yes") && r_rw.to_ascii_lowercase().contains("x-resp: ok") && !r_rw.to_ascii_lowercase().contains("server: mock-origin"), "got: {r_rw}");
    let r_ret2 = send_raw(h.http_addr, "GET /ret HTTP/1.1\r\nHost: dir.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_ret2.starts_with("HTTP/1.1 200"), "2nd /ret got: {r_ret2}");
    let r_429 = send_raw(h.http_addr, "GET /ret HTTP/1.1\r\nHost: dir.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_429.starts_with("HTTP/1.1 429"), "3rd /ret got: {r_429}");

    let mut body_host = proxy_host("body.test", &up);
    body_host.custom_config = Some("client_max_body_size 1k;\nproxy_max_response_size 1k;\nlocation /ro {\n    allow_methods GET;\n}".into());
    h.snapshots.publish_blocking(&build_snapshot(vec![body_host, proxy_host("lb.test", &up), ws_host_copy(&up)], vec![])).unwrap();
    let r_413 = send_raw(h.http_addr, &format!("POST / HTTP/1.1\r\nHost: body.test\r\nContent-Length: 2048\r\nConnection: close\r\n\r\n{}", "a".repeat(2048))).await;
    assert!(r_413.starts_with("HTTP/1.1 413"), "got: {r_413}");
    let r_405 = send_raw(h.http_addr, "POST /ro HTTP/1.1\r\nHost: body.test\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
    assert!(r_405.starts_with("HTTP/1.1 405"), "got: {r_405}");
    let r_big = send_raw(h.http_addr, "GET /big HTTP/1.1\r\nHost: body.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_big.starts_with("HTTP/1.1 502"), "got: {r_big}");

    let mut lb_only = proxy_host("lb.test", &up);
    lb_only.load_balance = Some(LoadBalanceConfig {
        strategy: LbStrategy::RoundRobin, fail_cooldown_secs: 5,
        targets: vec![
            UpstreamTarget { upstream: Upstream::parse(&format!("http://127.0.0.1:{}", h.dead_port)).unwrap(), weight: 1 },
            UpstreamTarget { upstream: Upstream::parse(&up).unwrap(), weight: 1 },
        ],
    });
    h.snapshots.publish_blocking(&build_snapshot(vec![lb_only, ws_host_copy(&up)], vec![])).unwrap();
    let r_lb = send_raw(h.http_addr, "GET /failover HTTP/1.1\r\nHost: lb.test\r\nConnection: close\r\n\r\n").await;
    assert!(r_lb.starts_with("HTTP/1.1 200"), "got: {r_lb}");

    let mut ws = TcpStream::connect(h.http_addr).await.unwrap();
    ws.write_all(b"GET /ws HTTP/1.1\r\nHost: ws.test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").await.unwrap();
    let mut hdr = [0u8; 256];
    let n = ws.read(&mut hdr).await.unwrap();
    assert!(String::from_utf8_lossy(&hdr[..n]).starts_with("HTTP/1.1 101"));
    ws.write_all(b"ping-ws").await.unwrap();
    let mut echo = [0u8; 32];
    let m = tokio::time::timeout(Duration::from_secs(2), ws.read(&mut echo)).await.unwrap().unwrap();
    assert_eq!(&echo[..m], b"ping-ws");
}

fn ws_host_copy(up: &str) -> ProxyHost {
    let mut ws_host = proxy_host("ws.test", up);
    ws_host.websockets = true;
    ws_host
}

#[tokio::test]
async fn pingora_tls_dynamic_sni_fail_closed_and_mismatch() {
    let h = harness();
    let _g = h.lock.lock().await;
    let up = format!("http://127.0.0.1:{}", h.upstream_addr.port());
    let mut tls_host = proxy_host("app.example.com", &up);
    tls_host.certificate = Some(CertificateId::new("cert_1234").unwrap());
    h.snapshots.publish_blocking(&build_snapshot(vec![tls_host], vec![])).unwrap();

    let tls_addr = h.tls_addr;
    let res = tokio::task::spawn_blocking(move || {
        use std::io::{Read, Write};
        let mut connector = pingora::tls::ssl::SslConnector::builder(pingora::tls::ssl::SslMethod::tls()).unwrap();
        connector.set_verify(pingora::tls::ssl::SslVerifyMode::NONE);
        let connector = connector.build();

        let bad = std::net::TcpStream::connect(tls_addr).unwrap();
        assert!(connector.connect("unknown.example.com", bad).is_err(), "unknown SNI must abort handshake");

        let ok = std::net::TcpStream::connect(tls_addr).unwrap();
        let mut s1 = connector.connect("app.example.com", ok).unwrap();
        s1.write_all(b"GET / HTTP/1.1\r\nHost: other.example.com\r\nConnection: close\r\n\r\n").unwrap();
        let mut r1 = Vec::new();
        let _ = s1.read_to_end(&mut r1);

        let ok2 = std::net::TcpStream::connect(tls_addr).unwrap();
        let mut s2 = connector.connect("app.example.com", ok2).unwrap();
        s2.write_all(b"GET /tls-ok HTTP/1.1\r\nHost: app.example.com\r\nConnection: close\r\n\r\n").unwrap();
        let mut r2 = Vec::new();
        let _ = s2.read_to_end(&mut r2);

        (String::from_utf8_lossy(&r1).to_string(), String::from_utf8_lossy(&r2).to_string())
    }).await.unwrap();

    assert!(res.0.starts_with("HTTP/1.1 400") || res.0.starts_with("HTTP/1.1 421") || res.0.starts_with("HTTP/1.1 404"), "SNI mismatch got: {}", res.0);
    assert!(res.1.starts_with("HTTP/1.1 200") && res.1.contains("/tls-ok"), "valid TLS got: {}", res.1);
}

#[test]
fn pingora_resolve_authority_supports_http2_and_rejects_mismatch() {
    let mut h2 = pingora::http::RequestHeader::build("GET", b"/", None).unwrap();
    h2.set_uri("https://bench-tls.local/".parse().unwrap());
    assert_eq!(super::request::resolve_authority(&h2), Ok(Some("bench-tls.local")));

    let mut both_ok = pingora::http::RequestHeader::build("GET", b"/", None).unwrap();
    both_ok.set_uri("https://bench-tls.local/".parse().unwrap());
    both_ok.insert_header("host", "BENCH-TLS.LOCAL").unwrap();
    assert_eq!(super::request::resolve_authority(&both_ok), Ok(Some("BENCH-TLS.LOCAL")));

    let mut mismatch = pingora::http::RequestHeader::build("GET", b"/", None).unwrap();
    mismatch.set_uri("https://a.test/".parse().unwrap());
    mismatch.insert_header("host", "b.test").unwrap();
    assert_eq!(super::request::resolve_authority(&mismatch), Err(()));
}
