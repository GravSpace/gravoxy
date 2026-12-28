# Gravoxy

A private reverse proxy control plane with immutable revisions, atomic snapshots, and redacted audit trails. Public traffic keeps being served from the last valid on-disk snapshot even if the database becomes unreachable.

Design docs: [PRD](docs/PRD.md) · [Architecture](docs/SYSTEM_ARCHITECTURE.md) · [Security](docs/SECURITY.md) · [Design System](docs/DESIGN_SYSTEM.md) · [Brand Guidelines](docs/BRAND_GUIDELINES.md)

## Features

- **Routing & L4 Streams:** Exact-host Proxy, Load Balance (`round_robin`, `ip_hash`, `least_conn` with passive failover), Redirect, 404 Not Found, and TCP (Pingora `TransportConnector`) / UDP Stream forwarding.
- **Declarative Custom Config DSL:** Safe per-host directives (`proxy_set_header`, `add_header`, `remove_header`, `client_max_body_size`, proxy timeouts, `allow`/`deny`, `rewrite`, `redirect`, and single-level `location /prefix { ... }`) validated strictly before saving.
- **TLS & Certificates:** SNI-based certificate selection, ACME Let's Encrypt (HTTP-01 & DNS-01 Cloudflare), Cloudflare Origin CA, manual import, auto-renewal scheduler, and optional SSRF-safe expiry/failure webhook.
- **Security & RBAC:** Multi-user accounts (`admin`, `operator`, `viewer`), Access Lists (Basic Auth & IP/CIDR), self-service password change & session revocation, per-host rate limiting, and hot-reloadable network policy with immutable SSRF guardrails.
- **Observability & Portability:** Non-blocking access analytics with optional offline GeoLite2 City/ASN MMDB lookup, IP anonymization, audit logs with revision diffs, redacted runtime logs, JSON backup/restore (draft import), dark/light themes, and English/Indonesian UI.

## Repository Layout

```text
crates/gravoxy-core     Pure domain logic: hostnames, policy, DSL parser, revisions, snapshots
crates/gravoxy-server   Admin API, HTTP/TLS/L4 proxy data plane, ACME, analytics, libSQL store
web/                    Svelte 5 + Tailwind v4 + ui-sdk SPA, served by the Rust binary
scripts/                Local dev runner, macOS pf helper, and real-browser QA checks
```

## Quick Start

### Option 1: Docker Compose (Recommended)

```bash
cp .env.example .env          # optional: customize ports, networks, or origins
docker compose up -d          # pulls ghcr.io/gravspace/gravoxy:latest
# or build from source:
docker compose up -d --build
```

- Admin panel: `http://127.0.0.1:8787` (bound to host loopback by default via `GRAVOXY_ADMIN_BIND`).
- Public proxy: host ports `80` (HTTP) and `443` (TLS) mapped to container ports `80` and `443`. Docker Engine 20.10+ enables unprivileged port binding per container namespace, allowing `USER 10001:10001` with `cap_drop: [ALL]`. On older kernels, switch container ports to `8088`/`8443` in `docker-compose.yml`.
- First-run setup token: `docker compose logs gravoxy` shows the one-time token generated when `GRAVOXY_BOOTSTRAP_AUTO_TOKEN=1` and no admin exists yet. To generate a manual token for `GRAVOXY_BOOTSTRAP_TOKEN`:

  ```bash
  docker compose run --rm gravoxy --generate-bootstrap-token
  ```

- Offline GeoIP (optional): place `GeoLite2-City.mmdb` and/or `GeoLite2-ASN.mmdb` under `./geoip/` and uncomment the read-only mounts in `docker-compose.yml` (targeting `/data/geoip/`).
- Data persistence: stored in the named volume `gravoxy-data` mounted at `/data`. Log rotation defaults to `json-file` (`10m` × 3).

### Option 2: Native Local Development

