import { defineConfig } from '@playwright/test';

// Journey tests drive the real server (debug build, embedded UI read from web/dist) on fresh demo data.
// Uses the installed Microsoft Edge, so no browser download is needed.
const PORT = 3941;
export default defineConfig({
  testDir: 'tests',
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    channel: 'msedge',
    viewport: { width: 1280, height: 800 },
    acceptDownloads: true,
    permissions: ['clipboard-read', 'clipboard-write'],
  },
  webServer: {
    command: `bash -c "scripts/make-demo.sh data/e2e/demo && CARGO_TARGET_DIR=target/e2e cargo run --quiet -- -c data/e2e/demo.toml --port ${PORT} --bind 127.0.0.1"`,
    cwd: '..',
    url: `http://127.0.0.1:${PORT}/api/info`,
    timeout: 180_000,
    reuseExistingServer: false,
  },
});
