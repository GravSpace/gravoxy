# Security — Gravoxy

Status: rancangan kontrol defensif MVP. Lihat [PRD](PRD.md), [Arsitektur](SYSTEM_ARCHITECTURE.md), dan [Design System](DESIGN_SYSTEM.md).

## Aset dan batas kepercayaan

Lindungi akses administrator, konfigurasi aktif, kunci TLS, token Turso, sesi, dan audit. Trafik publik tidak tepercaya. Jaringan admin mengurangi eksposur tetapi bukan pengganti autentikasi. Turso menyimpan konfigurasi dan metadata, bukan material kunci TLS. Node dan operator dengan akses OS merupakan bagian dari basis tepercaya MVP.

| ID | Ancaman | Kontrol | Verifikasi penerimaan |
|---|---|---|---|
| SEC-01 | Akses panel tanpa izin (FR-01) | Listener privat dengan TLS dan firewall; bootstrap melalui akses lokal satu kali; simpan password dengan Argon2id dan salt acak; batasi percobaan login per sumber dan akun. | Panel tidak dapat dijangkau lewat proxy publik; bootstrap tidak dapat dipakai ulang; login berlebih dibatasi. |
| SEC-02 | Pencurian sesi dan CSRF (FR-01) | Cookie sesi opaque `HttpOnly`, `Secure`, `SameSite=Strict`; simpan hash token, gunakan kedaluwarsa idle/absolut, rotasi saat login dan cabut saat logout. Verifikasi Origin dan token CSRF pada mutasi browser; tidak ada CORS lintas origin. | Sesi lama ditolak setelah logout; mutasi tanpa validasi CSRF ditolak; sesi tak dapat diperiksa saat DB putus tidak dipercaya. |
| SEC-03 | Tujuan upstream melanggar batas jaringan (FR-02) | Hanya HTTP(S); allowlist jaringan dan port milik operator di luar konfigurasi host. Blokir metadata cloud, listener admin/proxy sendiri dan alamat yang tidak dapat dijadikan tujuan unicast. Validasi alamat aktual saat koneksi, termasuk IPv6; hubungkan ke IP yang diperiksa tanpa resolusi ulang dan verifikasi nama TLS asli. Proxy tidak mengikuti redirect upstream. | Fixture jaringan privat terizinkan lulus; target di luar kebijakan ditolak pada validasi dan saat resolusi berubah. |
| SEC-04 | Pemalsuan identitas request/TLS (FR-02, FR-03) | Default deny hostname tak dikenal; buang header forwarding dari klien publik dan bentuk ulang dari koneksi tepercaya. Gunakan parser Pingora, hapus hop-by-hop headers sesuai protokol, terapkan batas ukuran/timeouts dan verifikasi sertifikat upstream. | Host/SNI yang tidak konsisten ditolak; upstream menerima metadata forwarding yang dibentuk proxy, bukan nilai klien. |
| SEC-05 | Bocor kunci dan kredensial (FR-03, FR-05) | Kunci TLS tetap lokal dengan akses minimum; token Turso di secret store/deployment, bukan frontend. Log, audit, error dan snapshot dilarang menyimpan kunci, token, password atau header sensitif. Enkripsi backup dan batasi akses. | Impor hanya mengembalikan metadata; cek fixture log/backup dan hak akses file. |
| SEC-06 | Aktivasi tidak sah atau tidak konsisten (FR-04–FR-06) | Validasi kandidat dan precondition revisi; snapshot dengan validasi struktur/integritas, izin volume ketat dan promosi atomik. Audit perubahan dengan aktor, ID revisi/korelasi, waktu, hasil. | Revisi usang ditolak; crash/outage tidak mengaktifkan revisi yang belum di-commit; snapshot rusak tidak dipakai. |

## Operasi dan insiden

Jika Turso putus, lanjutkan hanya rute dari snapshot valid dan tolak mutasi. Jika kebijakan tujuan, material TLS, atau integritas snapshot tidak dapat diverifikasi, tolak trafik yang terdampak. Jangan mengganti TLS dengan HTTP secara otomatis. Sediakan cara operator menghentikan listener publik di luar panel saat DB putus dan rute perlu segera diblokir.

Jika rahasia diduga bocor: isolasi akses admin, preservasi audit teredaksi, cabut sesi/token dan rotasi material terkait, lalu pulihkan dari revisi yang diverifikasi. Rollback konfigurasi tidak boleh menghidupkan kembali sertifikat yang dicabut; pertahankan status pencabutan di luar payload revisi. Uji restore gabungan DB dan material lokal sebelum penggunaan produksi.
