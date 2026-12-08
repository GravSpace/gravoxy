# Design System — Gravoxy

Status: spesifikasi UI, belum diimplementasikan. Lihat [PRD](PRD.md), [Arsitektur](SYSTEM_ARCHITECTURE.md), dan [Keamanan](SECURITY.md).

## Prinsip dan navigasi

Utamakan hostname, upstream, dan revisi yang benar-benar melayani trafik. UI tidak menganggap revisi tersimpan sudah aktif atau menyamakan koneksi DB dengan kesehatan upstream. Gunakan bentuk visual sendiri, dengan alur manajemen host yang familiar.

| Layar | Isi dan tindakan |
|---|---|
| Login (FR-01) | Form dengan label, dukungan password manager, error generik dan panduan saat koneksi admin terganggu. |
| Proxy Hosts (FR-02, FR-04) | Daftar hostname, upstream, status host dan revisi. Editor mengelompokkan Domain, Upstream, TLS; tampilkan ringkasan selisih sebelum Terapkan. Nonaktifkan/hapus baru memengaruhi trafik setelah apply. |
| Certificates (FR-03) | Tampilkan nama, cakupan DNS, tanggal kedaluwarsa dan referensi host. Impor sertifikat/kunci; jangan tampilkan kembali kunci, jangan simpan di browser, dan bersihkan field kunci setelah submit. |
| Activity (FR-05) | Riwayat revisi dan audit dengan ID/korelasi. Untuk rollback tampilkan selisih dan dampak, lalu konfirmasi bahwa aksi membuat revisi baru. |
| Status global (FR-06) | Banner degraded/read-only bila status dapat dibaca secara sah. Jika sesi tidak dapat divalidasi, tampilkan layar koneksi bermasalah tanpa data privat; proxy publik mungkin tetap berjalan. |

## Token dan komponen

| Kelompok | Spesifikasi awal |
|---|---|
| Warna | Token `surface`, `surface-raised`, `text`, `text-muted`, `border`, `accent`, `focus`, `status-success`, `status-warning`, `status-danger`. Petakan masing-masing untuk tema terang dan gelap; validasi pasangan warna sebelum rilis, bukan inversi otomatis. |
| Tipografi | Font sistem untuk teks, monospace untuk hostname dan ID revisi. Teks dasar 16 px, metadata 14 px, judul halaman 24 px; jangan potong hostname tanpa cara mengakses nilai lengkap. |
| Spasi | Skala 4, 8, 12, 16, 24, 32 px. Radius 6 px untuk kontrol, 10 px untuk panel. |
| Fokus | Ring 2 px dengan offset 2 px, terlihat pada kedua tema. Jangan menyampaikan status lewat warna saja. |

Inventaris komponen Svelte: `AppShell`, `ProxyHostTable`, `HostForm`, `CertificateImportForm`, `RevisionDiff`, `StatusBadge`, `ConnectionBanner`, `InlineError`, `ConfirmDialog`. Gunakan elemen semantik terlebih dahulu. Pada layar sempit, navigasi menjadi menu dan tabel dapat bergulir dalam region berlabel; editor menjadi satu kolom tanpa menyembunyikan tindakan penting.

## Status dan interaksi

- **Draf:** perubahan hanya pada formulir; beri peringatan bila meninggalkan isian belum tersimpan.
- **Tersimpan, belum aktif / sedang menerapkan:** tampilkan ID kandidat dan versi yang masih melayani trafik. Cegah submit ganda.
- **Aktif:** tampilkan notifikasi sukses hanya setelah ID yang melayani trafik dikonfirmasi.
- **Aktivasi gagal:** tampilkan versi aktif yang masih dipakai, alasan teredaksi, dan opsi perbaiki/coba ulang. Jika respons hilang, cek status sebelum mengulang.
- **Konflik:** pertahankan isian nonrahasia; tawarkan muat versi terbaru dan tinjau selisih, jangan menimpa diam-diam.
- **Loading / kosong / invalid:** label loading yang dapat dibaca pembaca layar, tindakan utama pada state kosong, error terhubung ke field dan ringkasan setelah submit.
- **Degraded:** nonaktifkan mutasi dan tampilkan alasan. Jangan mengklaim semua upstream sehat. Jika revisi aktif tidak diketahui, tulis demikian.

