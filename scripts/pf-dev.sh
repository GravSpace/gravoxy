#!/usr/bin/env bash
# Helper pf (macOS) untuk meneruskan 127.0.0.1:80 -> 8088 dan 127.0.0.1:443 -> 8443
# di interface loopback (lo0) tanpa menjalankan gravoxy-server sebagai root.
# Menggunakan anchor khusus `com.gravoxy.dev` agar /etc/pf.conf tidak diubah permanen.
set -euo pipefail

ANCHOR="com.gravoxy.dev"
HTTP_DST="${GRAVOXY_PF_HTTP_PORT:-8088}"
HTTPS_DST="${GRAVOXY_PF_HTTPS_PORT:-8443}"

usage() {
  cat <<EOF
Usage: sudo $0 <enable|disable|status>

Env opsional:
  GRAVOXY_PF_HTTP_PORT   Port tujuan HTTP lokal  (default: 8088)
  GRAVOXY_PF_HTTPS_PORT  Port tujuan HTTPS lokal (default: 8443)
EOF
}

if [ "$(uname -s)" != "Darwin" ]; then
  echo "Skrip ini hanya untuk macOS (pf)." >&2
  exit 1
fi

cmd="${1:-}"
case "$cmd" in
  enable)
    rules="$(cat <<EOF
rdr pass on lo0 inet proto tcp from any to 127.0.0.1 port 80 -> 127.0.0.1 port ${HTTP_DST}
rdr pass on lo0 inet proto tcp from any to 127.0.0.1 port 443 -> 127.0.0.1 port ${HTTPS_DST}
EOF
)"
    printf '%s\n' "$rules" | pfctl -a "$ANCHOR" -f -
    pfctl -E >/dev/null 2>&1 || true
    echo "pf anchor '${ANCHOR}' aktif: 127.0.0.1:80 -> ${HTTP_DST}, 127.0.0.1:443 -> ${HTTPS_DST}"
    ;;
  disable)
    pfctl -a "$ANCHOR" -F all >/dev/null 2>&1 || true
    echo "pf anchor '${ANCHOR}' dibersihkan."
    ;;
  status)
    echo "=== anchor ${ANCHOR} (nat/rdr) ==="
    pfctl -a "$ANCHOR" -s nat 2>/dev/null || echo "(kosong / butuh sudo)"
    ;;
  *)
    usage
    exit 1
    ;;
esac
