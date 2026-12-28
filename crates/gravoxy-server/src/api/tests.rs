#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use axum::http::{header, HeaderMap};
use gravoxy_core::routing::HostType;

use super::auth::cookie_value;
use super::origin::check_origin;
use super::new_correlation;
use super::revisions::{build_payload, host_detail_json, HostInput};

fn sample_host(hostname: &str, upstream: &str) -> HostInput {
    HostInput {
        hostname: hostname.to_string(),
        host_type: HostType::Proxy,
        upstream: upstream.to_string(),
        load_balance: None,
        redirect: None,
        access_list: None,
        websockets: false,
        block_exploits: false,
        certificate: None,
        force_https: false,
        hsts: false,
        custom_config: None,
        enabled: true,
    }
}

#[test]
fn origin_should_be_checked_against_allowlist_and_same_host() {
    let allowed = vec![
        "https://ok.example".to_string(),
        "http://localhost:8787".to_string(),
    ];

    let mut bad = HeaderMap::new();
    bad.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    assert!(!check_origin(&bad, &allowed, false, false));

    let mut cross_site_with_host = HeaderMap::new();
    cross_site_with_host.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    cross_site_with_host.insert(header::HOST, "localhost:8787".parse().unwrap());
    assert!(!check_origin(&cross_site_with_host, &allowed, false, false));

    let mut null_origin = HeaderMap::new();
    null_origin.insert(header::ORIGIN, "null".parse().unwrap());
    null_origin.insert(header::HOST, "localhost:8787".parse().unwrap());
    assert!(!check_origin(&null_origin, &allowed, false, false));

    let mut ok = HeaderMap::new();
    ok.insert(header::ORIGIN, "https://ok.example".parse().unwrap());
    assert!(check_origin(&ok, &allowed, true, false));

    let mut localhost_ok = HeaderMap::new();
    localhost_ok.insert(header::ORIGIN, "http://localhost:8787".parse().unwrap());
    assert!(check_origin(&localhost_ok, &allowed, false, false));

    let mut same_host = HeaderMap::new();
    same_host.insert(header::ORIGIN, "https://panel.company.com".parse().unwrap());
    same_host.insert(header::HOST, "panel.company.com".parse().unwrap());
    assert!(check_origin(&same_host, &allowed, false, false));
    assert!(!check_origin(&same_host, &allowed, true, false));

    let mut proxied = HeaderMap::new();
    proxied.insert(header::ORIGIN, "https://edge.company.com".parse().unwrap());
    proxied.insert(header::HOST, "127.0.0.1:8787".parse().unwrap());
    proxied.insert("x-forwarded-host", "edge.company.com".parse().unwrap());
    proxied.insert("x-forwarded-proto", "https".parse().unwrap());
    assert!(!check_origin(&proxied, &allowed, false, false));
    assert!(check_origin(&proxied, &allowed, false, true));

    assert!(check_origin(&HeaderMap::new(), &allowed, true, false));
}

#[test]
fn cookie_extraction_should_handle_present_and_empty() {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::COOKIE,
        "theme=dark; gravoxy_session=abc123; x=1".parse().unwrap(),
    );
    assert_eq!(cookie_value(&headers), Some("abc123".to_string()));
    assert_eq!(cookie_value(&HeaderMap::new()), None);

    let mut empty = HeaderMap::new();
    empty.insert(header::COOKIE, "gravoxy_session=".parse().unwrap());
    assert_eq!(cookie_value(&empty), None);
}

#[test]
fn payload_builder_should_validate_inputs() {
    assert!(build_payload(&[sample_host("app.example.com", "ftp://x")]).is_err());

    let payload = build_payload(&[sample_host("App.Example.com", "http://203.0.113.10:8080")]).unwrap();
    assert_eq!(payload.hosts[0].hostname.as_str(), "app.example.com");
}

#[test]
fn correlation_should_be_hex_and_unique() {
    let a = new_correlation();
    let b = new_correlation();
    assert_eq!(a.len(), 16);
    assert_ne!(a, b);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn host_detail_json_should_format_upstreams_as_strings() {
    let mut host = gravoxy_core::revision::ProxyHost::proxy(
        gravoxy_core::Hostname::parse("proxy.example.com").unwrap(),
        gravoxy_core::Upstream::parse("http://172.17.0.2:8080").unwrap(),
    );
    host.load_balance = Some(gravoxy_core::load_balance::LoadBalanceConfig {
        strategy: gravoxy_core::load_balance::LbStrategy::LeastConn,
        targets: vec![gravoxy_core::load_balance::UpstreamTarget {
            upstream: gravoxy_core::Upstream::parse("https://172.17.0.3:8443").unwrap(),
            weight: 3,
        }],
        fail_cooldown_secs: 20,
    });
    host.hsts = true;
    host.custom_config = Some("proxy_read_timeout 60s;".to_string());

    let val = host_detail_json(&host);
    assert_eq!(val["upstream"], "http://172.17.0.2:8080");
    assert_eq!(val["load_balance"]["targets"][0]["upstream"], "https://172.17.0.3:8443");
    assert_eq!(val["load_balance"]["targets"][0]["weight"], 3);
    assert_eq!(val["hsts"], true);
    assert_eq!(val["custom_config"], "proxy_read_timeout 60s;");
}
