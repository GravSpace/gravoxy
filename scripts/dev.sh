#!/usr/bin/env bash
# Run Gravoxy locally: build the SPA, then start the server.
#
# The admin listener stays on loopback on purpose. A TLS terminator belongs in front
# of it for anything reachable off-host; the binary refuses to bind elsewhere unless
# GRAVOXY_ALLOW_PUBLIC_ADMIN=1 says one is already there.
set -euo pipefail

cd "$(dirname "$0")/.."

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
export GRAVOXY_UPSTREAM_NETWORKS="${GRAVOXY_UPSTREAM_NETWORKS:-10.0.0.0/8,192.168.0.0/16,127.0.0.0/8}"
export GRAVOXY_UPSTREAM_PORTS="${GRAVOXY_UPSTREAM_PORTS:-80,443,3000,8080,8443}"
export GRAVOXY_STATIC_DIR="${GRAVOXY_STATIC_DIR:-web/dist}"
export RUST_LOG="${RUST_LOG:-info}"

echo "admin:  http://${GRAVOXY_ADMIN_ADDR}"
echo "proxy:  http://${GRAVOXY_PROXY_ADDR}"
echo "data:   ${GRAVOXY_DATA_DIR}"
echo "First run: open the admin URL from this machine and create the administrator."
echo

exec cargo run -p gravoxy-server
