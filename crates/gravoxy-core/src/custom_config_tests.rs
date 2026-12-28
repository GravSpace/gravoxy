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

#[test]
fn parse_should_support_extended_nginx_equivalent_directives() {
    let raw = r#"
proxy_set_header X-Drop "";
proxy_set_header X-Meta "$remote_addr:$remote_port $request_method $uri";
add_header X-Always "yes" always;
add_header X-Normal "yes";
proxy_hide_header X-Powered-By;
server_tokens off;
client_body_timeout 20s;
proxy_pass_request_headers off;
proxy_pass_request_body off;
allow_methods GET HEAD OPTIONS;
proxy_method GET;
try_files $uri $uri/ /index.html;
default_type application/json;
proxy_intercept_errors on;
proxy_next_upstream_tries 2;

location = /health {
    return 200 "ok";
}

location /old {
    rewrite /old /new permanent;
}

location /temp {
    rewrite /temp /v2 redirect;
}
"#;
    let parsed = parse_custom_config(raw).unwrap();
    assert_eq!(parsed.root.request_headers_set[0], ("x-drop".to_string(), String::new()));
    assert_eq!(parsed.root.response_headers_always, vec!["x-always".to_string()]);
    assert_eq!(parsed.root.remove_headers, vec!["x-powered-by".to_string()]);
    assert_eq!(parsed.root.server_tokens, Some(false));
    assert_eq!(parsed.root.client_body_timeout_secs, Some(20));
    assert_eq!(parsed.root.pass_request_headers, Some(false));
    assert_eq!(parsed.root.pass_request_body, Some(false));
    assert_eq!(parsed.root.allow_methods, vec!["GET", "HEAD", "OPTIONS"]);
    assert_eq!(parsed.root.proxy_method.as_deref(), Some("GET"));
    assert_eq!(parsed.root.try_files_fallback.as_deref(), Some("/index.html"));
    assert_eq!(parsed.root.default_type.as_deref(), Some("application/json"));
    assert_eq!(parsed.root.intercept_errors, Some(true));
    assert_eq!(parsed.root.next_upstream_tries, Some(2));

    // Exact match beats prefix match.
    let health = parsed.resolve_for_path("/health");
    assert_eq!(health.return_rule, Some(InlineReturn { status: 200, value: Some("ok".to_string()) }));
    assert!(parsed.resolve_for_path("/health/sub").return_rule.is_none());

    assert_eq!(parsed.resolve_for_path("/old/x").rewrite.unwrap().flag, RewriteFlag::Permanent);
    assert_eq!(parsed.resolve_for_path("/temp/x").rewrite.unwrap().flag, RewriteFlag::Redirect);
}

#[test]
fn parse_should_reject_invalid_extended_directives() {
    assert!(parse_custom_config("add_header X-Empty \"\";").is_err());
    assert!(parse_custom_config("proxy_set_header Host \"\";").is_err());
    assert!(parse_custom_config("return 204 \"body\";").is_err());
    assert!(parse_custom_config("return 301 //evil.com;").is_err());
    assert!(parse_custom_config("return 418 teapot;").is_err());
    assert!(parse_custom_config("allow_methods TRACE;").is_err());
    assert!(parse_custom_config("proxy_method CONNECT;").is_err());
    assert!(parse_custom_config("try_files /etc/passwd /index.html;").is_err());
    assert!(parse_custom_config("try_files $uri /../secret;").is_err());
    assert!(parse_custom_config("rewrite /a /b last;").is_err());
    assert!(parse_custom_config("proxy_next_upstream_tries 9;").is_err());
    assert!(parse_custom_config("server_tokens maybe;").is_err());
    assert!(parse_custom_config("default_type notamime;").is_err());
    assert!(parse_custom_config("client_body_timeout 999s;").is_err());
}

#[test]
fn deserialize_legacy_directive_scope_should_default_new_fields() {
    let legacy = r#"{"root":{"request_headers_set":[],"response_headers_add":[],"remove_headers":[],"max_body_bytes":null,"connect_timeout_secs":null,"read_timeout_secs":null,"send_timeout_secs":null,"ip_rules":[],"rewrite":null,"redirect":null},"locations":[]}"#;
    let parsed: CustomDirectives = serde_json::from_str(legacy).unwrap();
    assert!(parsed.root.response_headers_always.is_empty());
    assert!(parsed.root.allow_methods.is_empty());
    assert_eq!(parsed.root.server_tokens, None);
    assert_eq!(parsed.root.return_rule, None);
}
