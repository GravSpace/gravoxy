# PRD — Gravoxy

Status: diimplementasikan (melampaui MVP awal — mencakup ACME, load balancing, L4 streams, DSL deklaratif, RBAC multi-user, dan analitik).

## Masalah dan cakupan

Operator homelab atau tim kecil perlu menerbitkan layanan web tanpa menyunting konfigurasi proxy manual. Gravoxy mengadopsi alur Proxy Hosts dari Nginx Proxy Manager, bukan identitas visualnya. MVP self-hosted: satu node, satu administrator, panel privat. Stack: Rust/Pingora, Svelte/TypeScript, libSQL/Turso.

| ID | Kebutuhan P0 | Kriteria penerimaan |
|---|---|---|
| FR-01 | Bootstrap dan login | Tidak ada kredensial bawaan; pengguna tanpa sesi tidak dapat melihat atau mengubah data admin. |
| FR-02 | Kelola proxy host | Buat, ubah, nonaktifkan, atau hapus pemetaan hostname eksak ke satu upstream HTTP(S). Tolak hostname duplikat setelah normalisasi dan upstream yang melanggar kebijakan. Draf tidak merutekan trafik. |
| FR-03 | Impor TLS | Pilih sertifikat via SNI; tolak pasangan kunci tidak cocok, rantai tidak valid, sertifikat kedaluwarsa, dan nama tidak tercakup. Redirect HTTPS opsional hanya dengan TLS valid. |
| FR-04 | Terapkan tanpa restart | Request baru memakai revisi baru setelah aktivasi; request berjalan memakai snapshot yang telah dipilih. Kegagalan sebelum aktivasi tidak mengganti revisi aktif. Tolak submit dari revisi dasar usang. |
| FR-05 | Audit dan rollback | Tampilkan revisi tersimpan dan aktif beserta hasil apply. Rollback membuat revisi baru setelah validasi ulang; audit mencatat tindakan dan hasil tanpa rahasia. |
| FR-06 | Bertahan saat Turso putus | Trafik menggunakan snapshot lokal terakhir yang valid. Admin tidak dapat melakukan mutasi. Restart tanpa snapshot valid tidak melayani rute. Revisi tertunda tidak aktif otomatis saat DB pulih. |

## Alur dan ukuran keberhasilan

Bootstrap lokal → login → tambah host → tentukan upstream → impor/pilih sertifikat → tinjau → terapkan → verifikasi revisi aktif. Pemulihan: Activity → pilih revisi terdahulu → tinjau selisih → konfirmasi rollback → verifikasi.

Target usulan, belum diukur: satu host HTTPS terbit dalam ≤10 menit setelah DNS, sertifikat, node, dan upstream siap; apply valid selesai ≤5 detik pada fixture 100 host dengan Turso sehat; selama outage Turso 5 menit, rute valid ke upstream sehat tetap melayani trafik dan tidak ada mutasi yang dilaporkan berhasil.

Di luar cakupan saat ini: wildcard routing, konfigurasi Nginx mentah / regex bebas / skrip Lua, runtime `try_files` (saat ini baru divalidasi saat simpan, belum dieksekusi di data plane Pingora), multi-tenant penuh, dan HA multi-node.

Lihat [Arsitektur](SYSTEM_ARCHITECTURE.md), [Keamanan](SECURITY.md), dan [Design System](DESIGN_SYSTEM.md).
