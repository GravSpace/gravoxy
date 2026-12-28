#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::net::IpAddr;
use std::path::Path;

use gravoxy_core::policy::Network;
use hyper::header::HeaderValue;
use hyper::HeaderMap;
use time::OffsetDateTime;

use super::events::{list_events, render_csv};
use super::geo::GeoResolver;
use super::privacy::{
    classify_ip_scope, csv_escape, extract_referer_host, format_stored_ip, redact_query,
    resolve_client_ip, split_path_query,
};
use super::query::{load_dashboard_traffic, load_overview, AnalyticsFilter};
use super::ua::parse_user_agent;
use super::{flush_batch, prune_older_than, AccessEvent};

#[test]
fn parse_user_agent_should_classify_browsers_bots_and_cli() {
    let chrome = parse_user_agent(Some(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36",
    ));
    assert_eq!((chrome.kind, chrome.name, chrome.os), ("browser", "Chrome", "macOS"));

    let bot = parse_user_agent(Some("Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)"));
    assert_eq!((bot.kind, bot.name), ("bot", "Googlebot"));

    let cli = parse_user_agent(Some("curl/8.7.1"));
    assert_eq!((cli.kind, cli.name), ("cli", "curl"));

    let empty = parse_user_agent(None);
    assert_eq!(empty.kind, "unknown");
}

#[test]
fn resolve_client_ip_should_ignore_headers_from_untrusted_peer() {
    let peer: IpAddr = "203.0.113.5".parse().unwrap();
    let mut headers = HeaderMap::new();
    headers.insert("cf-connecting-ip", HeaderValue::from_static("198.51.100.7"));
    headers.insert("x-forwarded-for", HeaderValue::from_static("198.51.100.8"));

    assert_eq!(resolve_client_ip(peer, &headers, &[]), peer);

    let trusted = vec![Network::parse("203.0.113.0/24").unwrap()];
    assert_eq!(
        resolve_client_ip(peer, &headers, &trusted),
        "198.51.100.7".parse::<IpAddr>().unwrap()
    );
}

#[test]
fn privacy_helpers_should_mask_ip_redact_query_and_escape_csv() {
    assert_eq!(
        format_stored_ip("203.0.113.42".parse().unwrap(), true),
        "203.0.113.0/24"
    );
    assert_eq!(
        format_stored_ip("2001:db8:abcd:1234::1".parse().unwrap(), true),
        "2001:db8:abcd::/48"
    );
    assert_eq!(classify_ip_scope("127.0.0.1".parse().unwrap()), "loopback");
    assert_eq!(classify_ip_scope("10.0.0.8".parse().unwrap()), "private");
    assert_eq!(classify_ip_scope("1.1.1.1".parse().unwrap()), "public");

    assert_eq!(
        redact_query("page=2&token=secret&api_key=xyz&ok=1").as_deref(),
        Some("page=2&token=[REDACTED]&api_key=[REDACTED]&ok=1")
    );
    assert_eq!(
        split_path_query("/login?code=abc#frag"),
        ("/login".to_string(), Some("code=[REDACTED]".to_string()))
    );
    assert_eq!(
        extract_referer_host("https://Docs.Example.COM:8443/guide").as_deref(),
        Some("docs.example.com")
    );
    assert_eq!(csv_escape("=cmd|'/C calc'!A0"), "\"'=cmd|'/C calc'!A0\"");
}

#[test]
fn geo_resolver_should_handle_missing_and_present_mmdb() {
    let missing = GeoResolver::open(Some(Path::new("/nonexistent/city.mmdb")), None);
    assert!(!missing.has_city());
    assert!(missing.lookup("1.1.1.1".parse().unwrap()).country.is_none());

    let city = Path::new("data/geoip/GeoLite2-City.mmdb");
    let asn = Path::new("data/geoip/GeoLite2-ASN.mmdb");
    if city.exists() && asn.exists() {
        let geo = GeoResolver::open(Some(city), Some(asn));
        assert!(geo.has_city() && geo.has_asn());
        assert!(geo.lookup("127.0.0.1".parse().unwrap()).country.is_none());
        let public = geo.lookup("8.8.8.8".parse().unwrap());
        assert!(public.country.is_some());
        assert!(public.asn.is_some());
    }
}

#[tokio::test]
async fn batch_query_export_and_retention_should_work_end_to_end() {
    let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
    let conn = db.connect().unwrap();
    crate::db::migrate(&conn).await.unwrap();

    let now = OffsetDateTime::now_utc().unix_timestamp();
    let old = now - 20 * 86_400;
    let mut batch = vec![
        sample_event(now - 60, "203.0.113.10", "app.example.com", "/api", 200, "proxied", "alice"),
        sample_event(now - 30, "198.51.100.2", "app.example.com", "/../etc", 403, "blocked_exploit", "denied"),
        sample_event(old, "192.0.2.1", "old.example.com", "/", 404, "not_found", "anonymous"),
    ];
    flush_batch(&conn, &mut batch).await;
    assert!(batch.is_empty());

    let deleted = prune_older_than(&conn, 14).await.unwrap();
    assert_eq!(deleted, 1);

    let overview = load_overview(&conn, &AnalyticsFilter::default(), 2, true, false)
        .await
        .unwrap();
    assert_eq!(overview.totals.requests, 2);
    assert_eq!(overview.totals.unique_ips, 2);
    assert_eq!(overview.totals.blocked, 1);
    assert_eq!(overview.dropped_events, 2);

    let dash = load_dashboard_traffic(&conn).await.unwrap();
    assert_eq!(dash.requests, 2);

    let (events, total) = list_events(&conn, &AnalyticsFilter::default(), 20, 0)
        .await
        .unwrap();
    assert_eq!(total, 2);
    let csv = render_csv(&events);
    assert!(csv.contains("app.example.com"));
    assert!(csv.contains("blocked_exploit"));
}

fn sample_event(
    ts: i64,
    ip: &str,
    host: &str,
    path: &str,
    status: u16,
    outcome: &'static str,
    actor: &str,
) -> AccessEvent {
    AccessEvent {
        ts,
        created_at: OffsetDateTime::from_unix_timestamp(ts)
            .unwrap()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap(),
        client_ip: ip.to_string(),
        ip_scope: "public",
        country: Some("ID".to_string()),
        city: Some("Jakarta".to_string()),
        asn: Some(13335),
        asn_org: Some("Cloudflare".to_string()),
        actor: actor.to_string(),
        host: host.to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        query_redacted: None,
        status,
        outcome,
        scheme: "https",
        upstream: Some("10.0.0.5:8080".to_string()),
        latency_ms: 12,
        resp_bytes: 512,
        origin: None,
        referer_host: Some("google.com".to_string()),
        referer: Some("https://google.com/".to_string()),
        user_agent: Some("curl/8.7.1".to_string()),
        agent_kind: "cli",
        agent_name: "curl",
        os_name: "Linux",
        acl_id: None,
    }
}
