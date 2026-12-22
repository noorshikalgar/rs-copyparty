import { readFileSync, readdirSync } from 'node:fs';
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// PDF.js fetches these while it runs: fonts for PDFs that don't bring their own, Asian character maps, and decoders
// for scanned pages. Copied next to the hashed assets, in a folder named after the version, so they are cached too.
function pdfjsFiles(): Plugin {
  const root = new URL('./node_modules/pdfjs-dist/', import.meta.url);
  return {
    name: 'pdfjs-files',
    apply: 'build',
    generateBundle() {
      // The licences of what the viewer is built from travel with it.
      const libs = ['@videojs/html', 'pdfjs-dist', 'highlight.js', 'markdown-it', 'docx-preview'];
      const text = libs.map((l) => {
        const dir = new URL(`./node_modules/${l}/`, import.meta.url);
        const f = readdirSync(dir).find((x) => /^licen[sc]e/i.test(x));
        return `${l}\n\n${f ? readFileSync(new URL(f, dir), 'utf8') : JSON.parse(readFileSync(new URL('package.json', dir), 'utf8')).license}`;
      });
      this.emitFile({ type: 'asset', fileName: 'licenses.txt', source: text.join('\n\n----------\n\n') });
      const { version } = JSON.parse(readFileSync(new URL('package.json', root), 'utf8'));
      for (const dir of ['cmaps', 'standard_fonts', 'wasm', 'iccs'])
        for (const f of readdirSync(new URL(dir + '/', root))) {
          // Scripts inside PDFs never run here, so their engine stays out.
          if (/quickjs|nowasm/i.test(f)) continue;
          this.emitFile({ type: 'asset', fileName: `assets/pdfjs-${version}/${dir}/${f}`, source: readFileSync(new URL(`${dir}/${f}`, root)) });
        }
    },
  };
}

// The server serves the UI under /.rcp/ so it never clashes with a user's folder names.
// In dev, Vite serves the app and proxies the API and file URLs to a running server on 3923.
export default defineConfig({
  base: '/.rcp/',
  plugins: [svelte(), pdfjsFiles()],
  build: { outDir: 'dist', emptyOutDir: true, target: 'es2022', assetsInlineLimit: 0, chunkSizeWarningLimit: 1000 },
  server: {
    port: 5273,
    proxy: { '/api': 'http://127.0.0.1:3923' },
  },
});
