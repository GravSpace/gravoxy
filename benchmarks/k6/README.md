# Nginx vs Gravoxy k6 Benchmark

Suite benchmark Docker Compose terisolasi untuk membandingkan **Nginx** dan **Gravoxy** menggunakan **grafana/k6**, tanpa menyentuh port lokal (`80`, `443`, `8787`), `.env`, maupun `data/gravoxy.db`.

## Menjalankan

```bash
# Full benchmark (upstream -> nginx-no-ka -> nginx-ka -> gravoxy)
./benchmarks/k6/scripts/run-bench.sh

# Smoke test cepat
SCENARIOS="baseline headers tls" WARMUP=3s DURATION=10s VUS=10 ./benchmarks/k6/scripts/run-bench.sh

# Bandingkan Nginx dengan access_log off
NGINX_ACCESS_LOG=off ./benchmarks/k6/scripts/run-bench.sh

# Tambah skenario spike
SCENARIOS="baseline payload post headers tls spike" ./benchmarks/k6/scripts/run-bench.sh

# Lewati rebuild image jika gravoxy-bench:local sudah terbaru
BUILD_GRAVOXY=0 ./benchmarks/k6/scripts/run-bench.sh
```

Hasil tersimpan di `benchmarks/k6/results/<timestamp>/` (diabaikan oleh `.gitignore`).

## Metodologi & Batasan Jujur

1. **Resource simetris:** `nginx-no-ka`, `nginx-ka`, dan `gravoxy` sama-sama dibatasi `cpus: 2` dan `memory: 512m` (`worker_processes 2` untuk Nginx), serta dijalankan **sekuensial** agar tidak berebut CPU.
2. **Dua profil Nginx:**
   - `nginx-no-ka`: tanpa `upstream keepalive` — *apples-to-apples* dengan Gravoxy saat ini yang membuka `TcpStream::connect` + `http1::handshake` per request (`crates/gravoxy-server/src/proxy/forward.rs`).
   - `nginx-ka`: dengan `keepalive 64;` & HTTP/1.1 — menunjukkan potensi peningkatan performa jika Gravoxy menambahkan upstream connection pool.
3. **Protokol:** HTTP/1.1 saja (Gravoxy belum mengaktifkan HTTP/2).
4. **Header `Server`:** pada skenario `headers`, Gravoxy menghapus header `Server` via `remove_header Server;`. Nginx standar memakai `server_tokens off;` (tanpa modul `headers-more`, header `Server: nginx` tetap dikirim).
5. **Logging:** default `NGINX_ACCESS_LOG=on` (buffered `64k flush=5s`) karena Gravoxy mencatat telemetry & event ke sink per request.
6. **Environment:** dijalankan di Docker pada macOS (VM overhead berlaku setara untuk semua target); angka absolut di Linux bare-metal akan berbeda.
