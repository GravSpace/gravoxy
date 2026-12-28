//! Deterministic, realistic fixtures for opt-in local demo seeding.

pub(super) const DEMO_ACL_OFFICE: &str = "acl_de0000000001";
pub(super) const DEMO_ACL_STAGING: &str = "acl_de0000000002";

pub(super) const IPS: &[&str] = &[
    "114.124.160.1",
    "180.244.132.1",
    "202.134.1.10",
    "103.28.120.1",
    "175.41.150.1",
    "210.140.10.1",
    "1.1.1.1",
    "8.8.8.8",
    "138.68.100.1",
    "104.244.42.1",
    "91.198.174.192",
    "185.60.216.1",
    "45.90.28.1",
    "10.0.10.24",
    "192.168.1.42",
    "172.16.4.19",
    "127.0.0.1",
];

pub(super) const HOSTS: &[(&str, &str)] = &[
    ("app.example.net", "http://10.0.10.20:3000"),
    ("api.example.net", "http://10.0.10.21:8080"),
    ("docs.example.net", "http://10.0.10.22:4000"),
    ("auth.example.net", "http://10.0.10.23:8443"),
    ("media.example.net", "http://10.0.10.25:9000"),
    ("legacy.example.net", "http://10.0.10.26:8080"),
];

pub(super) const NORMAL_PATHS: &[(&str, &str, Option<&str>)] = &[
    ("GET", "/", None),
    ("GET", "/dashboard", Some("tab=overview")),
    ("GET", "/api/v1/orders", Some("limit=25&page=1")),
    ("POST", "/api/v1/orders", None),
    ("GET", "/api/v1/health", None),
    ("GET", "/api/v1/profile", None),
    ("GET", "/docs/getting-started", None),
    ("GET", "/assets/app.js", Some("v=2.4")),
    ("POST", "/login", None),
];

pub(super) const PROBE_PATHS: &[&str] = &[
    "/.env",
    "/wp-login.php",
    "/../../etc/passwd",
    "/.git/config",
    "/admin.php",
];

pub(super) const USER_AGENTS: &[Option<&str>] = &[
    Some("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_7) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36"),
    Some("Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 Version/18.1 Mobile Safari/604.1"),
    Some("Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0"),
    Some("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Edg/131.0.0.0"),
    Some("Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Chrome/130.0.0.0 Mobile Safari/537.36"),
    Some("Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)"),
    Some("Mozilla/5.0 (compatible; GPTBot/1.2; +https://openai.com/gptbot)"),
    Some("UptimeRobot/2.0 (http://www.uptimerobot.com/)"),
    Some("curl/8.7.1"),
    Some("python-requests/2.32.3"),
    Some("PostmanRuntime/7.42.0"),
    Some("Go-http-client/2.0"),
    None,
];

pub(super) const REFERERS: &[Option<&str>] = &[
    Some("https://google.com/search?q=gravoxy"),
    Some("https://github.com/gravity-space/gravoxy"),
    Some("https://docs.example.net/"),
    Some("https://app.example.net/dashboard"),
    None,
    None,
];

pub(super) const AUDIT_FIXTURES: &[(&str, &str, &str, &str, &str, i64)] = &[
    ("aud_de0000000001", "operator", "settings.update", "ok", "access_log_enabled=true, anonymize_ip=false, retention=14d", 12),
    ("aud_de0000000002", "operator", "revision.activate", "ok", "activated revision rev_demo04 (6 hosts, 1 stream)", 48),
    ("aud_de0000000003", "operator", "access_list.create", "ok", "created access list Office & VPN Allowlist", 140),
    ("aud_de0000000004", "operator", "access_list.create", "ok", "created access list Staging Internal", 220),
    ("aud_de0000000005", "system", "certificate.renew", "ok", "renewed wildcard certificate for *.example.net", 480),
    ("aud_de0000000006", "anonymous", "auth.denied", "denied", "invalid session token on /api/revisions", 620),
    ("aud_de0000000007", "operator", "revision.create", "ok", "saved draft revision for api.example.net rate tuning", 900),
    ("aud_de0000000008", "system", "upstream.health", "error", "upstream 10.0.10.21:8080 timed out after 1000ms", 1_440),
    ("aud_de0000000009", "operator", "certificate.import", "ok", "imported Cloudflare Origin CA for example.net", 2_880),
    ("aud_de000000000a", "operator", "settings.update", "ok", "unknown_host_mode=not_found", 4_320),
    ("aud_de000000000b", "anonymous", "session.login", "denied", "wrong password attempt from 10.0.10.24", 5_760),
    ("aud_de000000000c", "operator", "revision.rollback", "ok", "rolled back to previous stable snapshot", 8_640),
];

pub(super) const RUNTIME_LOG_FIXTURES: &[(&str, &str, &str)] = &[
    ("admin", "info", "demo runtime logs enabled via GRAVOXY_SEED_DEMO=1"),
    ("proxy", "info", "GET app.example.net/dashboard -> 200 (18ms)"),
    ("proxy", "info", "POST api.example.net/api/v1/orders -> 201 (42ms)"),
    ("proxy", "warn", "blocked exploit probe GET app.example.net/.env -> 403"),
    ("proxy", "warn", "access list denied GET auth.example.net/dashboard -> 403"),
    ("proxy", "error", "upstream 10.0.10.21:8080 timeout on GET api.example.net/api/v1/orders -> 504"),
    ("stream", "info", "tcp stream 0.0.0.0:5432 forwarding healthy (2 active)"),
    ("acme", "info", "next certificate renewal check scheduled in 12h"),
];
