// One player: a video goes small and big again, the next one follows, and other folders add to the list.
import { test, expect, type Page } from '@playwright/test';

const S = '/Videos/Night%20Train%20S01/';
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: name }) });
const small = (p: Page) => p.getByRole('region', { name: 'Video player' });
const at = (p: Page) => small(p).locator('video').evaluate((x: HTMLVideoElement) => x.currentTime);
const sounds = (p: Page) => p.evaluate(() => [...document.querySelectorAll<HTMLMediaElement>('audio, video')].filter((x) => !x.paused).length);

test('a video goes to the corner, keeps its second, and comes back big', async ({ page }) => {
  await page.goto(S);
  await row(page, 'E03.1080p.WEB.mp4').dblclick();
  const big = page.locator('.viewer video');
  await expect.poll(() => big.evaluate((x: HTMLVideoElement) => x.currentTime)).toBeGreaterThan(0.1);
  await big.evaluate((x: HTMLVideoElement) => { x.pause(); x.currentTime = 2.5; });
  await page.locator('.viewer .tools').getByRole('button', { name: 'Make small' }).click();
  await expect(page.locator('.viewer')).toHaveCount(0);
  await expect(small(page)).toContainText('Night.Train.S01E03');
  await expect(small(page)).toContainText('3 of 12');
  await expect.poll(() => at(page)).toBeGreaterThan(2.4);

  // It goes on in another folder, and a song there takes its place instead of playing along.
  await small(page).locator('video').evaluate((x: HTMLVideoElement) => { x.pause(); x.currentTime = 1; });
  await page.keyboard.press('Backspace');
  await expect(page).toHaveURL('/Videos/');
  await expect(small(page)).toContainText('Night.Train.S01E03');
  await small(page).getByRole('button', { name: 'Make big' }).click();
  await expect(page).toHaveURL(S);
  await expect(page.locator('.viewer .title')).toContainText('E03');
  await expect(small(page)).toHaveCount(0);
  await expect.poll(() => big.evaluate((x: HTMLVideoElement) => x.currentTime)).toBeGreaterThan(0.9);
  await page.keyboard.press('Space');
  await expect.poll(() => sounds(page)).toBe(1);
  await page.keyboard.press('i');
  await expect(small(page)).toBeVisible();
  await page.goto('/Music/');
  await expect(small(page), 'a reload ends it').toHaveCount(0);
});

