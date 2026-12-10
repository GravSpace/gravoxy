# Gravoxy

Panel privat untuk mengelola proxy host: hostname eksak ke satu upstream, revisi
imutabel, penerapan atomik, dan audit teredaksi. Trafik publik tetap dilayani dari
snapshot valid terakhir walau database putus.

Implementasi dari [PRD](docs/PRD.md), [Arsitektur](docs/SYSTEM_ARCHITECTURE.md),
[Keamanan](docs/SECURITY.md), dan [Design System](docs/DESIGN_SYSTEM.md).

```
crates/gravoxy-core     domain murni: hostname, kebijakan upstream, revisi, snapshot
crates/gravoxy-server   API admin, data plane proxy, TLS/SNI, sesi
web/                    Svelte 5 + Tailwind v4, disajikan oleh server Rust
scripts/                dev runner dan pemeriksaan UI di browser
```

## Menjalankan

```bash
npm --prefix web install
./scripts/dev.sh
```

Lalu buka <http://127.0.0.1:8787> **dari mesin yang menjalankan Gravoxy**: bootstrap
administrator hanya diterima dari loopback, dan hanya sekali.

Data (database, snapshot, kunci TLS) berada di `./data` secara bawaan.

## Konfigurasi

| Variabel | Bawaan | Arti |
|---|---|---|
| `GRAVOXY_DATA_DIR` | `./data` | Database, snapshot, dan material TLS |
| `GRAVOXY_ADMIN_ADDR` | `127.0.0.1:8787` | Listener admin; menolak non-loopback tanpa `GRAVOXY_ALLOW_PUBLIC_ADMIN=1` |
| `GRAVOXY_PROXY_ADDR` | `0.0.0.0:8088` | Listener publik |
| `GRAVOXY_UPSTREAM_NETWORKS` | `10.0.0.0/8,192.168.0.0/16` | Allowlist tujuan |
| `GRAVOXY_UPSTREAM_PORTS` | `80,443,8080,8443` | Port tujuan yang diizinkan |
| `GRAVOXY_ALLOWED_ORIGINS` | turunan dari `ADMIN_ADDR` | Origin yang boleh melakukan mutasi |
| `GRAVOXY_STATIC_DIR` | `web/dist` | Hasil build SPA |
| `GRAVOXY_ALLOW_PUBLIC_ADMIN` | — | Set `1` hanya bila TLS terminator sudah di depan listener admin |

Kebijakan upstream berasal dari konfigurasi operator, bukan dari database: sesi admin
yang disusupi tidak dapat memperluas jangkauan jaringannya sendiri (SEC-03).

## Model keamanan, ringkas

- **Bootstrap** hanya dari loopback, sekali. Tidak ada kredensial bawaan.
- **Password** Argon2id dengan salt acak. **Sesi** token opaque; database hanya
  menyimpan hash-nya. Cookie `HttpOnly`, `SameSite=Strict`, `Secure` bila tidak di
  loopback.
- **Mutasi** memerlukan `Origin` yang cocok dan token CSRF yang terikat sesi. Bila
  database tidak terjangkau, validasi sesi gagal tertutup: sesi tidak dipercaya dari
  cache.
- **Tujuan upstream** diperiksa dua kali: saat revisi divalidasi, dan terhadap alamat
  yang benar-benar dihubungi. Metadata cloud, link-local, dan listener Gravoxy sendiri
  selalu ditolak. Loopback tetap boleh, karena homelab biasanya mem-proxy layanan di
  `127.0.0.1`; yang dilarang adalah listener Gravoxy sendiri.
- **Header forwarding** dari klien publik dibuang dan dibentuk ulang dari koneksi.
  Redirect upstream tidak diikuti.
- **TLS** memilih sertifikat lewat SNI. Nama yang tidak dikenal menggagalkan handshake;
  tidak ada sertifikat bawaan. SNI dan `Host` yang tidak cocok ditolak.
- **Tanpa rahasia di log, audit, atau respons**: impor sertifikat mengembalikan
  metadata saja, dan detail audit hanya memuat id dan jumlah.