```bash
npm --prefix web install
cp .env.example .env          # optional local overrides
./scripts/dev.sh
```

Then open `http://127.0.0.1:8787` from the same machine. On macOS, bind non-root to `127.0.0.1:8088` and `127.0.0.1:8443` in `.env` and forward ports 80/443 on loopback using the dedicated `pf` anchor helper:

```bash
sudo ./scripts/pf-dev.sh enable
sudo ./scripts/pf-dev.sh status
sudo ./scripts/pf-dev.sh disable
```

All runtime data (database, snapshots, TLS material, secrets, logs) is stored under `./data` by default.

## Configuration

### Environment Variables

| Variable | Default | Purpose |
| --- | --- | --- |
| `GRAVOXY_DATA_DIR` | `./data` (`/data` in Docker) | Directory for DB, snapshots, TLS keys, secrets, logs, and `geoip/` |
| `GRAVOXY_ADMIN_ADDR` | `127.0.0.1:8787` | Admin listener; refuses non-loopback without `GRAVOXY_ALLOW_PUBLIC_ADMIN=1` |
| `GRAVOXY_PROXY_ADDR` | `0.0.0.0:8088` (`:80` in Docker) | Public HTTP listener (Pingora HTTP-only) |
| `GRAVOXY_PROXY_TLS_ADDR` | empty (`0.0.0.0:443` in Docker) | Optional dedicated TLS listener (Pingora OpenSSL dynamic SNI + HTTP/2) |
| `GRAVOXY_WORKERS` | auto (cgroup v2 / host CPUs) | Pingora data-plane worker thread count |
| `GRAVOXY_DNS_CACHE_TTL_SECS` | `30` | Bounded TTL (seconds) for SSRF-pinned upstream DNS cache |
| `GRAVOXY_UPSTREAM_POOL_SIZE` | `128` | Pingora upstream keep-alive connection pool size |
| `GRAVOXY_ALLOW_PUBLIC_ADMIN` | — | Set `1` only when TLS terminates in front of the admin listener |
| `GRAVOXY_UPSTREAM_NETWORKS` | `10.0.0.0/8,172.16.0.0/12,192.168.0.0/16` | Allowed upstream CIDRs (ENV default; overridable live in Settings) |
| `GRAVOXY_UPSTREAM_PORTS` | `80,443,8080,8443` | Allowed upstream ports (ENV default; overridable live in Settings) |
| `GRAVOXY_STREAM_PORTS` | empty (disabled) | Allowed L4 stream ports, supports `start-end` ranges |
| `GRAVOXY_TRUSTED_PROXIES` | empty (`peer.ip()` only) | Reverse-proxy CIDRs allowed to supply `X-Forwarded-*` headers |
| `GRAVOXY_ALLOWED_ORIGINS` | derived from `ADMIN_ADDR` | Exact browser origins allowed for state-changing admin requests |
| `GRAVOXY_STATIC_DIR` | `web/dist` (`/app/web/dist` in Docker) | Built SPA directory (falls back to `<data_dir>/public`) |
| `GRAVOXY_GEOIP_CITY_DB` | `<data_dir>/geoip/GeoLite2-City.mmdb` | Optional MaxMind City MMDB path (`GRAVOXY_GEOIP_DB` alias supported) |
| `GRAVOXY_GEOIP_ASN_DB` | `<data_dir>/geoip/GeoLite2-ASN.mmdb` | Optional MaxMind ASN MMDB path |
| `GRAVOXY_COOKIE_SECURE` | `auto` | Session cookie `Secure` flag: `auto`, `true`, or `false` |
| `GRAVOXY_BOOTSTRAP_TOKEN` | empty | Optional one-time token required via `X-Bootstrap-Token` on `POST /api/bootstrap` |
| `GRAVOXY_BOOTSTRAP_AUTO_TOKEN` | — (`1` in Docker Compose) | Set `1` to generate and log a one-time bootstrap token when no admin exists |
| `GRAVOXY_SEED_DEMO` | — | Set `1` to seed demo analytics/audit/ACL data on startup (non-production) |
| `RUST_LOG` | `info` | `tracing_subscriber` `EnvFilter` expression |

