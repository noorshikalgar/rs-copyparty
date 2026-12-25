// "Louder" for quiet videos: what really comes out of the page is measured.
import { test, expect, type Page } from '@playwright/test';

/** Listens at the page's loudspeaker, wherever the sound comes from. */
const ear = () => {
  const w = window as unknown as { level: () => number };
  const real = AudioNode.prototype.connect as (...a: unknown[]) => AudioNode;
  let an: AnalyserNode | null = null;
  AudioNode.prototype.connect = function (this: AudioNode, ...a: unknown[]) {
    if (a[0] instanceof AudioDestinationNode) {
      an ??= this.context.createAnalyser();
      an.fftSize = 16384;
      real.call(this, an);
    }
    return real.apply(this, a);
  } as typeof AudioNode.prototype.connect;
  w.level = () => {
    if (!an) return -200;
    const d = new Float32Array(an.fftSize);
    an.getFloatTimeDomainData(d);
    return 10 * Math.log10(d.reduce((x, y) => x + y * y, 0) / d.length + 1e-20);
  };
};
const level = (p: Page) => p.evaluate(() => (window as unknown as { level: () => number }).level());

test('Louder lifts a quiet video, the volume still counts, and it is remembered', async ({ page }) => {
  await page.addInitScript(ear);
  await page.goto('/Deep/samples/');
  const row = page.locator('.rows .row', { has: page.locator('.name', { hasText: 'quiet.mp4' }) });
  await row.dblclick();
  const v = page.locator('.viewer');
  const video = v.locator('video');
  await video.evaluate((x: HTMLVideoElement) => { x.loop = true; });
  const b = v.getByRole('button', { name: 'Louder' });
  await expect(b).toHaveAttribute('aria-pressed', 'false');
  expect(await level(page), 'nothing is touched while it is off').toBe(-200);

  const settled = async () => {
    await page.waitForTimeout(1200);
    return level(page);
  };
  await b.click();
  await expect(b).toHaveAttribute('aria-pressed', 'true');
  const loud = await settled();
  await page.keyboard.press('b');
  await expect(b).toHaveAttribute('aria-pressed', 'false');
  const plain = await settled();
  expect(loud - plain, `louder ${loud}, plain ${plain}`).toBeGreaterThan(7);
  expect(loud).toBeLessThan(-3);

  // Half the volume is half the sound (6 dB), with Louder too.
  await page.keyboard.press('b');
  await video.evaluate((x: HTMLVideoElement) => { x.volume = 0.5; });
  expect(loud - (await settled())).toBeGreaterThan(5);
  expect(loud - (await level(page))).toBeLessThan(7);
  await video.evaluate((x: HTMLVideoElement) => { x.volume = 0; });
  expect(await settled()).toBeLessThan(-90);

  await page.reload();
  await row.dblclick();
  await expect(v.getByRole('button', { name: 'Louder' })).toHaveAttribute('aria-pressed', 'true');
});
