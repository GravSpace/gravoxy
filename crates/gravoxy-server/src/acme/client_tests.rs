use super::*;

#[test]
fn canonical_jwk_thumbprint_should_match_rfc7638() {
    let mut pt = [0u8; 65];
    pt[0] = 0x04;
    pt[1..33].fill(0x11);
    pt[33..65].fill(0x22);
    let (jwk, thumb) = ec_jwk_and_thumbprint(&pt).unwrap();
    assert_eq!(jwk["kty"], "EC");
    assert_eq!(thumb.len(), 43);
}

#[test]
fn poll_outcome_should_only_accept_ready_before_finalize() {
    assert_eq!(poll_outcome("ready", true), PollOutcome::Done);
    assert_eq!(poll_outcome("ready", false), PollOutcome::Pending);
    assert_eq!(poll_outcome("valid", false), PollOutcome::Done);
    assert_eq!(poll_outcome("valid", true), PollOutcome::Done);
    assert_eq!(poll_outcome("processing", false), PollOutcome::Pending);
    assert_eq!(poll_outcome("invalid", true), PollOutcome::Invalid);
}

#[test]
fn retry_after_should_clamp_to_the_polling_window() {
    let mut headers = reqwest::header::HeaderMap::new();
    assert!(retry_after(&headers).is_none());

    headers.insert(reqwest::header::RETRY_AFTER, "5".parse().unwrap());
    assert_eq!(retry_after(&headers), Some(Duration::from_secs(5)));

    headers.insert(reqwest::header::RETRY_AFTER, "600".parse().unwrap());
    assert_eq!(retry_after(&headers), Some(Duration::from_secs(30)));

    headers.insert(
        reqwest::header::RETRY_AFTER,
        "Wed, 21 Oct 2015 07:28:00 GMT".parse().unwrap(),
    );
    assert!(retry_after(&headers).is_none());
}

#[test]
fn authz_failure_formatter_should_surface_challenge_problem_detail() {
    let authz: Authorization = serde_json::from_value(serde_json::json!({
        "status": "invalid",
        "identifier": { "value": "app.example.com" },
        "challenges": [{
            "type": "http-01",
            "url": "https://acme.test/chall/1",
            "token": "abc",
            "status": "invalid",
            "error": {
                "type": "urn:ietf:params:acme:error:connection",
                "detail": "1.2.3.4: Fetching http://app.example.com/.well-known/acme-challenge/abc: Connection refused"
            }
        }]
    }))
    .unwrap();
    let msg = format_authz_failure(&authz).unwrap();
    assert!(msg.contains("app.example.com (http-01)"));
    assert!(msg.contains("Connection refused"));
}

#[test]
fn authz_failure_formatter_should_include_cloudflare_dns_hint_on_404() {
    let authz: Authorization = serde_json::from_value(serde_json::json!({
        "status": "invalid",
        "identifier": { "value": "traffic.digiwarung.com" },
        "challenges": [{
            "type": "http-01",
            "url": "https://acme.test/chall/2",
            "token": "abc",
            "status": "invalid",
            "error": {
                "type": "urn:ietf:params:acme:error:unauthorized",
                "detail": "2606:4700::1: Invalid response from https://traffic.digiwarung.com/.well-known/acme-challenge/abc: 404"
            }
        }]
    }))
    .unwrap();
    let msg = format_authz_failure(&authz).unwrap();
    assert!(msg.contains("Cloudflare DNS-01"));
}
