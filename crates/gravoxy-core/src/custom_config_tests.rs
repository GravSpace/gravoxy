#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;

#[test]
fn parse_should_accept_full_directive_set_and_location() {
    let raw = r#"
# Host-level rules
proxy_set_header X-Env production;
add_header X-App-Env "prod";
remove_header Server;
client_max_body_size 16m;
proxy_max_response_size 32m;
rate_limit 60/m;
proxy_connect_timeout 10s;
proxy_read_timeout 45s;
proxy_send_timeout 30s;
allow 10.0.0.0/8;
deny all;

location /api {
    proxy_read_timeout 90s;
    proxy_set_header X-Env staging;
    rewrite /api /v2;
    add_header X-Scope api;
    add_header X-App-Env "api-override";
}

location /legacy {
    redirect 301 https://new.example.com/app;
}
"#;
    let parsed = parse_custom_config(raw).unwrap();
    assert_eq!(parsed.root.max_body_bytes, Some(16 * 1024 * 1024));
    assert_eq!(parsed.root.max_response_bytes, Some(32 * 1024 * 1024));
    assert_eq!(
        parsed.root.rate_limit,
        Some(RateLimitRule { max_requests: 60, window_secs: 60 })
    );
    assert_eq!(parsed.root.connect_timeout_secs, Some(10));
    assert_eq!(parsed.root.read_timeout_secs, Some(45));
    assert_eq!(parsed.locations.len(), 2);

    let api = parsed.resolve_for_path("/api/users");
    assert_eq!(api.read_timeout_secs, Some(90));
    assert_eq!(
        api.request_headers_set,
        vec![("x-env".to_string(), "staging".to_string())]
    );
    assert_eq!(
        api.response_headers_add,
        vec![
            ("x-app-env".to_string(), "api-override".to_string()),
            ("x-scope".to_string(), "api".to_string()),
        ]
    );
    assert_eq!(
        api.rewrite.as_ref().map(|r| (r.prefix.as_str(), r.replacement.as_str())),
        Some(("/api", "/v2"))
    );

    let legacy = parsed.resolve_for_path("/legacy/old");
    assert_eq!(legacy.redirect.as_ref().map(|r| r.status), Some(301));
}

#[test]
fn parse_should_reject_dangerous_headers_and_nested_locations() {
    assert!(parse_custom_config("proxy_set_header Host evil.com;").is_err());
    assert!(parse_custom_config("add_header Transfer-Encoding chunked;").is_err());
    assert!(parse_custom_config("add_header X-Test bad\r\ninjected;").is_err());
    assert!(parse_custom_config("unknown_directive foo;").is_err());
    assert!(parse_custom_config("location /a {\nlocation /b {\n}\n}").is_err());
    assert!(parse_custom_config("redirect 301 javascript:alert(1);").is_err());
    assert!(parse_custom_config("rewrite /api /../secret;").is_err());
    assert!(parse_custom_config("client_max_body_size 100m;").is_err());
    assert!(parse_custom_config("add_header Set-Cookie sid=1;").is_err());
    assert!(parse_custom_config("remove_header Set-Cookie;").is_err());
    assert!(parse_custom_config("remove_header Strict-Transport-Security;").is_err());
    assert!(parse_custom_config("remove_header Content-Security-Policy;").is_err());
    assert!(parse_custom_config("remove_header X-Frame-Options;").is_err());
    assert!(parse_custom_config("add_header X-Frame-Options SAMEORIGIN;").is_err());
    assert!(parse_custom_config("redirect 301 //evil.com/phish;").is_err());
    assert!(parse_custom_config("rewrite /api /%2e%2e/secret;").is_err());
    assert!(parse_custom_config("rewrite /api /%00/secret;").is_err());
    assert!(parse_custom_config("rate_limit 0/m;").is_err());
    assert!(parse_custom_config("rate_limit 10/d;").is_err());
}

#[test]
fn parse_should_handle_comments_and_empty_input() {
    let parsed = parse_custom_config("# only comment\n\n").unwrap();
    assert!(parsed.root.request_headers_set.is_empty());
    assert!(parsed.locations.is_empty());
}
