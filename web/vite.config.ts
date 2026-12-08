import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// The Rust server serves `dist` on the admin listener and proxies `/api`.
// In development, Vite forwards `/api` to a locally running server so the app
// behaves identically without a separate CORS policy (SEC-02: no cross-origin).
export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:8787',
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
});
