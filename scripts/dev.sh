#!/usr/bin/env bash
# Run Gravoxy locally: build the SPA, then start the server.
#
# The admin listener stays on loopback on purpose. A TLS terminator belongs in front
# of it for anything reachable off-host; the binary refuses to bind elsewhere unless
# GRAVOXY_ALLOW_PUBLIC_ADMIN=1 says one is already there.
set -euo pipefail

cd "$(dirname "$0")/.."

# Muat override lokal dari .env (tanpa menimpa variabel yang sudah diset di shell).
if [ -f .env ]; then
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    case "$line" in
      ''|'#'*) continue ;;
    esac
    key="${line%%=*}"
    val="${line#*=}"
    if [[ "$key" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] && [ -z "${!key+x}" ]; then
      val="${val#\"}"
      val="${val%\"}"
      val="${val#\'}"
      val="${val%\'}"
      export "$key=$val"
    fi
  done < .env
fi

if [ ! -d web/node_modules ]; then
  echo "installing web dependencies..."
  (cd web && npm install)
fi

if [ "${GRAVOXY_SKIP_WEB:-0}" != "1" ]; then
  echo "building the SPA..."
  (cd web && npm run build:fast)
fi

export GRAVOXY_DATA_DIR="${GRAVOXY_DATA_DIR:-./data}"
export GRAVOXY_ADMIN_ADDR="${GRAVOXY_ADMIN_ADDR:-127.0.0.1:8787}"
export GRAVOXY_PROXY_ADDR="${GRAVOXY_PROXY_ADDR:-0.0.0.0:8088}"
export GRAVOXY_PROXY_TLS_ADDR="${GRAVOXY_PROXY_TLS_ADDR:-}"
export GRAVOXY_UPSTREAM_NETWORKS="${GRAVOXY_UPSTREAM_NETWORKS:-10.0.0.0/8,172.16.0.0/12,192.168.0.0/16}"
export GRAVOXY_UPSTREAM_PORTS="${GRAVOXY_UPSTREAM_PORTS:-80,443,3000,8080,8443}"
export GRAVOXY_STATIC_DIR="${GRAVOXY_STATIC_DIR:-web/dist}"
export RUST_LOG="${RUST_LOG:-info}"

proxy_http_port="${GRAVOXY_PROXY_ADDR##*:}"
proxy_tls_port="${GRAVOXY_PROXY_TLS_ADDR##*:}"
if [ "$(uname -s)" = "Darwin" ] && [ "$(id -u)" != "0" ]; then
  if { [ -n "$proxy_http_port" ] && [ "$proxy_http_port" -lt 1024 ] 2>/dev/null; } || \
     { [ -n "$GRAVOXY_PROXY_TLS_ADDR" ] && [ -n "$proxy_tls_port" ] && [ "$proxy_tls_port" -lt 1024 ] 2>/dev/null; }; then
    echo "Catatan macOS: bind langsung ke port < 1024 membutuhkan hak root." >&2
    echo "Rekomendasi non-root: pakai 127.0.0.1:8088 & 127.0.0.1:8443 di .env, lalu jalankan:" >&2
    echo "  sudo ./scripts/pf-dev.sh enable" >&2
    echo "Atau gunakan Docker Compose: docker compose up -d --build" >&2
  fi
fi

echo "admin:     http://${GRAVOXY_ADMIN_ADDR}"
if [ -n "${GRAVOXY_PROXY_TLS_ADDR}" ]; then
  echo "proxy http: http://${GRAVOXY_PROXY_ADDR} (HttpOnly)"
  echo "proxy tls:  https://${GRAVOXY_PROXY_TLS_ADDR} (TlsOnly)"
else
  echo "proxy:     http/https://${GRAVOXY_PROXY_ADDR} (Auto multiplex)"
fi
echo "data:      ${GRAVOXY_DATA_DIR}"
echo "First run: open the admin URL from this machine and create the administrator."
echo

exec cargo run -p gravoxy-server