Target WCAG 2.2 AA: verifikasi kontras teks (4,5:1 normal, 3:1 besar) dan elemen UI relevan (3:1), navigasi keyboard, fokus tidak tertutup dan dikembalikan setelah dialog, pesan status diumumkan, serta reflow pada 320 CSS px. Uji alur login, penerapan, dan rollback dengan keyboard serta pembaca layar. MVP memakai tabel dan label status, bukan grafik analitik.

## Desain dengan Tailwind CSS

Gunakan **Tailwind CSS v4** (konfigurasi CSS-first lewat `@import "tailwindcss";` dan `@theme`) di aplikasi Svelte/TypeScript agar token desain langsung tersedia sebagai utilitas (`bg-surface`, `text-text-muted`, `rounded-control`, `rounded-panel`, `outline-focus`) tanpa lapisan abstraksi komponen pihak ketiga yang berat.

### Konfigurasi tema dan token (`app.css`)

- Pasang `<meta name="color-scheme" content="light dark">` di `<head>` (`app.html`) dan `color-scheme: light dark;` pada `:root` agar kontrol form, scrollbar, serta kanvas awal mengikuti preferensi sistem tanpa kilatan tema salah (FOUC).
- Petakan pasangan warna terang dan gelap secara eksplisit pada `:root` dengan fallback `@media (prefers-color-scheme: dark)` dan `light-dark()`. Nilai acuan di bawah sudah lolos rasio kontras WCAG 2.2 AA terhadap `surface` dan `surface-raised` (teks ≥ 4,5:1; batas kontrol ≥ 3:1).

```css
@import "tailwindcss";

:root {
  color-scheme: light dark;

  --surface-light: #f8fafc;
  --surface-dark: #0b1120;
  --surface-raised-light: #ffffff;
  --surface-raised-dark: #111827;
  --text-light: #0f172a;
  --text-dark: #f1f5f9;
  --text-muted-light: #475569;
  --text-muted-dark: #94a3b8;
  --border-light: #64748b;
  --border-dark: #64748b;
  --accent-light: #1d4ed8;
  --accent-dark: #60a5fa;
  --accent-text-light: #ffffff;
  --accent-text-dark: #0b1120;
  --focus-light: #1d4ed8;
  --focus-dark: #93c5fd;
  --status-success-light: #15803d;
  --status-success-dark: #4ade80;
  --status-warning-light: #92400e;
  --status-warning-dark: #facc15;
  --status-danger-light: #b91c1c;
  --status-danger-dark: #f87171;

  --token-surface: var(--surface-light);
  --token-surface-raised: var(--surface-raised-light);
  --token-text: var(--text-light);
  --token-text-muted: var(--text-muted-light);
  --token-border: var(--border-light);
  --token-accent: var(--accent-light);
  --token-accent-text: var(--accent-text-light);
  --token-focus: var(--focus-light);
  --token-status-success: var(--status-success-light);
  --token-status-warning: var(--status-warning-light);
  --token-status-danger: var(--status-danger-light);

  @media (prefers-color-scheme: dark) {
    --token-surface: var(--surface-dark);
    --token-surface-raised: var(--surface-raised-dark);
    --token-text: var(--text-dark);
    --token-text-muted: var(--text-muted-dark);
    --token-border: var(--border-dark);
    --token-accent: var(--accent-dark);
    --token-accent-text: var(--accent-text-dark);
    --token-focus: var(--focus-dark);
    --token-status-success: var(--status-success-dark);
    --token-status-warning: var(--status-warning-dark);
    --token-status-danger: var(--status-danger-dark);
  }

  @supports (color: light-dark(white, black)) {
    --token-surface: light-dark(var(--surface-light), var(--surface-dark));
    --token-surface-raised: light-dark(var(--surface-raised-light), var(--surface-raised-dark));
    --token-text: light-dark(var(--text-light), var(--text-dark));
    --token-text-muted: light-dark(var(--text-muted-light), var(--text-muted-dark));
    --token-border: light-dark(var(--border-light), var(--border-dark));
    --token-accent: light-dark(var(--accent-light), var(--accent-dark));
    --token-accent-text: light-dark(var(--accent-text-light), var(--accent-text-dark));
    --token-focus: light-dark(var(--focus-light), var(--focus-dark));
    --token-status-success: light-dark(var(--status-success-light), var(--status-success-dark));
    --token-status-warning: light-dark(var(--status-warning-light), var(--status-warning-dark));
    --token-status-danger: light-dark(var(--status-danger-light), var(--status-danger-dark));
  }
}

@theme {
  --color-surface: var(--token-surface);
  --color-surface-raised: var(--token-surface-raised);
  --color-text: var(--token-text);
  --color-text-muted: var(--token-text-muted);
  --color-border: var(--token-border);
  --color-accent: var(--token-accent);
  --color-accent-text: var(--token-accent-text);
  --color-focus: var(--token-focus);
  --color-status-success: var(--token-status-success);
  --color-status-warning: var(--token-status-warning);
  --color-status-danger: var(--token-status-danger);

  --font-sans: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  --font-mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;

  --radius-control: 6px;
  --radius-panel: 10px;
}
```