## Revisi, penerapan, dan pemulihan

1. Draf disimpan sebagai revisi **imutabel**. Tersimpan ≠ aktif: tidak ada trafik yang
   berubah.
2. Selisih ditampilkan sebelum diterapkan.
3. Penerapan menulis snapshot ke file sementara, `fsync`, lalu `rename` atomik,
   kemudian menukar pointer di memori. Rename adalah titik commit; penukaran pointer
   tidak melakukan I/O sehingga tidak dapat gagal secara normal.
4. Rollback membuat **revisi baru** dari versi lama lalu menerapkannya, sehingga
   riwayat tetap append-only dan validasi berjalan ulang. Sertifikat yang sudah
   dicabut tetap ditolak.
5. Saat database putus, mutasi ditolak dan trafik tetap memakai snapshot valid
   terakhir. Tanpa snapshot valid, listener publik menjawab `503` untuk semua
   permintaan.

## Pengujian

```bash
cargo test --workspace          # 187 test
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix web run check       # svelte-check, strict
npm --prefix web run build       # build SPA
```

Pemeriksaan UI berjalan di Chrome sungguhan terhadap build dan server sungguhan:

```bash
# server harus sudah berjalan; butuh Google Chrome
node scripts/flow.mjs    # alur: draf -> simpan -> tinjau -> terapkan -> trafik
node scripts/audit.mjs   # kontras, ukuran target sentuh, urutan heading, fokus, 320px
```

`flow.mjs` membuktikan dua hal yang mudah diklaim tanpa bukti: revisi tersimpan
**tidak** mengubah trafik, dan trafik benar-benar dilayani setelah diterapkan.

## Batas yang diketahui

Ini MVP yang jujur tentang apa yang belum ada:

- **Satu administrator, satu node.** Multi-user, multi-tenant, dan HA di luar cakupan
  PRD.
- **ACME terbatas pada Let's Encrypt.** HTTP-01 (in-memory challenge) dan DNS-01
  Cloudflare didukung bersama Cloudflare Origin CA; DNS-01 untuk provider lain belum.
  Revoke menandai metadata, menghapus material, dan memanggil `revokeCert` ke CA.
- **Tanpa wildcard routing.** Cakupan wildcard pada sertifikat didukung (RFC 6125,
  satu label); routing wildcard tidak.
- **Body upstream dibuffer** hingga 16 MB, bukan di-stream. Cukup untuk MVP; relay
  streaming adalah langkah berikutnya.
- **TLS masuk hanya HTTP/1.1** di atas listener publik; h2 belum dinegosiasikan.
- **Rekonsiliasi startup** memuat snapshot dari disk sebagai sumber kebenaran. Bila
  proses mati setelah rename tetapi sebelum commit database, snapshot menang dan status
  ditandai tidak konsisten di `/api/status` untuk ditinjau operator.
- **TLS listener admin** tidak diterminasi oleh proses ini. Binary menolak bind
  non-loopback kecuali operator menyatakan terminator sudah ada.

## Verifikasi yang sudah dijalankan

- 187 test Rust, `clippy -D warnings` bersih, `svelte-check` 0 error.
- End-to-end lewat curl: bootstrap, login, CSRF, duplikat hostname, allowlist port dan
  jaringan, revisi tersimpan tidak merutekan, aktivasi, host tak dikenal 404, mati
  tanpa snapshot 503.
- End-to-end lewat browser: 12 langkah alur UI lulus; audit aksesibilitas tanpa temuan
  di 4 layar × 4 lebar, terang dan gelap.
- TLS: sertifikat dipilih lewat SNI, SNI tak dikenal ditolak, SNI/Host tak cocok
  ditolak, redirect ke HTTPS 308.
- Bug yang ditemukan dan diperbaiki selama verifikasi ini: absolute-form dikirim ke
  upstream (menyebabkan 404 pada origin normal), `diff` melaporkan host tak berubah
  sebagai berubah, sertifikat tercabut tetap tersaji dari cache, dan SNI tidak
  dibandingkan dengan `Host`.