### CLI Flags

- `gravoxy-server --generate-bootstrap-token` — prints a fresh 256-bit hex token and exits.
- `gravoxy-server --seed-demo` — seeds demo analytics, audit events, and access lists, then exits.

## Security Model

- **First-run bootstrap:** Loopback-only once when no bootstrap token is configured (and rejects forwarded requests). When `GRAVOXY_BOOTSTRAP_TOKEN` or `GRAVOXY_BOOTSTRAP_AUTO_TOKEN=1` is active, `POST /api/bootstrap` requires a constant-time match on `X-Bootstrap-Token`. No default credentials exist.
- **Passwords & sessions:** Argon2id password hashing with random salts; opaque session tokens stored hashed in libSQL. Cookies are `HttpOnly`, `SameSite=Strict`, and `Secure` per `GRAVOXY_COOKIE_SECURE` (`auto` enables `Secure` when `admin_addr` is non-loopback or behind a trusted proxy sending `X-Forwarded-Proto: https`).
- **CSRF & fail-closed auth:** Mutating requests require a matching `Origin` and session-bound CSRF token. If the database is unreachable, session checks fail closed. Admin HTML responses include strict `security_headers`.
- **Upstream policy & guardrails:** Network/port/stream/origin policy defaults come from ENV and may be hot-reloaded via an audited DB override in **Settings → Network & Domain**. Immutable guardrails always block metadata/reserved IPs, `/0` CIDRs, port `0`, and Gravoxy's own proxy/TLS listeners. Proxying the admin listener requires explicit `allow_admin_self_proxy` opt-in.
- **Forwarding & TLS:** Client-supplied forwarding headers are stripped and rebuilt from the connection (`X-Forwarded-Host` is validated against CRLF; `X-Forwarded-For` is only trusted from `GRAVOXY_TRUSTED_PROXIES`). Upstream redirects are not followed. TLS selects certificates strictly by SNI with no fallback certificate and rejects mismatched SNI/`Host`.
- **Redacted outputs:** Certificates, private keys, API tokens, and password hashes are never returned in API listings, audit details, runtime logs, or JSON backups.

## Revisions & Atomic Apply

1. Draft changes are saved as **immutable** revisions — saving does not alter live traffic.
2. Diff review compares the candidate revision against the currently serving snapshot.
3. Applying writes a snapshot to a temporary file, calls `fsync`, performs an atomic `rename`, and swaps the in-memory pointer.
4. Rollbacks create a **new revision** from an older snapshot and re-run full validation (revoked certificates remain rejected).
5. If the database drops, mutations fail closed while the proxy keeps serving the last valid snapshot (or returns `503` if none exists).

## Verification & Testing

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix web run check
npm --prefix web run build
```

Real-browser end-to-end checks (against a running server with Google Chrome installed):

```bash
node scripts/flow.mjs    # draft -> save -> review -> apply -> live traffic
node scripts/audit.mjs   # contrast, touch targets, heading order, focus, 320px layout
```

## Known Limits

- Single-node architecture (no multi-node clustering or HA sync yet).
- ACME automation currently supports Let's Encrypt (HTTP-01 and Cloudflare DNS-01) plus Cloudflare Origin CA; other DNS providers are not implemented yet.
- Wildcard certificates are supported (single-label RFC 6125), but wildcard host routing is not.
- Request/response bodies are buffered within configured limits rather than streamed end-to-end.
- Public TLS ingress negotiates HTTP/1.1 only (HTTP/2 is not yet enabled).
- The admin listener does not terminate TLS directly; place a TLS terminator or Gravoxy self-proxy with HTTPS in front of non-loopback admin access.
