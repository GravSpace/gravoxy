#!/usr/bin/env bash
set -euo pipefail

# Configure an ephemeral benchmark Gravoxy instance via its admin API.
# Requires: GRAVOXY_ADMIN_URL, GRAVOXY_BENCH_TOKEN, CERT_DIR.

ADMIN_URL="${GRAVOXY_ADMIN_URL:-http://127.0.0.1:18787}"
TOKEN="${GRAVOXY_BENCH_TOKEN:-bench-ephemeral-token-0123456789abcdef}"
CERT_DIR="${CERT_DIR:-$(cd "$(dirname "$0")/../certs" && pwd)}"
ADMIN_EMAIL="${GRAVOXY_BENCH_EMAIL:-bench@example.com}"
ADMIN_PASS="${GRAVOXY_BENCH_PASS:-BenchPass!2026Gravoxy}"

COOKIE_JAR="$(mktemp)"
trap 'rm -f "$COOKIE_JAR"' EXIT

echo "[setup-gravoxy] Waiting for $ADMIN_URL/api/status ..."
for _ in $(seq 1 40); do
  if curl -fsS "$ADMIN_URL/api/status" >/dev/null 2>&1; then
    break
  fi
  sleep 0.5
done

NEEDS_BOOTSTRAP="$(curl -fsS "$ADMIN_URL/api/bootstrap" | python3 -c 'import sys,json; print("1" if json.load(sys.stdin).get("required") else "0")')"
if [ "$NEEDS_BOOTSTRAP" = "1" ]; then
  echo "[setup-gravoxy] Bootstrapping ephemeral admin account ..."
  curl -fsS -X POST "$ADMIN_URL/api/bootstrap" \
    -H "Content-Type: application/json" \
    -H "X-Bootstrap-Token: $TOKEN" \
    -d "{\"email\":\"$ADMIN_EMAIL\",\"display_name\":\"Bench\",\"password\":\"$ADMIN_PASS\"}" >/dev/null
fi

echo "[setup-gravoxy] Signing in ..."
CSRF_TOKEN="$(curl -fsS -c "$COOKIE_JAR" -X POST "$ADMIN_URL/api/session" \
  -H "Content-Type: application/json" \
  -d "{\"email\":\"$ADMIN_EMAIL\",\"password\":\"$ADMIN_PASS\"}" \
  | python3 -c 'import sys,json; print(json.load(sys.stdin)["csrf_token"])')"

echo "[setup-gravoxy] Importing self-signed TLS certificate ..."
CERT_PAYLOAD="$(CERT_DIR="$CERT_DIR" python3 - <<'PY'
import json, os
cert_dir = os.environ["CERT_DIR"]
with open(os.path.join(cert_dir, "bench.crt")) as f:
    cert = f.read()
with open(os.path.join(cert_dir, "bench.key")) as f:
    key = f.read()
print(json.dumps({
    "label": "bench-tls",
    "certificate_pem": cert,
    "key_pem": key,
    "provider": "manual",
}))
PY
)"

CERT_ID="$(curl -fsS -b "$COOKIE_JAR" -X POST "$ADMIN_URL/api/certificates" \
  -H "Content-Type: application/json" \
  -H "X-CSRF-Token: $CSRF_TOKEN" \
  -d "$CERT_PAYLOAD" \
  | python3 -c 'import sys,json; print(json.load(sys.stdin)["id"])')"

echo "[setup-gravoxy] Creating & activating benchmark revision (cert=$CERT_ID) ..."
REV_PAYLOAD="$(CERT_ID="$CERT_ID" python3 - <<'PY'
import json, os
cert_id = os.environ["CERT_ID"]
custom_cfg = "\n".join([
    "server_tokens off;",
    "proxy_set_header X-Bench-Proxy gravoxy-k6;",
    'add_header X-Bench-Policy "strict" always;',
    'add_header X-Bench-Env "bench" always;',
    "remove_header Server;",
    "location /api {",
    "    proxy_set_header X-Bench-Location api;",
    '    add_header X-Bench-Route api always;',
    "}",
])
print(json.dumps({
    "hosts": [
        {
            "hostname": "bench.local",
            "host_type": "proxy",
            "upstream": "http://upstream:8080",
            "enabled": True,
        },
        {
            "hostname": "bench-headers.local",
            "host_type": "proxy",
            "upstream": "http://upstream:8080",
            "custom_config": custom_cfg,
            "enabled": True,
        },
        {
            "hostname": "bench-tls.local",
            "host_type": "proxy",
            "upstream": "http://upstream:8080",
            "certificate": cert_id,
            "enabled": True,
        },
    ],
    "streams": [],
}))
PY
)"

REV_RESP="$(curl -sS -w '\n%{http_code}' -b "$COOKIE_JAR" -X POST "$ADMIN_URL/api/revisions" \
  -H "Content-Type: application/json" \
  -H "X-CSRF-Token: $CSRF_TOKEN" \
  -d "$REV_PAYLOAD")"
REV_CODE="$(printf '%s\n' "$REV_RESP" | tail -n1)"
REV_BODY="$(printf '%s\n' "$REV_RESP" | sed '$d')"
if [ "$REV_CODE" -ge 400 ]; then
  echo "[setup-gravoxy] ERROR ($REV_CODE) creating revision: $REV_BODY" >&2
  exit 1
fi
REV_ID="$(printf '%s' "$REV_BODY" | python3 -c 'import sys,json; print(json.load(sys.stdin)["id"])')"

curl -fsS -b "$COOKIE_JAR" -X POST "$ADMIN_URL/api/revisions/${REV_ID}/activate" \
  -H "X-CSRF-Token: $CSRF_TOKEN" >/dev/null

echo "[setup-gravoxy] Activated revision $REV_ID."
