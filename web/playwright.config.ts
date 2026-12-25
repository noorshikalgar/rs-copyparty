import { defineConfig } from '@playwright/test';

// Journey tests drive the real server (debug build, embedded UI read from web/dist) on fresh demo data.
// Uses the installed Microsoft Edge, so no browser download is needed.
// SLOT=1, 2, … gives a run its own port and demo data, so parts of the suite can run side by side.
const SLOT = Number(process.env.SLOT ?? 0);
const PORT = 3941 + SLOT;
const DATA = `data/e2e${SLOT || ''}`;
export default defineConfig({
  testDir: 'tests',
  timeout: 30_000,
  fullyParallel: SLOT > 0, // lets --shard cut inside a file
  workers: 1,
  outputDir: `test-results/${SLOT}`,
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    channel: 'msedge',
    viewport: { width: 1280, height: 800 },
    acceptDownloads: true,
    permissions: ['clipboard-read', 'clipboard-write'],
  },
  webServer: {
    command: `bash -c "scripts/make-demo.sh ${DATA}/demo && CARGO_TARGET_DIR=target/e2e cargo run --quiet -- -c ${DATA}/demo.toml --port ${PORT} --bind 127.0.0.1"`,
    cwd: '..',
    url: `http://127.0.0.1:${PORT}/api/info`,
    timeout: 180_000,
    reuseExistingServer: false,
  },
});
