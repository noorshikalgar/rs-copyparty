// On a phone: fingers instead of a mouse, and no sidebar.
import { test, expect, type Page, type Locator } from '@playwright/test';

test.use({ viewport: { width: 375, height: 760 }, hasTouch: true, isMobile: true });

const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: name }) });

/** A finger that stays down for `ms`. */
async function press(page: Page, at: Locator, ms: number, slide = 0) {
  const b = (await at.boundingBox())!;
  const cdp = await page.context().newCDPSession(page);
  const p = { x: b.x + 80, y: b.y + b.height / 2 };
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [p] });
  for (let i = 1; i <= 5 && slide; i++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: p.x, y: p.y - (slide * i) / 5 }] });
  await page.waitForTimeout(ms);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await cdp.detach();
}

test('one tap opens a folder, one tap opens a file, Back closes it', async ({ page }) => {
  await page.goto('/');
  await row(page, 'Photos').tap();
  await expect(page).toHaveURL('/Photos/');
  await expect(page.locator('.where')).toContainText('Photos');
  await row(page, 'cat-on-sofa.jpg').tap();
  await expect(page.locator('.viewer .title')).toContainText('cat-on-sofa.jpg');
  await page.goBack();
  await expect(page.locator('.viewer')).toHaveCount(0);
  // Seen, not picked: the next tap opens again.
  await row(page, 'receipt-scan.png').tap();
  await expect(page.locator('.viewer .title')).toContainText('receipt-scan.png');
  await page.goBack();
  await expect(page.locator('.viewer')).toHaveCount(0);
  await page.getByRole('button', { name: 'Back to demo' }).tap();
  await expect(page).toHaveURL('/');
});

test('a long press picks; taps then add and remove; the bar acts on all of them', async ({ page }) => {
  await page.goto('/Photos/');
  await press(page, row(page, 'cat-on-sofa.jpg'), 650);
  const bar = page.locator('.status.pick');
  await expect(bar).toContainText('1 picked');
  await expect(page.locator('.viewer')).toHaveCount(0);
  await expect(page.locator('.menu')).toHaveCount(0);
  await row(page, 'sunset-goa.jpg').tap();
  await row(page, 'IMG_2041.jpg').tap();
  await expect(bar).toContainText('3 picked');
  await row(page, 'IMG_2041.jpg').tap();
  await expect(bar).toContainText('2 picked');
  await bar.getByRole('button', { name: 'Actions for picked files' }).tap();
  await expect(page.getByRole('menuitem', { name: 'Copy 2 links' })).toBeVisible();
  await page.keyboard.press('Escape');
  const down = page.waitForEvent('download');
  await bar.getByRole('button', { name: 'Download picked files' }).tap();
  expect((await down).suggestedFilename()).toMatch(/\.zip$/);
  await bar.getByRole('button', { name: 'Stop picking' }).tap();
  await expect(bar).toHaveCount(0);
  await row(page, 'cat-on-sofa.jpg').tap();
  await expect(page.locator('.viewer')).toBeVisible();
});

test('scrolling with the finger down neither opens nor picks', async ({ page }) => {
  await page.goto('/Videos/Night%20Train%20S01/');
  await press(page, page.locator('.rows .row').nth(8), 600, 220);
  expect(await page.locator('.rows').evaluate((e) => e.scrollTop)).toBeGreaterThan(50);
  await expect(page.locator('.pick')).toHaveCount(0);
  await expect(page.locator('.viewer')).toHaveCount(0);
});

test('the ⋯ button still gives the menu of one file, without opening it', async ({ page }) => {
  await page.goto('/Photos/');
  await row(page, 'cat-on-sofa.jpg').getByRole('button', { name: /More actions/ }).tap();
  await expect(page.getByRole('menuitem', { name: 'Copy link' })).toBeVisible();
  await expect(page.locator('.viewer')).toHaveCount(0);
});

test('the menu holds what the sidebar holds: settings, sign in, then volumes', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Menu', exact: true }).tap();
  await expect(page.getByRole('menuitem', { name: 'New folder' })).toBeDisabled();
  await page.getByRole('menuitem', { name: 'Sign in' }).tap();
  await page.getByLabel('Username').fill('sara');
  await page.getByLabel('Password', { exact: true }).fill('sara-demo');
  await page.keyboard.press('Enter');
  await expect(page.locator('.toast')).toContainText('Signed in');
  await page.getByRole('button', { name: 'Menu', exact: true }).tap();
  await page.getByRole('menuitem', { name: 'Family', exact: true }).tap();
  await expect(page).toHaveURL('/Family/');
});

test('it can be installed: the app card is complete, and a shared link has none', async ({ page }) => {
  await page.goto('/');
  const href = await page.locator('link[rel=manifest]').evaluate((l: HTMLLinkElement) => l.href);
  const res = await page.request.get(href);
  expect(res.headers()['content-type']).toBe('application/manifest+json');
  const m = await res.json();
  expect([m.display, m.start_url, m.scope]).toEqual(['standalone', '/', '/']);
  for (const i of m.icons) {
    const r = await page.request.get(new URL(i.src, href).href);
    expect([r.status(), r.headers()['content-type']]).toEqual([200, 'image/png']);
  }
  // The browser itself agrees that nothing is missing.
  const cdp = await page.context().newCDPSession(page);
  const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors');
  expect(installabilityErrors.filter((e) => e.errorId !== 'in-incognito')).toEqual([]);
  await page.goto('/s/nothing/');
  await expect(page.locator('link[rel=manifest]')).toHaveCount(0);
});
