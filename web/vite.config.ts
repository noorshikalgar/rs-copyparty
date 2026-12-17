import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// The server serves the UI under /.rcp/ so it never clashes with a user's folder names.
// In dev, Vite serves the app and proxies the API and file URLs to a running server on 3923.
export default defineConfig({
  base: '/.rcp/',
  plugins: [svelte()],
  build: { outDir: 'dist', emptyOutDir: true, target: 'es2022', assetsInlineLimit: 0 },
  server: {
    port: 5273,
    proxy: { '/api': 'http://127.0.0.1:3923' },
  },
});
