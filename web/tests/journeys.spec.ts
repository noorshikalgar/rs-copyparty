// User journeys (PRD §4). Each test is one thing a person does, done the way they do it:
// real clicks and keys, checked by what they would see.
import { existsSync } from 'node:fs';
import { test, expect, type Page } from '@playwright/test';

const rows = (p: Page) => p.locator('.rows .row');
const names = (p: Page) => p.locator('.rows .row .name').allTextContents();
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`) }) });
const cursorName = (p: Page) => p.locator('.rows .row.cur .name').textContent();
const status = (p: Page) => p.locator('footer.status');

test.beforeEach(async ({ page }) => {
  // Fresh preferences per test, but keep them across reloads inside the test.
  await page.addInitScript(() => {
    if (!sessionStorage.getItem('rcp.test')) {
      localStorage.clear();
      sessionStorage.setItem('rcp.test', '1');
    }
  });
});

test('J1 owner opens the root and sees the folder, without dotfiles', async ({ page }) => {
  await page.goto('/');
  await expect(rows(page)).toHaveCount(11);
  const n = await names(page);
  expect(n.slice(0, 6)).toEqual(['Deep', 'Empty', 'Music', 'Photos', 'Projects', 'Videos']);
  expect(n).not.toContain('.env');
  await expect(page).toHaveTitle('demo | rs-copyparty');
  // The tab shows the logo.
  const icon = await page.request.get(await page.locator('link[rel=icon]').evaluate((l: HTMLLinkElement) => l.href));
  expect([icon.status(), icon.headers()['content-type']]).toEqual([200, 'image/svg+xml']);
  await expect(page.locator('.rail')).toContainText('free');
  await expect(status(page)).toContainText('11 items');
  await expect(status(page)).toContainText('Read-only');
});

test('J2 guest browses with mouse, keyboard, breadcrumbs and the browser back button', async ({ page }) => {
  await page.goto('/');
  await row(page, 'Photos').dblclick();
  await expect(page).toHaveURL('/Photos/');
  await expect(rows(page)).toHaveCount(8);

  // Breadcrumb back to the root puts the cursor on the folder we came from.
  await page.locator('.crumbs button', { hasText: 'demo' }).click();
  await expect(page).toHaveURL('/');
  expect(await cursorName(page)).toBe('Photos');

  // Keyboard: down to Projects, Enter, Enter into rs-copyparty, Backspace twice.
  await page.keyboard.press('ArrowDown');
  expect(await cursorName(page)).toBe('Projects');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/Projects/');
  await expect(rows(page)).toHaveCount(1); // wait to see the list, like a person does
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/Projects/rs-copyparty/');
  await page.keyboard.press('Backspace');
  await expect(page).toHaveURL('/Projects/');
  expect(await cursorName(page)).toBe('rs-copyparty');

  // Browser back/forward work like any website.
  await page.goBack();
  await expect(page).toHaveURL('/Projects/rs-copyparty/');
  await expect(rows(page)).toHaveCount(2);
  await page.goBack();
  await page.goBack();
  await expect(page).toHaveURL('/');
});

test('J2 deep links open directly, and long paths collapse in the middle', async ({ page }) => {
  await page.goto('/Deep/one/two/three/four/five/');
  await expect(rows(page)).toHaveCount(1);
  const crumbs = page.locator('.crumbs');
  await expect(crumbs).toContainText('four');
  await expect(crumbs).not.toContainText('two');
  await page.getByRole('button', { name: /folders in between/ }).click();
  await page.getByRole('menuitem', { name: 'two' }).click();
  await expect(page).toHaveURL('/Deep/one/two/');
});

test('J2 preview: open an image, step with arrows, close with Esc, focus comes back', async ({ page }) => {
  await page.goto('/Photos/');
  await row(page, 'cat-on-sofa.jpg').click();
  await page.keyboard.press('Space');
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('cat-on-sofa.jpg');
  await expect(dlg.locator('img')).toBeVisible();
  await expect(dlg).toContainText('1 of 6');
  await page.keyboard.press('ArrowRight');
  await expect(dlg).toContainText('2 of 6');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  await expect(dlg).toContainText('6 of 6');
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
  await expect(page.locator('.rows')).toBeFocused();
  // The cursor followed the preview.
  expect(await cursorName(page)).toBe('sunset-goa.jpg');
});

const SAMPLES = '/Deep/samples/';
const openSample = async (p: Page, name: string) => {
  await row(p, name).dblclick();
  await expect(p.locator('.viewer .title')).toContainText(name);
  return p.locator('.viewer');
};
const closed = (p: Page) => expect(p.locator('.viewer')).toHaveCount(0);

test('viewer: fills the whole window; Back closes it and stays in the folder', async ({ page }) => {
  await page.goto('/');
  await row(page, 'Deep').dblclick();
  await row(page, 'samples').dblclick();
  const v = await openSample(page, 'main.rs');
  await expect.poll(() => v.evaluate((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })).toEqual([0, 0, 1280, 800]);
  await page.goBack();
  await closed(page);
  await expect(page).toHaveURL(SAMPLES);
  // Closing by key leaves no extra step in the history either.
  await openSample(page, 'main.rs');
  await page.keyboard.press('Escape');
  await closed(page);
  await expect.poll(() => page.evaluate(() => history.state)).toBeNull();
  await page.goBack();
  await expect(page).toHaveURL('/Deep/');
});

test('viewer: long text comes in parts, code has line numbers and colours', async ({ page }) => {
  await page.goto(SAMPLES);
  const v = await openSample(page, 'server.log');
  await expect(v).toContainText('Showing the first 1.0 MB of 3.2 MB');
  const before = await v.locator('.ln').count();
  await v.getByRole('button', { name: 'Show more' }).click();
  await expect.poll(() => v.locator('.ln').count()).toBeGreaterThan(before * 2);
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'main.rs');
  await expect(v.locator('.ln')).toHaveCount(8);
  await expect(v.locator('.hljs-keyword').first()).toHaveText('fn');
  // A comment over two lines keeps its colour on both.
  await expect(v.locator('.ln').nth(1).locator('.hljs-comment')).toContainText('over two lines');
});

test('viewer: pictures zoom at the mouse and never leave the window', async ({ page }) => {
  await page.goto(SAMPLES);
  const v = await openSample(page, 'huge.jpg');
  const pct = v.locator('.pct');
  await expect(pct).toHaveText('19 %');
  await page.keyboard.press('1');
  await expect(pct).toHaveText('100 %');
  await page.mouse.move(300, 300);
  await page.mouse.down();
  await page.mouse.move(1200, 700, { steps: 4 });
  await page.mouse.up();
  await page.mouse.move(100, 200);
  for (let i = 0; i < 12; i++) await page.mouse.wheel(0, 200);
  await expect(pct).toHaveText('19 %');
  await page.mouse.dblclick(640, 400);
  await expect(pct).toHaveText('100 %');
  await page.keyboard.press('Escape');
  await closed(page);
  // A TIFF, which browsers can't show: the server sends a picture they can.
  await openSample(page, 'scan.tif');
  await expect.poll(() => v.locator('.pic img').last().evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(1600);
});

test('viewer: video plays in its player, with keys and the subtitles next to it', async ({ page }) => {
  await page.goto(SAMPLES);
  const v = await openSample(page, 'walk.mp4');
  const video = v.locator('video');
  const paused = () => video.evaluate((x: HTMLVideoElement) => x.paused);
  await expect.poll(() => video.evaluate((x: HTMLVideoElement) => x.currentTime)).toBeGreaterThan(0.1);
  await page.keyboard.press('Space');
  await expect.poll(paused).toBe(true);
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => video.evaluate((x: HTMLVideoElement) => x.currentTime)).toBeGreaterThan(5);
  expect(await video.evaluate((x: HTMLVideoElement) => [...x.textTracks].map((t) => t.label))).toEqual(['English']);
  // The video before it, not the subtitle file in between.
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(v.locator('.title')).toContainText('quiet.mp4');
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'old-camera.avi');
  await expect(v).toContainText('This video can’t play in the browser');
  await expect(v.getByRole('button', { name: 'Download' }).last()).toBeVisible();
});

test('viewer: PDF shows pages, finds words and jumps to a page', async ({ page }) => {
  await page.goto(SAMPLES);
  const v = await openSample(page, 'manual.pdf');
  await expect(v.locator('.textLayer').first()).toContainText('Boiler manual, part 1');
  await page.keyboard.press('Control+f');
  await page.keyboard.type('part 7');
  await expect(v.locator('.find')).toContainText('1 of 1');
  await expect(v.getByLabel('Page number')).toHaveValue('7');
  await page.keyboard.type('zzz');
  await expect(v.locator('.find')).toContainText('Not found');
  // Escape closes the search first, then the file.
  await page.keyboard.press('Escape');
  await expect(v.locator('.find')).toHaveCount(0);
  await v.getByLabel('Page number').fill('12');
  await page.keyboard.press('Enter');
  await expect(v.locator('.page[data-page-number="12"] .textLayer')).toContainText('part 12');
  await page.keyboard.press('Escape');
  await closed(page);
  // A locked one asks, and says when the password is wrong.
  await openSample(page, 'payslip.pdf');
  await expect(v.getByLabel('Password of this PDF')).toBeFocused();
  await page.keyboard.type('nope');
  await page.keyboard.press('Enter');
  await expect(v.getByRole('alert')).toHaveText('That password isn’t right.');
  await v.getByLabel('Password of this PDF').fill('open-demo');
  await page.keyboard.press('Enter');
  await expect(v.locator('.textLayer')).toContainText('Payslip December');
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'broken.pdf');
  await expect(v).toContainText('The file is damaged, or it isn’t really a PDF.');
});

test('viewer: Markdown, tables, Word and plain files show as they are meant, and nothing inside them runs', async ({ page }) => {
  await page.goto(SAMPLES);
  const out: string[] = [];
  page.on('request', (r) => new URL(r.url()).hostname !== '127.0.0.1' && !/^(blob|data):/.test(r.url()) && out.push(r.url()));
  const v = page.locator('.viewer');
  const see = async (name: string, look: () => Promise<void>) => {
    await openSample(page, name);
    await look();
    await page.keyboard.press('Escape');
    await closed(page);
  };
  await see('trip.md', async () => {
    await expect(v.locator('h1')).toHaveText('Trip to Goa');
    await expect(v.getByRole('link', { name: 'packing list' })).toHaveAttribute('href', '/Deep/samples/packing.txt');
    await expect(v.locator('article img')).toHaveCount(1);
    await page.keyboard.press('s');
    await expect(v.locator('pre')).toContainText('# Trip to Goa');
  });
  await see('spending.csv', async () => {
    await expect(v.locator('tbody tr').first()).toContainText('Fresh, Fruit & Co');
    await expect(v.locator('tbody tr').nth(1)).toContainText('said "warm" bread');
  });
  await see('agreement.docx', async () => expect(v.locator('section.docx')).toContainText('Rent agreement'));
  await see('page.html', async () => expect(v.locator('pre')).toContainText('<script>'));
  await see('badge.svg', async () => expect(v.locator('.pic img')).toBeVisible());
  await see('old-windows.txt', async () => expect(v.locator('pre')).toContainText('Café menu'));
  await see('wide.txt', async () => expect(v.locator('pre')).toContainText('Grüße'));
  await see('LICENSE', async () => expect(v.locator('pre')).toContainText('MIT License'));
  await see('empty.txt', async () => expect(v).toContainText('This file is empty.'));
  await see('firmware.bin', async () => expect(v).toContainText('No preview for this kind of file'));
  await see('broken.jpg', async () => expect(v).toContainText('This image can’t be shown'));
  expect(await page.evaluate(() => (window as unknown as { pwned?: number }).pwned)).toBeUndefined();
  expect(out).toEqual([]);
});

test('viewer: looks inside a zip without unpacking it', async ({ page }) => {
  await page.goto(SAMPLES);
  const v = await openSample(page, 'holiday.zip');
  const inside = (n: string) => v.locator('.zr', { hasText: n });
  await expect(v).toContainText('9 files');
  // A name that tries to climb out of the zip is only a name.
  await expect(inside('escape.txt')).toBeVisible();
  await inside('Photos').click();
  await inside('2026').click();
  await inside('notes.md').click();
  await expect(v.locator('h1')).toHaveText('Inside');
  const dl = page.waitForEvent('download');
  await v.getByRole('button', { name: 'Save this file' }).click();
  expect((await dl).suggestedFilename()).toBe('notes.md');
  // Escape: back to the list, one folder up, another, then out.
  await page.keyboard.press('Escape');
  await expect(inside('notes.md')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(inside('2026')).toBeFocused();
  await page.keyboard.press('Escape');
  await inside('docs').click();
  await inside('manual.pdf').click();
  await expect(v.locator('.textLayer')).toContainText('Small manual');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'locked.zip');
  await inside('secret.txt').click();
  await expect(v).toContainText('This file is locked with a password.');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'many.zip');
  await expect(v).toContainText('70,000 files');
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'broken.zip');
  await expect(v).toContainText('This zip is damaged or not complete.');
  await page.keyboard.press('Escape');
  await closed(page);
  await openSample(page, 'nothing.zip');
  await expect(v).toContainText('This zip is empty');
});

test('viewer on a phone: nothing is cut off, the buttons are big enough', async ({ browser }) => {
  const c = await browser.newContext({ viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true });
  const page = await c.newPage();
  await page.goto(SAMPLES);
  for (const f of ['manual.pdf', 'huge.jpg', 'holiday.zip', 'main.rs']) {
    const v = await openSample(page, f);
    if (f === 'manual.pdf') await expect(v.getByLabel('Page number')).toBeVisible();
    // Polled: it grows into place for a moment.
    const bad = () => v.evaluate((e) =>
      [...e.querySelectorAll('button.btn')].filter((b) => (b as HTMLElement).offsetParent).map((b) => [b.getAttribute('aria-label') ?? b.textContent, b.getBoundingClientRect()] as const)
        .filter(([, r]) => r.left < 0 || r.right > innerWidth || innerWidth > 390 || r.bottom > innerHeight || r.width < 40 || r.height < 44).map(([n]) => n));
    await expect.poll(bad, f).toEqual([]);
    await v.getByRole('button', { name: 'Close' }).tap();
    await closed(page);
  }
  await c.close();
});

test('J2 download a file by key, by row button and from the menu', async ({ page }) => {
  await page.goto('/');
  await row(page, 'notes.md').click();
  let dl = page.waitForEvent('download');
  await page.keyboard.press('d');
  expect((await dl).suggestedFilename()).toBe('notes.md');

  await row(page, 'setup.sh').hover();
  dl = page.waitForEvent('download');
  await row(page, 'setup.sh').getByRole('button', { name: 'Download setup.sh' }).click();
  expect((await dl).suggestedFilename()).toBe('setup.sh');

  await row(page, 'invoice-dec.pdf').click({ button: 'right' });
  dl = page.waitForEvent('download');
  await page.getByRole('menuitem', { name: 'Download' }).click();
  expect((await dl).suggestedFilename()).toBe('invoice-dec.pdf');
});

test('J11 keyboard selection: shift-range, ctrl+a, Esc; status follows', async ({ page }) => {
  await page.goto('/Photos/');
  await page.locator('.rows').focus();
  await page.keyboard.press('ArrowDown'); // 2026
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.locator('.rows .row.sel')).toHaveCount(3);
  await expect(status(page)).toContainText('3 selected');
  await page.keyboard.press('Control+a');
  await expect(page.locator('.rows .row.sel')).toHaveCount(8);
  await page.keyboard.press('Escape');
  await expect(page.locator('.rows .row.sel')).toHaveCount(0);
  // Focus rings show only for keyboard users.
  await expect(page.locator('body')).toHaveClass(/kb/);
  await page.mouse.click(700, 500);
  await expect(page.locator('body')).not.toHaveClass(/kb/);
});

test('J11 grid view: arrows move in two dimensions, G toggles, choice survives reload', async ({ page }) => {
  await page.goto('/Photos/');
  await page.locator('.rows').focus();
  await page.keyboard.press('g');
  await expect(page.locator('.rows.grid .tile')).toHaveCount(8);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('.tile.cur .name')).toHaveText('cat-on-sofa.jpg');
  await page.reload();
  await expect(page.locator('.rows.grid .tile')).toHaveCount(8);
  await page.keyboard.press('g');
  await expect(rows(page)).toHaveCount(8);
});

test('sorting by size, then reversing, keeps folders first and survives reload', async ({ page }) => {
  await page.goto('/');
  await page.locator('.cols button', { hasText: 'Size' }).click();
  let n = await names(page);
  expect(n.slice(0, 6)).toEqual(['Deep', 'Empty', 'Music', 'Photos', 'Projects', 'Videos']);
  expect(n[6]).toBe('big-log.txt'); // largest first
  await page.locator('.cols button', { hasText: 'Size' }).click();
  n = await names(page);
  expect(n[6]).toBe('setup.sh'); // smallest first
  await page.reload();
  n = await names(page);
  expect(n[6]).toBe('setup.sh');
});

test('context menu: mouse vs keyboard, disabled items explain why, Esc closes', async ({ page }) => {
  await page.goto('/');
  await row(page, 'notes.md').click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  await expect(menu.locator('.mi.on')).toHaveCount(0); // mouse-opened: nothing highlighted
  await expect(menu.getByRole('menuitem', { name: /Rename/ })).toBeDisabled();
  await expect(menu).toContainText('demo is read-only');
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);

  await page.keyboard.press('Shift+F10');
  await expect(menu.locator('.mi.on')).toHaveText(/Preview/); // keyboard-opened: first item ready
  await page.keyboard.press('ArrowDown');
  await expect(menu.locator('.mi.on')).toHaveText(/Download/);
  await page.keyboard.press('Escape');
  await expect(page.locator('.rows')).toBeFocused();
});

test('tooltips: wait first, then flow instantly; read-only buttons say why', async ({ page }) => {
  await page.goto('/');
  // Closed tooltips are aria-hidden, so find it by class, not by role.
  const tip = page.locator('.tip');
  await page.getByRole('button', { name: 'Upload' }).hover();
  await page.waitForTimeout(200);
  await expect(tip).not.toHaveClass(/open/);
  await expect(tip).toHaveClass(/open/, { timeout: 1500 });
  await expect(tip).toContainText('demo is read-only for visitors');
  // Moving to the neighbour shows its tooltip without the wait.
  await page.getByRole('button', { name: 'New folder' }).hover();
  await page.waitForTimeout(60);
  await expect(tip).toHaveClass(/open/);
  await expect(tip).toContainText('read-only');
  // A key press hides it.
  await page.keyboard.press('Shift');
  await expect(tip).not.toHaveClass(/open/);
});

test('read-only volume: upload key, delete key and a file drop all explain instead of failing silently', async ({ page }) => {
  await page.goto('/');
  await page.locator('.rows').focus();
  await page.keyboard.press('u');
  await expect(page.locator('.toasts')).toContainText('nothing can be uploaded here');
  await page.keyboard.press('Delete');
  await expect(page.locator('.toasts')).toContainText('nothing was deleted');
  // Drag a file over the window.
  const dt = await page.evaluateHandle(() => {
    const d = new DataTransfer();
    d.items.add(new File(['x'], 'x.txt'));
    return d;
  });
  await page.dispatchEvent('body', 'dragenter', { dataTransfer: dt });
  await expect(page.locator('.drop')).toContainText('demo is read-only');
  await page.dispatchEvent('body', 'drop', { dataTransfer: dt });
  await expect(page.locator('.drop')).toHaveCount(0);
});

test('palette: Ctrl K finds a folder seen before and jumps to it; actions run', async ({ page }) => {
  await page.goto('/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('Control+k');
  const input = page.getByRole('combobox', { name: 'Search' });
  await expect(input).toBeFocused();
  await input.fill('vid');
  await expect(page.locator('.palette .mi.on')).toContainText('Videos');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/Videos/');
  await page.keyboard.press('/');
  await page.getByRole('combobox', { name: 'Search' }).fill('zzzz');
  await expect(page.locator('.palette')).toContainText('Nothing matches');
  await page.getByRole('combobox', { name: 'Search' }).fill('grid');
  await page.keyboard.press('Enter');
  await expect(page.locator('.rows.grid')).toBeVisible();
});

test('J10 audio keeps playing while browsing other folders', async ({ page }) => {
  await page.goto('/Music/');
  await row(page, '02 - Rain on Tin.mp3').dblclick();
  const player = page.getByRole('region', { name: 'Audio player' });
  await expect(player).toContainText('02 - Rain on Tin');
  await page.keyboard.press('Backspace');
  await expect(page).toHaveURL('/');
  await expect(player).toContainText('02 - Rain on Tin');
  await expect.poll(() => player.locator('audio').evaluate((a: HTMLAudioElement) => a.currentTime), { timeout: 5000 }).toBeGreaterThan(0);
  await expect(player).toContainText('2 of 3');
  await player.getByRole('button', { name: 'Next track' }).click();
  await expect(player).toContainText('03 - Night Train');
  // The position bar is a keyboard slider.
  const bar = player.getByRole('slider', { name: 'Position' });
  await expect(bar).toHaveAttribute('aria-valuetext', /of/);
  // Previous right at the start goes back a track; later it would restart.
  await player.getByRole('button', { name: 'Previous track' }).click();
  await expect(player).toContainText('02 - Rain on Tin');
  await player.getByRole('button', { name: 'Stop and close' }).click();
  await expect(player).toHaveCount(0);
});

test('missing folder: a clear message and a way back', async ({ page }) => {
  const res = await page.goto('/Photos/nope/');
  expect(res?.status()).toBe(404);
  await expect(page.locator('.empty')).toContainText('This folder doesn’t exist');
  await page.getByRole('button', { name: 'Go to Photos' }).click();
  await expect(page).toHaveURL('/Photos/');
  await expect(rows(page)).toHaveCount(8);
});

test('empty folder says so and offers the way back', async ({ page }) => {
  await page.goto('/Empty/');
  await expect(page.locator('.empty')).toContainText('This folder is empty');
  await expect(page.locator('.cols')).toHaveCount(0);
  await page.getByRole('button', { name: 'Back to demo' }).click();
  await expect(page).toHaveURL('/');
});

test('server goes away: the list stays, a banner says so, retry recovers', async ({ page }) => {
  await page.goto('/Photos/');
  await expect(rows(page)).toHaveCount(8);
  await page.route('**/api/ls**', (r) => r.abort('connectionrefused'));
  await page.locator('.rows').focus();
  await page.keyboard.press('r');
  await expect(page.locator('.banner')).toContainText('Can’t reach the server');
  await expect(rows(page)).toHaveCount(8);
  await expect(status(page)).toContainText('Offline');
  await page.unroute('**/api/ls**');
  await page.locator('.banner').getByRole('button', { name: 'Try again' }).click();
  await expect(page.locator('.banner')).toHaveCount(0);
});

test('copy link gives the full URL of the file', async ({ page }) => {
  await page.goto('/Photos/');
  await row(page, 'sunset-goa.jpg').click();
  await page.keyboard.press('Control+c');
  await expect(page.locator('.toasts')).toContainText('Link copied');
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  expect(clip).toBe(new URL('/Photos/sunset-goa.jpg', page.url()).href);
});

test('keys pressed while a folder is still loading never act on the old list', async ({ page }) => {
  await page.goto('/');
  await page.route('**/api/ls?path=Projects', async (r) => {
    await new Promise((f) => setTimeout(f, 600));
    await r.continue();
  });
  await row(page, 'Projects').click();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter'); // would open root's "Projects" row again, or a wrong item
  await page.keyboard.press('Delete');
  await expect(page).toHaveURL('/Projects/');
  await expect(rows(page)).toHaveCount(1);
  await expect(page.locator('.toast')).toHaveCount(0);
  expect(await cursorName(page)).toBe('rs-copyparty');
});

// ---------- P3: accounts and access ----------

const dialog = (p: Page) => p.getByRole('dialog', { name: 'Sign in' });
async function signIn(page: Page, user: string, pw: string) {
  await page.getByRole('button', { name: 'Sign in' }).first().click();
  await dialog(page).getByLabel('Username').fill(user);
  await dialog(page).getByLabel('Password', { exact: true }).fill(pw);
  await dialog(page).getByLabel('Password', { exact: true }).press('Enter');
  await expect(dialog(page)).toBeHidden();
}

test('visitor opens a family link, signs in, sees it, then signs out', async ({ page }) => {
  await page.goto('/Family/');
  await expect(page.getByRole('heading', { name: 'Sign in to open this folder' })).toBeVisible();
  await expect(page.locator('.rail')).not.toContainText('Family');

  await page.locator('.empty').getByRole('button', { name: 'Sign in' }).click();
  await expect(dialog(page)).toContainText('Sign in to open Family.');
  await expect(dialog(page).getByLabel('Username')).toBeFocused();

  // Wrong password: the message is shown, the name stays, the password is cleared and focused.
  await dialog(page).getByLabel('Username').fill('sara');
  await dialog(page).getByLabel('Password', { exact: true }).fill('wrong');
  await dialog(page).getByRole('button', { name: 'Sign in' }).click();
  await expect(dialog(page).getByRole('alert')).toContainText('Wrong username or password.');
  await expect(dialog(page).getByLabel('Username')).toHaveValue('sara');
  await expect(dialog(page).getByLabel('Password', { exact: true })).toHaveValue('');
  await expect(dialog(page).getByLabel('Password', { exact: true })).toBeFocused();

  await dialog(page).getByLabel('Password', { exact: true }).fill('sara-demo');
  await page.keyboard.press('Enter');
  await expect(dialog(page)).toBeHidden();
  await expect(page.locator('.toasts')).toContainText('Signed in as sara');
  expect(await names(page)).toEqual(['budget-2027.csv', 'eid-menu.md']);
  await expect(page.locator('.rail')).toContainText('Family');
  await expect(page.locator('.rail .who')).toContainText('sara');
  // The list has focus again, so the keyboard keeps working.
  await page.keyboard.press('ArrowDown');
  expect(await cursorName(page)).toBe('eid-menu.md');

  // A reload keeps the session.
  await page.reload();
  await expect(page.locator('.rail .who')).toContainText('sara');

  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.locator('.toasts')).toContainText('Signed out of sara');
  await expect(page.getByRole('heading', { name: 'Sign in to open this folder' })).toBeVisible();
  await expect(rows(page)).toHaveCount(0);
});

test('sign-in dialog: Esc closes and gives focus back; Tab stays inside', async ({ page }) => {
  await page.goto('/');
  await page.locator('.rail').getByRole('button', { name: 'Sign in' }).click();
  await expect(dialog(page).getByLabel('Username')).toBeFocused();
  for (let i = 0; i < 6; i++) await page.keyboard.press('Tab');
  const inside = await page.evaluate(() => !!document.activeElement?.closest('[role=dialog]'));
  expect(inside).toBe(true);
  await page.keyboard.press('Escape');
  await expect(dialog(page)).toBeHidden();
  await expect(page.locator('.rows')).toBeFocused();
  // An empty submit says what is missing instead of calling the server.
  await page.locator('.rail').getByRole('button', { name: 'Sign in' }).click();
  await page.keyboard.press('Enter');
  await expect(dialog(page).getByRole('alert')).toContainText('Enter your username.');
});

test('signed in without access: told plainly, with a way out', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'guest', 'guest-demo');
  await page.goto('/Family/');
  await expect(page.getByRole('heading', { name: 'Your account can’t open this folder' })).toBeVisible();
  await expect(page.locator('.empty')).toContainText('signed in as guest');
  await page.locator('.empty').getByRole('button', { name: 'Go to demo' }).click();
  await expect(page).toHaveURL('/');
});

test('owner reaches a private volume through a virtual folder', async ({ page }) => {
  await page.goto('/');
  expect(await names(page)).not.toContain('private');
  await signIn(page, 'noor', 'noor-demo');
  await expect(row(page, 'private')).toBeVisible();
  await expect(row(page, 'Family')).toContainText('Volume');
  await row(page, 'private').dblclick();
  await expect(page).toHaveURL('/private/');
  await expect(rows(page)).toHaveCount(1);
  expect(await names(page)).toEqual(['noor']);
  // Nothing to change in a folder that only holds volumes, and the reason says so.
  await page.keyboard.press('u');
  await expect(page.locator('.toasts')).toContainText('This folder only holds volumes');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/private/noor/');
  await expect(row(page, 'diary.md')).toBeVisible();
  expect(await names(page)).toEqual(['diary.md']);
  // The rail marks the volume you are in, by its configured name.
  await expect(page.locator('.rail [aria-current="true"]')).toContainText("Noor's files");
});

test('family member makes a folder: N, a name, Enter; bad names are explained while typing', async ({ page }) => {
  await page.goto('/Family/');
  await signIn(page, 'noor', 'noor-demo');
  await expect(status(page)).toContainText('View & upload');
  await page.locator('.rows').focus();
  await page.keyboard.press('n');
  const dlg = page.getByRole('dialog', { name: 'New folder' });
  await dlg.getByLabel('Name').fill('.secret');
  await expect(dlg.getByRole('alert')).toContainText('starting with a dot');
  await dlg.getByLabel('Name').fill('Eid 2027');
  await page.keyboard.press('Enter');
  await expect(dlg).toBeHidden();
  await expect(row(page, 'Eid 2027')).toBeVisible();
  expect(await cursorName(page)).toBe('Eid 2027');
  // Same name again: told plainly, dialog stays open.
  await page.keyboard.press('n');
  await dlg.getByLabel('Name').fill('Eid 2027');
  await page.keyboard.press('Enter');
  await expect(dlg.getByRole('alert')).toContainText('already here');
});

test('family member uploads with U and by dropping; a taken name is never overwritten', async ({ page }) => {
  await page.goto('/Family/');
  await signIn(page, 'noor', 'noor-demo');
  const big = Buffer.alloc(2_621_440, 7); // 3 chunks
  const chooser = page.waitForEvent('filechooser');
  await page.locator('.rows').focus();
  await page.keyboard.press('u');
  await (await chooser).setFiles([
    { name: 'eid-menu.md', mimeType: 'text/markdown', buffer: Buffer.from('# new menu') },
    { name: 'video.bin', mimeType: 'application/octet-stream', buffer: big },
  ]);
  const tray = page.getByRole('region', { name: 'Uploads' });
  await expect(tray).toContainText('2 files uploaded', { timeout: 15_000 });
  await expect(tray).toContainText('Saved as eid-menu (1).md');
  await expect(row(page, 'eid-menu (1).md')).toBeVisible();
  await expect(row(page, 'video.bin')).toContainText('2.6');
  const got = await page.request.get('/Family/eid-menu%20(1).md');
  expect(await got.text()).toBe('# new menu');

  // Drop a file from the desktop.
  await page.evaluate(() => {
    const dt = new DataTransfer();
    dt.items.add(new File(['dropped'], 'dropped.txt', { type: 'text/plain' }));
    for (const type of ['dragenter', 'dragover', 'drop']) document.querySelector('.sheet')!.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true }));
  });
  await expect(row(page, 'dropped.txt')).toBeVisible({ timeout: 10_000 });
  await tray.getByRole('button', { name: 'Close uploads' }).click();
  await expect(tray).toBeHidden();
});

test('owner renames (F2), moves (M), trashes (Del) and undoes (Ctrl Z); others are told why not', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'noor', 'noor-demo');
  await page.locator('.rows').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Delete');
  // Root: noor may upload but not delete, and is told exactly that.
  await expect(page.locator('.toasts')).toContainText('Your account can’t delete in demo');

  await page.goto('/private/noor/');
  await expect(row(page, 'diary.md')).toBeVisible();
  await page.locator('.rows').focus();
  // Rename: the name is selected without its extension, so typing replaces just that.
  await page.keyboard.press('F2');
  const dlg = page.getByRole('dialog', { name: 'Rename file' });
  await page.keyboard.type('journal');
  await page.keyboard.press('Enter');
  await expect(dlg).toBeHidden();
  await expect(row(page, 'journal.md')).toBeVisible();
  expect(await cursorName(page)).toBe('journal.md');

  // Make a folder, then move the file into it.
  await page.keyboard.press('n');
  await page.keyboard.type('Old');
  await page.keyboard.press('Enter');
  await expect(row(page, 'Old')).toBeVisible();
  await row(page, 'Old').dblclick(); // seen, so the move picker offers it
  await expect(page).toHaveURL('/private/noor/Old/');
  await page.keyboard.press('Backspace');
  await row(page, 'journal.md').click();
  await page.keyboard.press('m');
  const mv = page.getByRole('dialog', { name: 'Move to' });
  await mv.getByRole('combobox').fill('Old');
  await page.keyboard.press('Enter');
  await expect(mv).toBeHidden();
  await expect(page.locator('.toasts')).toContainText('Moved journal.md to Old');
  await expect(row(page, 'journal.md')).toHaveCount(0);

  // Trash and undo.
  await row(page, 'Old').click();
  await page.keyboard.press('Delete');
  await expect(page.locator('.toasts')).toContainText('Moved Old to trash');
  await expect(row(page, 'Old')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await expect(row(page, 'Old')).toBeVisible();
  await row(page, 'Old').dblclick();
  await expect(row(page, 'journal.md')).toBeVisible();
});

test('details panel follows the selection and previews images', async ({ page }) => {
  await page.goto('/Photos/');
  const panel = page.getByRole('complementary', { name: 'Details' });
  await row(page, 'sunset-goa.jpg').click();
  await expect(panel).toContainText('sunset-goa.jpg');
  await expect(panel).toContainText('Image · JPG');
  await expect(panel.locator('img')).toBeVisible();
  await page.keyboard.press('Control+a');
  await expect(panel).toContainText('items selected');
  await page.keyboard.press('i');
  await expect(panel).toBeHidden();
  await page.reload();
  await expect(panel).toBeHidden();
});

test('sidebar collapses to icons, shows storage on hover, and remembers it', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Collapse sidebar' }).click();
  await expect(page.locator('.rail.mini')).toBeVisible();
  await expect(page.locator('.rail')).not.toContainText('Volumes');
  await page.locator('.ring').hover();
  await expect(page.locator('.scard')).toContainText('free');
  await expect(page.locator('.scard')).toContainText('Disk size');
  await page.mouse.move(600, 300);
  await expect(page.locator('.scard')).toHaveCount(0);
  await page.reload();
  await expect(page.locator('.rail.mini')).toBeVisible();
  // "[" toggles it back from the keyboard.
  await page.locator('.rows').focus();
  await page.keyboard.press('[');
  await expect(page.locator('.rail')).toContainText('Volumes');
});

test('icon-only rail: tooltips open to the right of the icon, not under it', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Collapse sidebar' }).click();
  await expect(page.locator('.rail')).toHaveCSS('width', '56px'); // let the slide finish
  const icon = page.locator('.rail .nav-i').first();
  await icon.hover();
  const tip = page.locator('.tip');
  await expect(tip).toHaveClass(/open/, { timeout: 1500 });
  await expect(tip).toContainText('demo · Read-only');
  const a = (await icon.boundingBox())!;
  const b = (await tip.boundingBox())!;
  expect(b.x).toBeGreaterThanOrEqual(a.x + a.width);
  expect(Math.abs(b.y + b.height / 2 - (a.y + a.height / 2))).toBeLessThan(2);
});

test('islands layout: switch from the palette, floating panes, remembered', async ({ page }) => {
  await page.goto('/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.keyboard.type('islands');
  await page.keyboard.press('Enter');
  await expect(page.locator('.app.islands')).toBeVisible();
  await expect(page.locator('.sheet')).toHaveCSS('border-top-left-radius', '12px');
  await page.reload();
  await expect(page.locator('.app.islands')).toBeVisible();
});

test('sidebar: config sections, pin a folder (P), file it under a section, collapse it', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'noor', 'noor-demo');
  const rail = page.getByRole('complementary', { name: 'Volumes' });
  // "Family" section comes from the config and holds the Family volume and Noor's files.
  const fam = rail.locator('.sec', { hasText: /^Family$/ });
  await expect(fam).toBeVisible();
  await row(page, 'Photos').click();
  await page.keyboard.press('p');
  await expect(page.locator('.toasts')).toContainText('Pinned Photos to the sidebar');
  const pinned = rail.locator('.sec', { hasText: /^Pinned$/ });
  await expect(pinned).toBeVisible();
  const pinBtn = rail.locator('.nav-i', { hasText: 'Photos' });
  await pinBtn.click();
  await expect(page).toHaveURL('/Photos/');
  await expect(pinBtn).toHaveAttribute('aria-current', 'true');
  // File the pin under Family: the Pinned section disappears, Family shows it.
  await pinBtn.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Under Family' }).click();
  await expect(pinned).toHaveCount(0);
  // Collapse Family: its items hide, the choice survives a reload.
  await fam.click();
  await expect(pinBtn).toBeHidden();
  await page.reload();
  await expect(rail.locator('.sec', { hasText: /^Family$/ })).toHaveAttribute('aria-expanded', 'false');
  await expect(rail.locator('.nav-i', { hasText: 'Photos' })).toBeHidden();
  // Pins are per user: a visitor doesn't see noor's.
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(rail.locator('.nav-i', { hasText: 'Photos' })).toHaveCount(0);
});

test('download a folder or several items as one zip (D)', async ({ page }) => {
  await page.goto('/');
  await row(page, 'Photos').click();
  let dl = page.waitForEvent('download');
  await page.keyboard.press('d');
  let d = await dl;
  expect(d.suggestedFilename()).toBe('Photos.zip');
  const buf = await (await import('node:fs/promises')).readFile(await d.path());
  expect(buf.subarray(0, 4).toString('hex')).toBe('504b0304');
  expect(buf.length).toBeGreaterThan(100_000);

  await page.goto('/Photos/');
  await row(page, 'cat-on-sofa.jpg').click();
  await row(page, 'receipt-scan.png').click({ modifiers: ['Control'] });
  await expect(page.getByRole('complementary', { name: 'Details' })).toContainText('2 items selected');
  dl = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download zip' }).click();
  d = await dl;
  expect(d.suggestedFilename()).toBe('Photos.zip');
});

test('grid shows small server thumbnails, not whole photos', async ({ page }) => {
  await page.goto('/Photos/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('g');
  const img = page.locator('.tile', { hasText: 'sunset-goa.jpg' }).locator('img');
  await expect(img).toHaveAttribute('src', /\/api\/thumb\?path=Photos%2Fsunset-goa\.jpg&s=320/);
  await expect.poll(() => img.evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth)).toBe(320);
  // The details panel asks for the larger size.
  await page.locator('.tile', { hasText: 'sunset-goa.jpg' }).click();
  const hero = page.getByRole('complementary', { name: 'Details' }).locator('img');
  await expect.poll(() => hero.evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth)).toBe(640);
  await page.keyboard.press('g');
});

test('J8: owner shares a folder for 24 h with a password; a visitor opens it read-only; removing it ends it', async ({ page, browser }) => {
  await page.goto('/Family/');
  await signIn(page, 'noor', 'noor-demo');
  await expect(row(page, 'budget-2027.csv')).toBeVisible();
  // Share the folder on screen from the background menu.
  await page.locator('.rows').click({ button: 'right', position: { x: 300, y: 300 } });
  await page.getByRole('menuitem', { name: 'Share this folder…' }).click();
  const dlg = page.getByRole('dialog', { name: /Share Family/ });
  await expect(dlg.getByRole('radio', { name: '1 day' })).toHaveAttribute('aria-checked', 'true');
  await dlg.getByLabel(/Password/).fill('ab');
  await dlg.getByRole('button', { name: 'Create link' }).click();
  await expect(dlg).toContainText('at least 4 characters');
  await dlg.getByLabel(/Password/).fill('eid-2027');
  await dlg.getByRole('button', { name: 'Create link' }).click();
  const link = await page.getByLabel('Share link').inputValue();
  expect(link).toMatch(/\/s\/[\w-]+\/$/);
  await expect(page.getByRole('dialog')).toContainText('Expires in 24 h');
  await page.getByRole('button', { name: 'Done' }).click();

  // A visitor, in a separate browser.
  const v = await (await browser.newContext()).newPage();
  await v.goto(link);
  await expect(v.getByRole('heading', { name: 'Family is protected' })).toBeVisible();
  await v.getByRole('textbox', { name: 'Password' }).fill('wrong');
  await v.keyboard.press('Enter');
  await expect(v.getByRole('alert')).toContainText('isn’t right');
  await v.getByRole('textbox', { name: 'Password' }).fill('eid-2027');
  await v.keyboard.press('Enter');
  await expect(row(v, 'budget-2027.csv')).toBeVisible();
  await expect(v.getByText('Shared by noor')).toBeVisible();
  await expect(v.getByRole('complementary', { name: 'Volumes' })).toHaveCount(0);
  await expect(v.getByRole('button', { name: 'Upload' })).toHaveCount(0);
  await expect(v.getByRole('button', { name: 'Download all' })).toBeVisible();
  // The real path stays hidden; the file opens.
  expect(v.url()).not.toContain('Family');
  await row(v, 'budget-2027.csv').dblclick();
  await expect(v.getByRole('dialog')).toContainText('budget-2027.csv');
  await v.keyboard.press('Escape');
  await v.keyboard.press('Delete');
  await expect(v.locator('.toasts')).toContainText('read-only');

  // The owner removes it from "Your shared links"; the visitor's next visit says so.
  await page.getByRole('button', { name: 'Your shared links' }).click();
  const mine = page.getByRole('dialog', { name: 'Your shared links' });
  await mine.getByRole('button', { name: 'Remove link to Family' }).click();
  await mine.getByRole('button', { name: 'Confirm removing the link to Family' }).click();
  await expect(page.locator('.toasts')).toContainText('no longer opens');
  await v.reload();
  await expect(v.getByRole('heading', { name: 'This link doesn’t work' })).toBeVisible();
});

test('search finds files in every volume you can read, and jumps to them', async ({ page }) => {
  await page.goto('/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('Control+k');
  const pal = page.getByRole('dialog', { name: 'Search and actions' });
  await page.keyboard.type('eid-din');
  const hit = pal.getByRole('option', { name: /eid-dinner-01\.jpg/ });
  await expect(hit).toContainText('/Photos/2026');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/Photos/2026/');
  await expect.poll(() => cursorName(page)).toBe('eid-dinner-01.jpg');

  // A visitor can't find what's in the family volume; noor can.
  await page.keyboard.press('Control+k');
  await page.keyboard.type('budget-2027');
  await expect(pal).toContainText('Nothing matches');
  await page.keyboard.press('Escape');
  await signIn(page, 'noor', 'noor-demo');
  await page.keyboard.press('Control+k');
  await page.keyboard.type('budget-2027');
  await expect(pal.getByRole('option', { name: /budget-2027\.csv/ })).toContainText('/Family');
});

test('dropping a folder uploads it with its subfolders; dotfiles stay behind', async ({ page }) => {
  await page.goto('/Family/');
  await signIn(page, 'noor', 'noor-demo');
  await expect(row(page, 'budget-2027.csv')).toBeVisible();
  // A browser-shaped folder drop: FileSystemEntry objects, read in batches.
  await page.evaluate(() => {
    const file = (name: string, text: string) => ({ name, isFile: true, isDirectory: false, file: (ok: (f: File) => void) => ok(new File([text], name)) });
    const dir = (name: string, kids: unknown[]) => ({
      name, isFile: false, isDirectory: true,
      createReader: () => { let done = false; return { readEntries: (ok: (x: unknown[]) => void) => { ok(done ? [] : kids); done = true; } }; },
    });
    const tree = dir('Trip', [file('plan.txt', 'day one: beach'), file('.DS_Store', 'junk'), dir('Day 1', [file('notes.txt', 'sunny')]), dir('Empty', [])]);
    const ev = new Event('drop', { bubbles: true, cancelable: true });
    Object.defineProperty(ev, 'dataTransfer', { value: { types: ['Files'], items: [{ kind: 'file', webkitGetAsEntry: () => tree }], files: [] } });
    window.dispatchEvent(ev);
  });
  await expect(row(page, 'Trip')).toBeVisible();
  await row(page, 'Trip').dblclick();
  await expect(row(page, 'plan.txt')).toBeVisible();
  await expect(row(page, 'Day 1')).toBeVisible();
  await expect(row(page, 'Empty')).toBeVisible();
  await expect(row(page, '.DS_Store')).toHaveCount(0);
  await row(page, 'Day 1').dblclick();
  await expect(row(page, 'notes.txt')).toBeVisible();
});

test('J9: "Connect as a drive" shows the WebDAV address and steps per system', async ({ page }) => {
  await page.goto('/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.keyboard.type('drive');
  await page.keyboard.press('Enter');
  const dlg = page.getByRole('dialog', { name: 'Connect as a drive' });
  await expect(dlg.getByLabel('Drive address')).toHaveValue(/\/dav\/$/);
  await dlg.getByRole('tab', { name: 'macOS' }).click();
  await expect(dlg).toContainText('Connect to Server');
  await dlg.getByRole('tab', { name: 'Windows' }).click();
  await expect(dlg).toContainText('Map network drive');
  await expect(dlg).toContainText('https'); // the http warning on a server with accounts
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
});

test('P11 settings: pick a theme (built-in or from the themes folder), change the view, all remembered', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Settings' }).click();
  const dlg = page.getByRole('dialog', { name: 'Settings' });
  const themes = dlg.getByRole('radiogroup', { name: 'Theme' });
  await themes.getByRole('radio', { name: /^Light/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  // A user theme: its colours go on <html>, the logo follows it.
  await themes.getByRole('radio', { name: /Forest/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim())).toBe('#4ade80');
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--logo-b').trim())).toBe('#22c55e');
  // A built-in theme shows at once and is there from the first paint after a reload.
  await themes.getByRole('radio', { name: /Graphite/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'graphite');
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe('rgb(18, 19, 21)');
  // A theme with an unreadable colour says why.
  await themes.getByRole('radio', { name: /Dusk/ }).click();
  await expect(dlg.getByRole('list', { name: 'Issues in Dusk' })).toContainText('text3 on surface');
  await themes.getByRole('radio', { name: /Forest/ }).click();
  await dlg.getByRole('switch', { name: 'Grid view' }).click();
  await expect(dlg.getByRole('switch', { name: 'Grid view' })).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await page.reload();
  await expect(page.locator('.rows.grid')).toBeVisible();
  await expect.poll(() => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim())).toBe('#4ade80');
  // "," opens settings again; switch back so other tests see the default.
  await page.keyboard.press(',');
  await dlg.getByRole('radiogroup', { name: 'Theme' }).getByRole('radio', { name: /Black metal/ }).click();
  await dlg.getByRole('switch', { name: 'Grid view' }).click();
});

test('P11 admin sees every link on volumes they manage', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'noor', 'noor-demo');
  await page.keyboard.press(',');
  await page.getByRole('button', { name: 'All shared links on your volumes' }).click();
  await expect(page.getByRole('dialog', { name: 'All shared links' })).toBeVisible();
});

test('drag a folder onto the sidebar to pin it, drag pins to reorder, or move them from the menu', async ({ page }) => {
  await page.goto('/');
  await page.evaluate(() => localStorage.removeItem('rcp.pins.~'));
  await page.reload();
  const rail = page.getByRole('complementary', { name: 'Volumes' });
  await row(page, 'Music').dragTo(rail.locator('.sec').first());
  await expect(rail.getByRole('button', { name: 'Music', exact: true })).toBeVisible();
  await row(page, 'Photos').dragTo(rail.locator('[data-pin="Music"]'), { targetPosition: { x: 20, y: 4 } });
  await expect(rail.locator('[data-pin]')).toHaveText(['Photos', 'Music']);
  // Drag Photos below Music.
  await rail.locator('[data-pin="Photos"]').dragTo(rail.locator('[data-pin="Music"]'), { targetPosition: { x: 20, y: 28 } });
  await expect(rail.locator('[data-pin]')).toHaveText(['Music', 'Photos']);
  // Keyboard/menu way.
  await rail.locator('[data-pin="Photos"]').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Move up' }).click();
  await expect(rail.locator('[data-pin]')).toHaveText(['Photos', 'Music']);
  await page.reload();
  await expect(rail.locator('[data-pin]')).toHaveText(['Photos', 'Music']);
  await page.evaluate(() => localStorage.removeItem('rcp.pins.~'));
});
test('phone list keeps names readable', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/Photos/');
  const w = await page.locator('[role=row] .name').first().evaluate((e) => e.getBoundingClientRect().width);
  expect(w).toBeGreaterThan(180);

});

test('upload-only folder: kim can add files and folders, sees nothing inside', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'kim', 'kim-demo');
  await row(page, 'Inbox').dblclick();
  await expect(page.getByRole('heading', { name: 'You can add files here' })).toBeVisible();
  await expect(status(page)).toContainText('Upload only');
  await expect(page.locator('body')).not.toContainText('secret-plan');
  const pick = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Upload files' }).click();
  await (await pick).setFiles({ name: 'from-kim.txt', mimeType: 'text/plain', buffer: Buffer.from('hello') });
  await expect.poll(() => existsSync(`../data/e2e${process.env.SLOT ?? ''}/demo-inbox/from-kim.txt`)).toBe(true);
  await expect(page.getByRole('heading', { name: 'You can add files here' })).toBeVisible();
  await page.keyboard.press('n');
  await page.getByRole('dialog').getByRole('textbox').fill('Kim');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/Inbox\/Kim\/$/);
  await expect(page.getByRole('heading', { name: 'You can add files here' })).toBeVisible();
});

test('the access label promises only what is allowed', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'noor', 'noor-demo');
  const badge = status(page).locator('.st-ok');
  await expect(badge).toHaveText('View & upload');
  await expect(badge).toHaveAttribute('data-tip', /but not rename, move or delete/);
  await page.goto('/private/noor/');
  await expect(badge).toHaveText('Read & write');
});
