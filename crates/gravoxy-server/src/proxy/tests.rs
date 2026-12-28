#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::decision::{decide_request, decide_with_sni, Decision};
use super::http_helpers::{origin_form, sanitize_headers, set_forwarded_host, set_host, FORWARDING_HEADERS};
use super::log_sink::LogSink;
use super::match_acme_challenge;
use crate::acme::ChallengeRegistry;
use gravoxy_core::ids::RevisionId;
use gravoxy_core::revision::{ProxyHost, RevisionPayload};
use gravoxy_core::routing::{HostType, RedirectConfig, RedirectScheme};
use gravoxy_core::snapshot::Snapshot;
use gravoxy_core::{Hostname, Upstream};
use hyper::header::{HeaderValue, HOST};
use time::OffsetDateTime;

fn decide(snapshot: Option<&Snapshot>, host_header: Option<&str>, is_tls: bool) -> Decision {
    decide_with_sni(snapshot, host_header, is_tls, None)
}

fn host(name: &str, upstream: &str, force_https: bool) -> ProxyHost {
    let mut h = ProxyHost::proxy(Hostname::parse(name).unwrap(), Upstream::parse(upstream).unwrap());
    h.force_https = force_https;
    h
}

fn snapshot(hosts: Vec<ProxyHost>) -> Snapshot {
    Snapshot::build(
        &RevisionId::new("rev_aaa1").unwrap(),
        &RevisionPayload::new(hosts),
        OffsetDateTime::UNIX_EPOCH,
    )
}

#[test]
fn no_snapshot_and_unknown_host_behave_safely() {
    assert_eq!(decide(None, Some("app.example.com"), false), Decision::NotReady);
    let snap = snapshot(vec![host("app.example.com", "http://203.0.113.10", false)]);
    assert_eq!(
        decide(Some(&snap), Some("other.example.com"), false),
        Decision::UnknownHost
    );
}

#[test]
fn known_and_canonicalised_hosts_route() {
    let snap = snapshot(vec![host("app.example.com", "http://203.0.113.10:8080", false)]);
    assert_eq!(
        decide(Some(&snap), Some("app.example.com"), false),
        Decision::Forward {
            host: "app.example.com".to_string(),
            upstream_host: "203.0.113.10".to_string(),
            upstream_port: 8080,
            https: false,
            load_balance: None,
            access_list: None,
            websockets: false,
            block_exploits: false,
            hsts: false,
            custom_config: None,
            parsed_custom: None,
        }
    );
    assert!(matches!(
        decide(Some(&snap), Some("APP.Example.COM"), false),
        Decision::Forward { .. }
    ));
}

#[test]
fn redirect_404_and_exploit_block_should_work() {
    let mut redir = host("old.example.com", "http://203.0.113.10", false);
    redir.host_type = HostType::Redirect;
    redir.upstream = None;
    redir.redirect = Some(RedirectConfig {
        forward_scheme: RedirectScheme::Https,
        forward_domain: "new.example.com".to_string(),
        status_code: 301,
        preserve_path: true,
    });

    let mut nf = host("dead.example.com", "http://203.0.113.10", false);
    nf.host_type = HostType::NotFound;
    nf.upstream = None;

    let mut guarded = host("guard.example.com", "http://203.0.113.10", false);
    guarded.block_exploits = true;

    let snap = snapshot(vec![redir, nf, guarded]);
    assert_eq!(
        decide_request(Some(&snap), Some("old.example.com"), "/docs?a=1", false, None),
        Decision::Redirect {
            status: 301,
            location: "https://new.example.com/docs?a=1".to_string(),
        }
    );
    assert_eq!(decide(Some(&snap), Some("dead.example.com"), false), Decision::HostNotFound);
    assert_eq!(
        decide_request(Some(&snap), Some("guard.example.com"), "/../../etc/passwd", false, None),
        Decision::ExploitBlocked
    );
    assert_eq!(
        decide_request(Some(&snap), Some("guard.example.com"), "/.env", false, None),
        Decision::ExploitBlocked
    );
    assert_eq!(
        decide_request(Some(&snap), Some("guard.example.com"), "/.git/config", false, None),
        Decision::ExploitBlocked
    );
    assert_eq!(
        decide_request(Some(&snap), Some("guard.example.com"), "/%252e%252e/secret", false, None),
        Decision::ExploitBlocked
    );
}

#[test]
fn bad_authority_and_sni_mismatch_are_rejected() {
    let snap = snapshot(vec![
        host("app.example.com", "http://203.0.113.10", false),
        host("other.example.com", "http://203.0.113.11", false),
    ]);
    assert_eq!(decide(Some(&snap), Some("http://evil.example"), false), Decision::AmbiguousAuthority);
    assert_eq!(decide(Some(&snap), None, false), Decision::AmbiguousAuthority);
    assert_eq!(
        decide_with_sni(Some(&snap), Some("app.example.com"), true, Some("other.example.com")),
        Decision::AmbiguousAuthority
    );
}

#[test]
fn header_and_uri_sanitization_work() {
    let uri: hyper::Uri = "http://app.example.com/deep/path?q=1".parse().unwrap();
    assert_eq!(origin_form(&uri), "/deep/path?q=1");
    let mut headers = hyper::HeaderMap::new();
    headers.insert(HOST, HeaderValue::from_static("evil.example"));
    set_host(&mut headers, "203.0.113.10:8080");
    assert_eq!(headers.get(HOST).unwrap(), "203.0.113.10:8080");

    for name in FORWARDING_HEADERS {
        headers.insert(
            hyper::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_static("evil"),
        );
    }
    headers.insert("te", HeaderValue::from_static("trailers"));
    sanitize_headers(&mut headers, "192.0.2.9:1234".parse().unwrap());
    assert_eq!(headers.get("x-forwarded-for").unwrap(), "192.0.2.9");
    assert!(headers.get("forwarded").is_none());
    assert!(headers.get("x-forwarded-host").is_none());
    assert!(headers.get("te").is_none());

    set_forwarded_host(&mut headers, "proxy.example.com");
    assert_eq!(headers.get("x-forwarded-host").unwrap(), "proxy.example.com");
    // CRLF header injection must be ignored by HeaderValue::from_str.
    set_forwarded_host(&mut headers, "bad\r\nhost.example.com");
    assert_eq!(headers.get("x-forwarded-host").unwrap(), "proxy.example.com");
}

#[tokio::test]
async fn acme_http01_challenge_should_be_served_over_http_and_https() {
    use http_body_util::BodyExt;

    let challenges = ChallengeRegistry::default();
    let logs = LogSink::default();
    challenges.insert("tok123".to_string(), "tok123.thumbprint".to_string());

    let http_res = match_acme_challenge(
        "/.well-known/acme-challenge/tok123",
        &challenges,
        &logs,
        false,
    )
    .expect("http-01 over HTTP");
    assert_eq!(http_res.status(), hyper::StatusCode::OK);
    let http_body = http_res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(http_body.as_ref(), b"tok123.thumbprint");

    let https_res = match_acme_challenge(
        "/.well-known/acme-challenge/tok123?foo=bar",
        &challenges,
        &logs,
        true,
    )
    .expect("http-01 over HTTPS redirect");
    assert_eq!(https_res.status(), hyper::StatusCode::OK);
    let https_body = https_res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(https_body.as_ref(), b"tok123.thumbprint");

    assert!(match_acme_challenge(
        "/.well-known/acme-challenge/missing",
        &challenges,
        &logs,
        true,
    )
    .is_none());
}
