# Panduan Brand & Logo — Gravoxy

Dokumen ini mendefinisikan penggunaan resmi identitas visual **Gravoxy — Gravity Gate (Parallel Cut)** agar konsisten di antarmuka web, dokumentasi, terminal, dan aset aplikasi.

## 1. Konsep & Konstruksi

- **Nama simbol:** *Gravity Gate (Parallel Cut)*
- **Ide:** Cincin huruf **G** tegas dengan bukaan kanan atas `−45°` dan batang sinyal masuk (*ingress bar*) berpotongan diagonal paralel `45°` yang melambangkan rute proxy presisi menuju snapshot aktif.
- **Geometri:** Kanvas simbol `256×256` (`viewBox="0 0 256 256"`), seluruh garis lurus terkunci pada sudut tepat `0°`, `45°`, dan `90°`, tanpa gradasi, tanpa filter, dan tanpa `<text>`.
- **Wordmark:** Huruf *geometric grotesque* kustom (`Gravoxy`) yang sepenuhnya dikonversi menjadi `<path>` vektor murni (sudut diagonal huruf `x` terkunci tepat `60°/120°`). Pada lockup, aksen teal hanya dipakai pada simbol agar tidak terjadi duplikasi visual dengan huruf `G` di wordmark.

## 2. Palet Warna (Selaras dengan `web/src/styles/tokens.css`)

| Peran | Hex | Penggunaan |
|---|---|---|
| Obsidian Tile | `#0c0d10` | Latar tetap `favicon.svg`, `favicon.ico`, `apple-touch-icon`, ikon PWA |
| Light Ink | `#111318` | Cincin simbol & wordmark pada latar terang (`#f8f9fb`, `#ffffff`) |
| Dark Ink | `#eef0f4` | Cincin simbol & wordmark pada latar gelap (`#0c0d10`, `#111216`) |
| Signal Teal (Light) | `#0f766e` | Batang sinyal aktif pada latar terang / monokrom |
| Signal Teal (Dark) | `#2dd4bf` | Batang sinyal aktif pada tile gelap / mode gelap |

## 3. Varian Master (`web/public/brand/`)

| File | Penggunaan |
|---|---|
| `gravoxy-mark.svg` | Simbol warna utama untuk latar terang |
| `gravoxy-mark-dark.svg` | Simbol warna utama untuk latar gelap |
| `gravoxy-mark-small.svg` | *Small-size optical cut* (ring `44 px`, celah bawah `24 px`) untuk ukuran `16–32 px` |
| `gravoxy-mark-black.svg` | Versi 1-warna hitam pekat (cetak / monokrom) |
| `gravoxy-mark-white.svg` | Versi 1-warna putih (dikoreksi iradiasi `~2 px` lebih tipis) |
| `gravoxy-mark-mono.svg` | Versi 1-warna teal `#0f766e` |
| `gravoxy-app-icon.svg` | Ikon tile gelap (`#0c0d10`, `rx="56"`) — identik dengan `web/public/favicon.svg` |
| `gravoxy-wordmark.svg` / `-dark.svg` | Wordmark *outlined* berdiri sendiri (dengan aksen teal pada huruf `G`) |
| `gravoxy-lockup.svg` / `-dark.svg` | Lockup horizontal (simbol teal + wordmark monokrom) |
| `gravoxy-lockup-stacked.svg` | Lockup vertikal untuk cover README / halaman presentasi |

## 4. Aset Web & Favicon (`web/public/`)

- `favicon.svg` — always-dark rounded-square tile (`#0c0d10` + `#eef0f4` + `#2dd4bf`)
- `favicon.ico` — multi-size `16×16`, `32×32`, `48×48`
- `favicon-16x16.png`, `favicon-32x32.png`, `favicon-48x48.png`
- `apple-touch-icon.png` — `180×180` (tile full-bleed `#0c0d10`)
- `icon-192.png`, `icon-512.png` — ikon PWA standar
- `maskable-512.png` — `512×512` full-bleed dengan *safe zone* adaptif Android
- `site.webmanifest` — metadata aplikasi & deklarasi ikon

## 5. Ruang Aman & Ukuran Minimum

- **Clear space:** minimal `0,25 × tinggi simbol` di keempat sisi simbol atau lockup.
- **Ukuran minimum:**
  - Simbol pada tile (`favicon` / `BrandMark`): `16 px` (gunakan `gravoxy-mark-small.svg` / `variant="tile"`).
  - Lockup horizontal: lebar minimal `120 px`.
  - Wordmark berdiri sendiri: lebar minimal `96 px`.

## 6. Penggunaan di Komponen Svelte

Gunakan [BrandMark.svelte](file:///Users/rizal/Development/Gravity%20Space/gravoxy/web/src/lib/ui/BrandMark.svelte) alih-alih menulis SVG atau kotak huruf `G` inline secara manual:

```svelte
<BrandMark size={28} />                 <!-- always-dark tile dengan aksen teal (default) -->
<BrandMark size={24} variant="mark" />  <!-- simbol transparan adaptif tema -->
<BrandMark size={24} variant="mono" />  <!-- 1 warna mengikuti currentColor -->
```

## 7. Larangan Penggunaan

- Jangan menambahkan bayangan (`drop-shadow`), glow, atau gradasi pada simbol/wordmark.
- Jangan mengubah proporsi atau sudut `45°` pada batang sinyal maupun bukaan cincin.
- Jangan meletakkan `gravoxy-mark-dark.svg` di atas latar terang atau `gravoxy-mark.svg` di atas latar gelap.
- Jangan menggunakan kembali kotak huruf `G` teks biasa sebagai pengganti logo.
