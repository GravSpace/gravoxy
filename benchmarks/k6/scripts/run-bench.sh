#!/usr/bin/env bash
set -euo pipefail

# Sequential Nginx vs Gravoxy benchmark runner powered by grafana/k6.
# Usage:
#   ./benchmarks/k6/scripts/run-bench.sh
#   SCENARIOS="baseline payload" DURATION=15s VUS=20 ./benchmarks/k6/scripts/run-bench.sh
#   NGINX_ACCESS_LOG=off ./benchmarks/k6/scripts/run-bench.sh

BENCH_DIR="$(cd "$(dirname "$0")/.." && pwd)"
COMPOSE_FILE="$BENCH_DIR/docker-compose.bench.yml"
CERT_DIR="$BENCH_DIR/certs"
TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="$BENCH_DIR/results/$TIMESTAMP"
STATS_FILE="$OUT_DIR/stats.csv"

TARGETS="${TARGETS:-upstream nginx-no-ka nginx-ka gravoxy}"
SCENARIOS="${SCENARIOS:-baseline payload post headers tls}"
DURATION="${DURATION:-30s}"
WARMUP="${WARMUP:-10s}"
VUS="${VUS:-}"
NGINX_ACCESS_LOG="${NGINX_ACCESS_LOG:-on}"
KEEP_UP="${KEEP_UP:-0}"
BUILD_GRAVOXY="${BUILD_GRAVOXY:-1}"
PROJECT_NAME="${COMPOSE_PROJECT_NAME:-gravoxy-bench}"

# Random ephemeral token for isolated benchmark Gravoxy bootstrap (never touches .env).
export GRAVOXY_BENCH_TOKEN="${GRAVOXY_BENCH_TOKEN:-$(openssl rand -hex 24)}"
export NGINX_ACCESS_LOG

dc() {
  docker compose -p "$PROJECT_NAME" -f "$COMPOSE_FILE" "$@"
}

cleanup() {
  if [ "$KEEP_UP" != "1" ]; then
    echo "[bench] Cleaning up containers and temporary volumes ..."
    dc --profile nginx-no-ka --profile nginx-ka --profile gravoxy --profile k6 down -v --remove-orphans >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

ensure_certs() {
  if [ -f "$CERT_DIR/bench.crt" ] && [ -f "$CERT_DIR/bench.key" ]; then
    return
  fi
  mkdir -p "$CERT_DIR"
  echo "[bench] Generating self-signed SAN certificate ..."
  openssl req -x509 -nodes -newkey rsa:2048 -days 7 \
    -keyout "$CERT_DIR/bench.key" \
    -out "$CERT_DIR/bench.crt" \
    -subj "/CN=bench-tls.local" \
    -addext "subjectAltName=DNS:bench-tls.local,DNS:nginx-noka-tls.local,DNS:nginx-ka-tls.local" \
    >/dev/null 2>&1
  chmod 644 "$CERT_DIR/bench.crt" "$CERT_DIR/bench.key"
}

target_url() {
  local target="$1" scenario="$2"
  if [ "$target" = "upstream" ] && { [ "$scenario" = "tls" ] || [ "$scenario" = "headers" ]; }; then
    echo ""
    return
  fi
  if [ "$scenario" = "tls" ]; then
    case "$target" in
      nginx-no-ka) echo "https://nginx-noka-tls.local:443" ;;
      nginx-ka)    echo "https://nginx-ka-tls.local:443" ;;
      gravoxy)     echo "https://bench-tls.local:443" ;;
      *)           echo "" ;;
    esac
  else
    case "$target" in
      upstream)    echo "http://upstream:8080" ;;
      nginx-no-ka) echo "http://nginx-no-ka:80" ;;
      nginx-ka)    echo "http://nginx-ka:80" ;;
      gravoxy)     echo "http://gravoxy:80" ;;
    esac
  fi
}

host_header() {
  local target="$1" scenario="$2"
  if [ "$target" = "upstream" ]; then
    echo ""
  elif [ "$scenario" = "headers" ]; then
    echo "bench-headers.local"
  elif [ "$scenario" = "tls" ]; then
    case "$target" in
      nginx-no-ka) echo "nginx-noka-tls.local" ;;
      nginx-ka)    echo "nginx-ka-tls.local" ;;
      gravoxy)     echo "bench-tls.local" ;;
    esac
  else
    echo "bench.local"
  fi
}

wait_healthy() {
  local svc="$1"
  for _ in $(seq 1 40); do
    local cid status
    cid="$(dc --profile "$svc" ps -q "$svc" 2>/dev/null || true)"
    if [ -n "$cid" ]; then
      status="$(docker inspect -f '{{.State.Health.Status}}' "$cid" 2>/dev/null || echo "starting")"
      if [ "$status" = "healthy" ]; then
        return 0
      fi
    fi
    sleep 1
  done
  echo "[bench] ERROR: service $svc did not become healthy" >&2
  dc --profile "$svc" logs --tail 40 "$svc" >&2 || true
  return 1
}