test('paused stays paused, from big to small and back; the button at the seek line is ours', async ({ page }) => {
  await page.goto(S);
  await row(page, 'E03.1080p.WEB.mp4').dblclick();
  const big = page.locator('.viewer video');
  const state = (l: typeof big) => l.evaluate((x: HTMLVideoElement) => [x.paused, x.readyState > 1 && Math.round(x.currentTime)]);
  await expect.poll(() => big.evaluate((x: HTMLVideoElement) => x.currentTime)).toBeGreaterThan(0.1);
  await page.keyboard.press('Space');
  await big.evaluate((x: HTMLVideoElement) => { x.currentTime = 3; });
  await page.locator('.viewer video-player').hover();
  await page.locator('.viewer video-player').getByRole('button', { name: 'Make small' }).click();
  await expect(page.locator('.viewer')).toHaveCount(0);
  expect(await page.evaluate(() => document.pictureInPictureElement)).toBeNull();
  const little = small(page).locator('video');
  await expect.poll(() => state(little)).toEqual([true, 3]);
  await page.waitForTimeout(600);
  expect(await state(little)).toEqual([true, 3]);
  await expect(small(page).getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  await small(page).getByRole('button', { name: 'Make big' }).click();
  await expect.poll(() => state(big)).toEqual([true, 3]);
  await page.waitForTimeout(600);
  expect(await state(big)).toEqual([true, 3]);
  // Another one is a new start.
  await page.locator('.viewer').getByRole('listitem').nth(4).getByRole('button', { name: /^Night/ }).click();
  await expect.poll(() => big.evaluate((x: HTMLVideoElement) => !x.paused && x.currentTime > 0.1)).toBe(true);
  // Playing stays playing.
  await page.keyboard.press('i');
  await expect.poll(() => little.evaluate((x: HTMLVideoElement) => !x.paused && x.currentTime > 0.1)).toBe(true);
});

test('files from other folders join the list; a song replaces the video, never both', async ({ page }) => {
  await page.goto(S);
  await row(page, 'E12.1080p.WEB.mp4').dblclick();
  await page.locator('.viewer .tools').getByRole('button', { name: 'Make small' }).click();
  await small(page).locator('video').evaluate((x: HTMLVideoElement) => { x.loop = true; });
  await small(page).getByRole('button', { name: 'Playing list' }).click();
  await expect(small(page).getByRole('listitem')).toHaveCount(12);
  const files = (await page.locator('.rows').boundingBox())!;
  expect(files.y + files.height, 'the files stay above the status bar').toBeLessThanOrEqual((await page.locator('footer, .status').first().boundingBox())!.y + 1);
  await page.locator('.rows').focus();
  await page.keyboard.press('Backspace');
  await row(page, 'eid-2026.mp4').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Add to playing list' }).click();
  await expect(page.locator('.toasts')).toContainText('Added “eid-2026.mp4” to the playing list');
  await expect(small(page).getByRole('listitem')).toHaveCount(13);
  // Already in: not offered twice.
  await row(page, 'eid-2026.mp4').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Download' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Add to playing list' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await small(page).getByRole('button', { name: 'Take Night.Train.S01E01.1080p.WEB.mp4 off the list' }).click();
  await expect(small(page)).toContainText('11 of 12');
  await small(page).getByRole('button', { name: 'Next track' }).click();
  await expect(small(page)).toContainText('12 of 12');
  await expect(small(page).locator('[aria-current]')).toContainText('eid-2026');

  await page.keyboard.press('Control+k');
  await page.keyboard.type('Rain on Tin');
  await expect(page.locator('.palette')).toContainText('02 - Rain on Tin.mp3');
  await page.keyboard.press('Enter');
  await row(page, '02 - Rain on Tin.mp3').dblclick();
  await expect(small(page)).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Audio player' })).toContainText('2 of 3');
  await expect.poll(() => sounds(page)).toBe(1);
});

test('the next episode follows after a moment, in full screen too, unless that is off', async ({ page }) => {
  await page.goto(S);
  await row(page, 'E01.1080p.WEB.mp4').dblclick();
  const v = page.locator('.viewer');
  const video = v.locator('video');
  const end = () => video.evaluate((x: HTMLVideoElement) => { x.currentTime = x.duration - 0.2; void x.play(); });
  await expect.poll(() => video.evaluate((x: HTMLVideoElement) => x.currentTime)).toBeGreaterThan(0.1);
  await page.keyboard.press('f');
  await expect.poll(() => page.evaluate(() => !!document.fullscreenElement)).toBe(true);
  await end();
  await expect(v.locator('.next')).toContainText('Next in');
  await expect(v.locator('.next')).toContainText('S01E02');
  await expect(v.locator('.title')).toContainText('E02', { timeout: 8000 });
  expect(await page.evaluate(() => !!document.fullscreenElement), 'still full screen').toBe(true);
  await expect.poll(() => video.evaluate((x: HTMLVideoElement) => !x.paused && x.currentTime > 0.1)).toBe(true);
  // Its own subtitles came along, and only its own.
  const cues = await video.evaluate(async (x: HTMLVideoElement) => {
    const t = [...x.textTracks].filter((t) => t.kind === 'subtitles');
    t[0].mode = 'showing';
    await new Promise((r) => setTimeout(r, 500));
    return [t.length, (t[0].cues?.[0] as VTTCue)?.text];
  });
  expect(cues[0]).toBe(3);
  expect(cues[1]).toContain('Episode 02');
  await page.keyboard.press('f');
  await expect.poll(() => page.evaluate(() => !!document.fullscreenElement)).toBe(false);

  await end();
  await expect(v.locator('.next')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(v.locator('.next')).toHaveCount(0);
  await expect(v.locator('.title'), 'Escape only said no').toContainText('E02');

  await v.getByRole('switch', { name: 'Play next automatically' }).click();
  await end();
  await expect.poll(() => video.evaluate((x: HTMLVideoElement) => x.ended)).toBe(true);
  await page.waitForTimeout(300);
  await expect(v.locator('.next')).toHaveCount(0);
  // Remembered, and the same switch in the small player. The last one ends the list.
  await page.keyboard.press('i');
  await small(page).getByRole('button', { name: 'Playing list' }).click();
  const auto = small(page).getByRole('switch', { name: 'Play next automatically' });
  await expect(auto).toHaveAttribute('aria-checked', 'false');
  await auto.click();
  const endSmall = () => small(page).locator('video').evaluate((x: HTMLVideoElement) => { x.currentTime = x.duration - 0.2; void x.play(); });
  await endSmall();
  await expect(small(page)).toContainText('Next in');
  await small(page).getByRole('button', { name: 'Cancel' }).click();
  await small(page).getByRole('button', { name: /^Night.Train.S01E12/ }).click();
  await expect(small(page)).toContainText('12 of 12');
  await expect.poll(() => at(page)).toBeGreaterThan(0.1);
  await endSmall();
  await expect.poll(() => small(page).locator('video').evaluate((x: HTMLVideoElement) => x.ended)).toBe(true);
  await expect(small(page)).toContainText('12 of 12');
  await expect(small(page)).not.toContainText('Next in');
});

test('beside the big video: the list is in sight, a click plays, a drag changes what comes next', async ({ page }) => {
  await page.goto(S);
  await row(page, 'E03.1080p.WEB.mp4').dblclick();
  const v = page.locator('.viewer');
  const items = v.getByRole('listitem');
  const names = async () => (await items.locator('.nm').allTextContents()).map((n) => n.match(/E(\d\d)/)![1]).slice(0, 5);
  await expect(items).toHaveCount(12);
  await expect(v.locator('[aria-current]')).toContainText('S01E03');
  // Steps go through the list, not through the subtitles between the episodes.
  await expect(v.locator('.nav')).toContainText('3 of 12');
  await v.locator('.nav').getByRole('button', { name: 'Next' }).click();
  await expect(v.locator('.title')).toContainText('E04.1080p.WEB.mp4');
  await items.nth(0).getByRole('button', { name: /^Night/ }).click();
  await expect(v.locator('.title')).toContainText('E01.1080p.WEB.mp4');

  // Episode 5 right after episode 1.
  const from = (await items.nth(4).boundingBox())!, to = (await items.nth(1).boundingBox())!;
  await page.mouse.move(from.x + 150, from.y + 30);
  await page.mouse.down();
  await page.mouse.move(from.x + 150, from.y, { steps: 4 });
  await page.mouse.move(to.x + 150, to.y + 25, { steps: 8 });
  await page.mouse.up();
  await expect.poll(names).toEqual(['01', '05', '02', '03', '04']);
  await expect(v.locator('.title'), 'a drag is not a click').toContainText('E01');
  // Escape puts it back, and the viewer stays.
  await page.mouse.move(from.x + 150, from.y + 30);
  await page.mouse.down();
  await page.mouse.move(from.x + 150, from.y - 100, { steps: 5 });
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect.poll(names).toEqual(['01', '05', '02', '03', '04']);
  // The keyboard does the same, and keeps the row.
  await items.nth(2).getByRole('button', { name: /^Night/ }).focus();
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(names).toEqual(['01', '05', '03', '02', '04']);
  await page.keyboard.press('ArrowUp');
  await expect(items.nth(2).getByRole('button', { name: /^Night/ })).toBeFocused();

  await items.nth(3).getByRole('button', { name: /off the list/ }).click();
  await expect(items).toHaveCount(11);
  await v.locator('video').evaluate((x: HTMLVideoElement) => { x.currentTime = x.duration - 0.2; void x.play(); });
  await expect(v.locator('.next')).toContainText('S01E05');
  await page.keyboard.press('n');
  await expect(v.locator('.title')).toContainText('E05');
  // The order comes along to the corner and back.
  await page.keyboard.press('i');
  await expect(small(page)).toContainText('2 of 11');
  await small(page).getByRole('button', { name: 'Make big' }).click();
  await expect.poll(names).toEqual(['01', '05', '03', '04', '06']);
  // Hidden stays hidden.
  await v.locator('.nav').getByRole('button', { name: /show or hide the list/ }).click();
  await expect(items).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(v).toHaveCount(0);
  await row(page, 'E03.1080p.WEB.mp4').dblclick();
  await expect(v.getByRole('button', { name: 'Playing list' })).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('l');
  await expect.poll(names, 'closing ended that order').toEqual(['01', '02', '03', '04', '05']);
});

test('the list is there with reduced motion too, when the viewer goes away at once', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto(S);
  await row(page, 'E03.1080p.WEB.mp4').dblclick();
  await page.locator('.viewer .tools').getByRole('button', { name: 'Make small' }).click();
  await expect(page.locator('.viewer')).toHaveCount(0);
  await expect(small(page)).toContainText('3 of 12');
});

test.describe('phone', () => {
  test.use({ viewport: { width: 375, height: 760 }, hasTouch: true, isMobile: true });
  test('a slim bar; the list opens on a tap', async ({ page }) => {
    await page.goto(S);
    await row(page, 'E03.1080p.WEB.mp4').tap();
    await page.locator('.viewer .tools').getByRole('button', { name: 'Make small' }).tap();
    const box = (await small(page).boundingBox())!;
    expect(box.height).toBeLessThan(110);
    expect(box.x + box.width).toBeLessThanOrEqual(375);
    await small(page).getByRole('button', { name: 'Playing list' }).tap();
    await expect(small(page).getByRole('switch')).toBeVisible();
    await expect(small(page).getByRole('button', { name: 'Next track' })).toBeVisible();
    await small(page).locator('video').tap();
    await expect(page.locator('.viewer .title')).toContainText('E03');
    // Upright, the list is under the video. A finger on the handle drags; anywhere else it scrolls.
    const items = page.locator('.viewer').getByRole('listitem');
    const pic = (await page.locator('.viewer video').boundingBox())!;
    expect((await page.locator('.viewer aside').boundingBox())!.y).toBeGreaterThanOrEqual(pic.y + pic.height - 1);
    const cdp = await page.context().newCDPSession(page);
    const finger = async (x: number, y: number, by: number) => {
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
      for (let i = 1; i <= 8; i++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y + (by * i) / 8 }] });
      await page.waitForTimeout(50);
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    };
    const first = (await items.nth(0).locator('.grip').boundingBox())!;
    await finger(first.x + 12, first.y + 20, first.height + 4);
    await expect(items.nth(1)).toContainText('S01E01');
    await expect(items.nth(0)).toContainText('S01E02');
    const text = (await items.nth(2).boundingBox())!;
    await finger(text.x + 200, text.y + 20, -120);
    await expect.poll(() => page.locator('.viewer aside ul').evaluate((u) => u.scrollTop)).toBeGreaterThan(20);
    await expect(items.nth(2)).toContainText('S01E03');
  });
});