### Aturan utilitas Tailwind

- **Spasi & ukuran teks:** gunakan kelipatan standar Tailwind `1, 2, 3, 4, 6, 8` (`4, 8, 12, 16, 24, 32 px`), teks dasar `text-base` (`16 px`), metadata `text-sm` (`14 px`), judul halaman `text-2xl font-semibold` (`24 px`).
- **Fokus & Forced Colors:** gunakan `focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus` alih-alih mengandalkan `ring-*` (`box-shadow`) saja, karena `outline` tetap terlihat pada Windows High Contrast / Forced Colors Mode.
- **Nilai sensitif/panjang:** gunakan `font-mono break-all` pada hostname, target upstream, ID revisi, dan ID korelasi; hindari `truncate` yang menyembunyikan hostname tanpa cara membaca nilai utuh.
- **Reflow 320 px:** gunakan `min-w-0` pada anak flex/grid agar teks panjang tidak mendorong lebar viewport, susun form dengan `grid-cols-1` pada layar sempit, dan tempatkan tabel di kontainer `overflow-x-auto` dengan `tabindex="0"` serta `aria-label`.

### Pemetaan komponen Svelte

| Komponen | Elemen semantik | Pola kelas Tailwind inti |
|---|---|---|
| `AppShell` | `<header>`, `<nav>`, `<main>` | `min-h-dvh bg-surface text-text font-sans`; skip-link `sr-only focus:not-sr-only`; sidebar/menu responsif `flex flex-col md:flex-row`, konten `min-w-0 flex-1 p-4 md:p-6`. |
| `ProxyHostTable` | `<div role="region">`, `<table>` | Wrapper `overflow-x-auto rounded-panel border border-border bg-surface-raised`; sel hostname `font-mono text-sm break-all`; baris berpadding `px-4 py-3`. |
| `HostForm` | `<form>`, `<fieldset>` | `grid grid-cols-1 gap-6`; tiap grup (Domain, Upstream, TLS) memakai `rounded-panel border border-border bg-surface-raised p-4 space-y-4`; kontrol `w-full rounded-control border border-border bg-surface px-3 py-2 text-base`. |
| `CertificateImportForm` | `<form>`, `<textarea>` / `<input type="file">` | Tata letak satu kolom `space-y-4`; field kunci memakai `font-mono text-sm`, tanpa menyimpan nilai di `localStorage`/state persisten dan direset setelah submit. |
| `RevisionDiff` | `<section>`, `<dl>` / `<pre>` | Panel `rounded-panel border border-border bg-surface-raised p-4 font-mono text-sm`; tandai perubahan dengan simbol `+`/`-` + teks status, bukan warna latar saja. |
| `StatusBadge` | `<span>` | `inline-flex items-center gap-1.5 rounded-control border border-current px-2 py-0.5 text-sm font-medium` dipadukan dengan `text-status-success` / `text-status-warning` / `text-status-danger` dan ikon `aria-hidden="true"`. |
| `ConnectionBanner` | `<div role="status">` / `role="alert"` | `flex flex-wrap items-center justify-between gap-3 rounded-panel border border-status-warning bg-surface-raised p-4 text-sm`. |
| `InlineError` | `<p role="alert">` / ringkasan `<ul>` | `mt-1.5 flex items-start gap-1.5 text-sm text-status-danger` terhubung lewat `aria-describedby` ke field terkait. |
| `ConfirmDialog` | `<dialog>` (`showModal()`) | `m-auto w-[min(100%-2rem,32rem)] rounded-panel border border-border bg-surface-raised p-6 text-text backdrop:bg-black/50`; fokus otomatis dikembalikan browser saat dialog ditutup. |
