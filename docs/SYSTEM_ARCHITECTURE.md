# System Architecture — Gravoxy

Status: terimplementasi (Pingora `0.9.1` + OpenSSL dynamic SNI + Axum + Svelte 5 + libSQL). Lihat [PRD](PRD.md), [Keamanan](SECURITY.md), dan [Design System](DESIGN_SYSTEM.md).

## Topologi dan tanggung jawab

- **Data plane:** klien → listener publik Pingora → upstream yang diizinkan. Tidak ada akses DB per request. TLS memilih sertifikat melalui SNI; hostname request dinormalisasi dan dicocokkan secara eksak. Tolak authority ambigu dan SNI/authority yang tidak cocok. HTTP host tak dikenal mendapat 404 generik; HTTPS dengan SNI tak dikenal ditolak saat handshake. Untuk host valid, redirect menggunakan hostname kanonik; selain itu teruskan sesuai aturan. Kegagalan upstream tidak memicu perpindahan ke host lain.
- **Control plane:** browser → listener privat HTTPS (Svelte/TypeScript dan API Rust satu origin) → libSQL/Turso. Backend memegang token Turso; browser tidak pernah berhubungan langsung dengan DB. Aplikasi admin tidak dapat dirutekan melalui listener publik.
- **State lokal:** penyimpanan terbatas untuk material TLS dan snapshot terakhir yang diketahui baik. Snapshot berisi referensi terhadap versi rahasia lokal, bukan kunci privat. Data plane memuat snapshot immutable dan setiap request memegang satu versi selama pemrosesan.

## Entitas dan kontrak admin

`config_revisions` menyimpan payload immutable, ID induk, aktor dan waktu; `proxy_hosts` menyimpan hostname kanonik, status, target, referensi TLS dan kebijakan redirect per revisi; `certificates` menyimpan metadata dan referensi material lokal; `sessions` menyimpan hash token dan masa berlaku; `audit_events` menyimpan tindakan/hasil teredaksi dengan ID korelasi. Simpan perubahan konfigurasi dan event penyimpanan dalam transaksi yang sama. Pisahkan status penerapan yang berubah dari payload revisi immutable.

| Endpoint usulan | Kontrak |
|---|---|
| `POST /api/session`, `DELETE /api/session` | Login dan logout; sesi cookie, tidak mengembalikan token di JSON. |
| `GET /api/status`, `GET /api/proxy-hosts` | Revisi aktif, tersimpan, konektivitas DB, hasil apply; daftar host menyatakan sumber revisinya. |
| `POST /api/certificates` | Impor dan validasi; kembalikan metadata saja. Impor tidak mengubah trafik. |
| `POST /api/revisions` | Simpan perubahan tervalidasi dengan revisi dasar; operasi create/update/disable/delete tidak mengubah trafik sampai aktivasi. |
| `POST /api/revisions/{id}/activate` | Terapkan revisi yang dipilih dengan precondition revisi aktif. |
| `POST /api/revisions/{id}/rollback` | Buat revisi baru dari versi terdahulu lalu jalankan prosedur aktivasi yang sama. |
| `GET /api/revisions`, `GET /api/audit-events` | Riwayat berpaginasi, tanpa material rahasia. |

Kode error: `401` sesi tidak valid, `403` kebijakan akses, `409` konflik revisi/hostname, `422` input tidak valid, `503` dependensi tidak tersedia. Error menyertakan kode stabil dan ID korelasi, tanpa detail rahasia. Revisi tersimpan bukan bukti aktivasi.

## Penerapan, crash, dan outage

1. Serialisasi operasi aktivasi. Periksa revisi dasar, validasi seluruh kandidat (hostname, sertifikat dan kebijakan tujuan), lalu simpan revisi immutable di Turso dengan precondition transaksional.
2. Siapkan snapshot, termasuk resolusi referensi rahasia dan konstruksi routing/TLS. Jika persiapan gagal, laporkan revisi tersimpan tetapi tidak aktif. Snapshot lama tetap dipakai.
3. Tulis snapshot kandidat ke file sementara yang terlindungi, sinkronkan ke disk, lalu promosikan secara atomik sebagai snapshot aktif persisten. Ini titik commit aktivasi: setelahnya pertukaran pointer snapshot di memori harus merupakan operasi tanpa I/O yang tidak dapat gagal secara normal. Acknowledge hanya setelah pertukaran. Status runtime melaporkan ID dari pointer yang benar-benar dipakai; audit membedakan commit, penerapan dan pemulihan.
4. Restart sebelum commit memakai snapshot lama. Restart setelah commit tetapi sebelum respons memakai snapshot yang sudah di-commit; UI harus memeriksa status jika hasil request tidak pasti. Rekonsiliasi status/audit dari snapshot dan jurnal lokal yang terlindungi; jangan aktifkan revisi Turso hanya karena lebih baru.
5. Saat koneksi Turso putus, tolak mutasi. Proxy tetap memakai snapshot valid terakhir, dengan pemeriksaan sertifikat dan kebijakan tujuan tetap berjalan. Endpoint status lokal tidak membuka akses publik; sesi yang tidak dapat divalidasi ditolak, bukan dipercaya dari cache. Tanpa snapshot yang valid, readiness proxy gagal dan rute tidak dilayani. Setelah koneksi pulih, tampilkan selisih revisi dan minta aktivasi eksplisit.

## Operasi dan pembuktian teknis

Pisahkan liveness, readiness proxy, dan status DB admin. Catat versi aktif dan hasil apply secara teredaksi. Backup DB serta material TLS/snapshot secara terpisah dan terenkripsi; uji pemulihan bersama agar referensi sertifikat tidak putus. Target deployment awal: satu host Linux dengan volume privat persisten.

Rujukan: [Pingora Proxy](https://docs.rs/pingora-proxy/latest/pingora_proxy/), [Svelte](https://svelte.dev/docs/svelte/overview), [Turso Rust SDK](https://docs.turso.tech/sdk/rust/quickstart).

**Status implementasi data plane (Pingora `0.9.1`):**
- Listener HTTP-only (`GRAVOXY_PROXY_ADDR`) dan TLS-only (`GRAVOXY_PROXY_TLS_ADDR`) terpisah dengan HTTP/2 (`enable_h2()`) dan OpenSSL `TlsAccept` dynamic SNI fail-closed (menolak SNI tak dikenal saat handshake; mendukung `:authority` HTTP/2 dan validasi konflik `Host` sesuai RFC 9113).
- `DnsCache` terbatas (4.096 entri, TTL default 30 detik via `GRAVOXY_DNS_CACHE_TTL_SECS`) memvalidasi setiap IP terhadap `UpstreamPolicy` dan mem-pin `SocketAddr` ke `HttpPeer`.
- Control plane (`axum`), scheduler ACME, health checker, dan `StreamSupervisor` berjalan di `ControlPlaneService` (`BackgroundService` Pingora). Koneksi TCP L4 keluar menggunakan Pingora `TransportConnector` + `BasicPeer` dengan listener Tokio agar port stream tetap mendukung hot-reload saat aktivasi revisi; UDP tetap di Tokio `UdpSocket`.
- Jumlah worker ditentukan otomatis via `GRAVOXY_WORKERS` atau batas CPU host / Linux cgroup v2 (`cpu.max`), dengan pool keep-alive default 128 (`GRAVOXY_UPSTREAM_POOL_SIZE`).
