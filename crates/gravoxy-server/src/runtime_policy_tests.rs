use super::*;

fn addrs() -> (SocketAddr, SocketAddr, Option<SocketAddr>) {
    (
        "127.0.0.1:8787".parse().expect("admin addr"),
        "0.0.0.0:8088".parse().expect("proxy addr"),
        Some("0.0.0.0:8443".parse().expect("proxy tls addr")),
    )
}

fn base_override() -> PolicyOverride {
    PolicyOverride {
        trusted_proxies: vec!["127.0.0.1/32".into()],
        upstream_networks: vec!["10.0.0.0/8".into(), "127.0.0.0/8".into()],
        upstream_ports: vec![80, 443, 8080],
        stream_ports: vec!["5432".into(), "3000-3005".into()],
        allowed_origins: Vec::new(),
        allow_admin_self_proxy: false,
    }
}

#[test]
fn build_snapshot_should_accept_valid_override_and_deny_own_listeners() {
    let (admin, proxy, proxy_tls) = addrs();
    let env_origins = Arc::new(vec!["http://localhost:8787".into()]);
    let snap = build_snapshot(&base_override(), admin, proxy, proxy_tls, &env_origins, false)
        .expect("valid policy");
    let self_upstream = gravoxy_core::upstream::Upstream::parse("http://127.0.0.1:8787")
        .expect("self upstream");
    let tls_upstream = gravoxy_core::upstream::Upstream::parse("http://127.0.0.1:8443")
        .expect("tls upstream");
    assert!(snap.upstream_policy.check(&self_upstream, &[]).is_err());
    assert!(snap.upstream_policy.check(&tls_upstream, &[]).is_err());
    assert!(snap.stream_ports.check_listen_port(8787).is_err());
    assert!(snap.stream_ports.check_listen_port(8443).is_err());
    assert!(snap.stream_ports.check_listen_port(5432).is_ok());
    assert!(!snap.explicit_allowed_origins);
}

#[test]
fn build_snapshot_should_allow_admin_self_proxy_only_when_enabled_and_keep_proxy_denied() {
    let (admin, proxy, proxy_tls) = addrs();
    let env_origins = Arc::new(vec!["http://localhost:8787".into()]);
    let mut input = base_override();
    input.upstream_ports = vec![80, 443, 8088, 8443, 8787];
    input.allow_admin_self_proxy = true;
    input.allowed_origins = vec!["https://proxy.example.com/".into()];
    let normalized = normalize_override(&input);
    let snap =
        build_snapshot(&normalized, admin, proxy, proxy_tls, &env_origins, false).expect("valid policy");
    let admin_up = gravoxy_core::upstream::Upstream::parse("http://127.0.0.1:8787").unwrap();
    let proxy_up = gravoxy_core::upstream::Upstream::parse("http://127.0.0.1:8088").unwrap();
    let tls_up = gravoxy_core::upstream::Upstream::parse("http://127.0.0.1:8443").unwrap();
    assert!(snap.upstream_policy.check(&admin_up, &[]).is_ok());
    assert!(snap.upstream_policy.check(&proxy_up, &[]).is_err());
    assert!(snap.upstream_policy.check(&tls_up, &[]).is_err());
    assert!(snap.stream_ports.check_listen_port(8787).is_err());
    assert!(snap.stream_ports.check_listen_port(8443).is_err());
    assert!(snap.explicit_allowed_origins);
    assert_eq!(*snap.allowed_origins, vec!["https://proxy.example.com"]);
}

#[test]
fn build_snapshot_should_reject_invalid_origins() {
    let (admin, proxy, proxy_tls) = addrs();
    let env_origins = Arc::new(Vec::new());
    for bad in ["https://*.example.com", "https://a.example/path", "ftp://a.example", "a.example"] {
        let mut input = base_override();
        input.allowed_origins = vec![bad.into()];
        assert!(build_snapshot(&input, admin, proxy, proxy_tls, &env_origins, false).is_err(), "{bad}");
    }
}

#[test]
fn build_snapshot_should_reject_wildcard_cidr_in_trusted_proxies() {
    let (admin, proxy, proxy_tls) = addrs();
    let env_origins = Arc::new(Vec::new());
    let mut input = base_override();
    input.trusted_proxies = vec!["0.0.0.0/0".into()];
    let err = build_snapshot(&input, admin, proxy, proxy_tls, &env_origins, false)
        .err()
        .expect("must reject /0");
    assert!(err.message.contains("wildcard /0"));
}

#[test]
fn build_snapshot_should_reject_wildcard_cidr_in_upstream_networks() {
    let (admin, proxy, proxy_tls) = addrs();
    let env_origins = Arc::new(Vec::new());
    let mut input = base_override();
    input.upstream_networks = vec!["::/0".into()];
    let err = build_snapshot(&input, admin, proxy, proxy_tls, &env_origins, false)
        .err()
        .expect("must reject ::/0");
    assert!(err.message.contains("wildcard /0"));
}

#[test]
fn build_snapshot_should_reject_port_zero_and_empty_lists() {
    let (admin, proxy, proxy_tls) = addrs();
    let env_origins = Arc::new(Vec::new());
    let mut zero_port = base_override();
    zero_port.upstream_ports = vec![0, 80];
    assert!(build_snapshot(&zero_port, admin, proxy, proxy_tls, &env_origins, false).is_err());

    let mut empty_nets = base_override();
    empty_nets.upstream_networks = vec![];
    assert!(build_snapshot(&empty_nets, admin, proxy, proxy_tls, &env_origins, false).is_err());

    let mut empty_ports = base_override();
    empty_ports.upstream_ports = vec![];
    assert!(build_snapshot(&empty_ports, admin, proxy, proxy_tls, &env_origins, false).is_err());
}

#[test]
fn runtime_policy_should_apply_and_reset_to_env_defaults() {
    let (admin, proxy, proxy_tls) = addrs();
    let cfg = Config {
        data_dir: std::path::PathBuf::from("data"),
        admin_addr: admin,
        proxy_addr: proxy,
        proxy_tls_addr: proxy_tls,
        upstream_policy: UpstreamPolicy::new(&["10.0.0.0/8".into()], &[80])
            .expect("policy")
            .deny_listeners(&[admin, proxy]),
        stream_ports: StreamPortPolicy::default().deny_ports(&[admin.port(), proxy.port()]),
        trusted_proxies: Vec::new(),
        geoip_city_path: None,
        geoip_asn_path: None,
        allowed_origins: Vec::new(),
        explicit_allowed_origins: false,
        cookie_secure: crate::config::CookieSecureMode::Auto,
        bootstrap_token: None,
        bootstrap_auto_token: false,
        workers: None,
        dns_cache_ttl_secs: 30,
        upstream_pool_size: 128,
        work_stealing: true,
    };
    let rp = RuntimePolicy::new(&cfg, None);
    assert!(!rp.summary().policy_overridden);

    let updated = rp.apply(&base_override()).expect("apply valid override");
    assert_eq!(updated.upstream_ports, vec![80, 443, 8080]);
    let summary = rp.summary();
    assert!(summary.policy_overridden);
    assert_eq!(summary.trusted_proxies, vec!["127.0.0.1/32"]);

    rp.reset_to_env();
    let reset = rp.summary();
    assert!(!reset.policy_overridden);
    assert!(reset.trusted_proxies.is_empty());
}