sample_stats_loop() {
  local target="$1" scenario="$2" stop_file="$3"
  local cid max_cpu="0" last_mem="-"
  cid="$(dc --profile "$target" ps -q "$target" 2>/dev/null || true)"
  if [ -z "$cid" ]; then
    return
  fi
  sleep 1
  while [ ! -f "$stop_file" ]; do
    local line cpu mem
    line="$(docker stats --no-stream --format "{{.CPUPerc}},{{.MemUsage}}" "$cid" 2>/dev/null || true)"
    if [ -n "$line" ]; then
      cpu="${line%%,*}"
      mem="${line#*,}"
      max_cpu="$(python3 -c "a=float('${max_cpu}'.rstrip('%') or 0); b=float('${cpu}'.rstrip('%') or 0); print(f'{max(a,b):.2f}%')" 2>/dev/null || echo "$cpu")"
      last_mem="$mem"
    fi
    sleep 1
  done
  echo "${target},${scenario},${max_cpu},${last_mem}" >> "$STATS_FILE"
}

run_k6() {
  local target="$1" scenario="$2" phase="$3" dur="$4" summary="$5"
  local url host_hdr
  url="$(target_url "$target" "$scenario")"
  host_hdr="$(host_header "$target" "$scenario")"
  local -a env_args=(
    -e "TARGET_URL=$url"
    -e "HOST_HEADER=$host_hdr"
    -e "SCENARIO=$scenario"
    -e "TARGET_NAME=$target"
    -e "PHASE=$phase"
    -e "DURATION=$dur"
  )
  if [ -n "$VUS" ]; then
    env_args+=(-e "VUS=$VUS")
  fi
  if [ -n "$summary" ]; then
    env_args+=(-e "SUMMARY_PATH=$summary")
  fi
  dc --profile k6 run --rm "${env_args[@]}" k6 run --quiet /scripts/proxy-bench.js
}

mkdir -p "$OUT_DIR"
echo "target,scenario,cpu_perc,mem_usage" > "$STATS_FILE"
ensure_certs

echo "[bench] Output: $OUT_DIR"
echo "[bench] Targets: $TARGETS | Scenarios: $SCENARIOS | Duration: $DURATION | Warmup: $WARMUP | nginx access_log: $NGINX_ACCESS_LOG"

if [[ " $TARGETS " == *" gravoxy "* ]] && [ "$BUILD_GRAVOXY" = "1" ]; then
  echo "[bench] Building gravoxy-bench:local image ..."
  dc --profile gravoxy build gravoxy
fi

echo "[bench] Starting upstream origin ..."
dc up -d upstream
wait_healthy upstream

for target in $TARGETS; do
  if [ "$target" != "upstream" ]; then
    echo "[bench] Starting $target ..."
    dc --profile "$target" up -d "$target"
    wait_healthy "$target"
    if [ "$target" = "gravoxy" ]; then
      CERT_DIR="$CERT_DIR" GRAVOXY_BENCH_TOKEN="$GRAVOXY_BENCH_TOKEN" \
        "$BENCH_DIR/scripts/setup-gravoxy.sh"
    fi
  fi

  for scenario in $SCENARIOS; do
    url="$(target_url "$target" "$scenario")"
    if [ -z "$url" ]; then
      echo "[bench] Skipping $target / $scenario (not applicable)"
      continue
    fi
    if [ "$WARMUP" != "0s" ] && [ "$WARMUP" != "0" ]; then
      echo "[bench] Warmup $target / $scenario ($WARMUP) ..."
      run_k6 "$target" "$scenario" "warmup" "$WARMUP" "" >/dev/null || true
    fi
    echo "[bench] Measuring $target / $scenario ($DURATION) ..."
    summary_in_container="/results/$TIMESTAMP/${target}-${scenario}.json"
    stop_flag="$OUT_DIR/.stop-stats"
    rm -f "$stop_flag"
    sample_stats_loop "$target" "$scenario" "$stop_flag" &
    stats_pid=$!
    run_k6 "$target" "$scenario" "measure" "$DURATION" "$summary_in_container" || echo "[bench] WARN: threshold check failed for $target/$scenario"
    touch "$stop_flag"
    wait "$stats_pid" 2>/dev/null || true
    rm -f "$stop_flag"
  done

  if [ "$target" != "upstream" ]; then
    echo "[bench] Stopping $target so next target gets dedicated CPU ..."
    dc --profile "$target" stop "$target" >/dev/null
  fi
done

echo "[bench] Generating report ..."
python3 "$BENCH_DIR/scripts/compare.py" "$OUT_DIR" | tee "$OUT_DIR/report.md"
echo "[bench] Done. Report saved to $OUT_DIR/report.md"
