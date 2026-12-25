// A folder with 20,000 files: the page holds only what is near the window, and everything still works.
import { test, expect, type Page } from '@playwright/test';

const N = 20_000;
const name = (i: number) => `IMG_${String(i).padStart(5, '0')}.jpg`;
const rows = (p: Page) => p.locator('.rows [data-i]');
const cur = (p: Page) => p.locator('.rows .cur .name');
const perms = { read: true, write: false, move: false, delete: false, admin: false, get: false };

test.beforeEach(async ({ page }) => {
  const entries = Array.from({ length: N }, (_, i) => ({ name: name(i), kind: 'file', size: 1000 + i, modified: 1.7e12 + i }));
  await page.route(/\/api\/ls\?path=Big$/, (r) => r.fulfill({ json: { path: 'Big', perms, entries } }));
  await page.route(/\/api\/thumb|\/Big\/IMG/, (r) => r.abort());
});

test('it opens fast, scrolls to the end, and the keyboard reaches everything', async ({ page }) => {
  await page.goto('/');
  await expect(rows(page).first()).toBeVisible();
  const t = Date.now();
  await page.evaluate(() => {
    history.pushState(null, '', '/Big/');
    dispatchEvent(new PopStateEvent('popstate'));
  });
  await expect(page.locator('.rows .name').first()).toHaveText(name(0));
  expect(Date.now() - t).toBeLessThan(3000);
  expect(await rows(page).count()).toBeLessThan(80);

  await page.locator('.rows').focus();
  await page.keyboard.press('End');
  await expect(cur(page)).toHaveText(name(N - 1));
  await expect(cur(page)).toBeInViewport();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('PageUp');
  await expect(cur(page)).toBeInViewport();
  await page.keyboard.press('Home');
  await expect(cur(page)).toHaveText(name(0));
  await expect(cur(page)).toBeInViewport();

  // By wheel, no empty stretch: there is a row in the middle after every step.
  await page.locator('.rows').hover();
  for (let i = 0; i < 12; i++) {
    await page.mouse.wheel(0, 4000);
    await page.waitForTimeout(60);
    const row = await page.evaluate(() => {
      const r = document.querySelector('.rows')!.getBoundingClientRect();
      return !!document.elementFromPoint(r.left + 200, r.top + r.height / 2)?.closest('[data-i]');
    });
    expect(row).toBe(true);
  }
  // A click takes the row that is under the mouse.
  const mid = rows(page).nth(20);
  const want = await mid.locator('.name').textContent();
  await mid.click();
  await expect(cur(page)).toHaveText(want!);

  // Everything, also rows that were never on the page.
  await page.keyboard.press('Control+a');
  await expect(page.locator('footer.status')).toContainText(/20,?000 selected/);
});

test('the grid too, and its lines stay whole', async ({ page }) => {
  await page.goto('/Big/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('g');
  await expect(page.locator('.tile').first()).toBeVisible();
  expect(await rows(page).count()).toBeLessThan(300);
  await page.locator('.rows').focus();
  await page.keyboard.press('End');
  await expect(cur(page)).toHaveText(name(N - 1));
  await expect(cur(page)).toBeInViewport();
  await page.keyboard.press('ArrowUp');
  await expect(cur(page)).toBeInViewport();
  const off = await page.evaluate(() => {
    const cols = getComputedStyle(document.querySelector('.rows.grid')!).gridTemplateColumns.split(' ').length;
    return +document.querySelector<HTMLElement>('.tile')!.dataset.i! % cols;
  });
  expect(off).toBe(0);
});

test('a search hit and the menu key find a row far down', async ({ page }) => {
  await page.goto('/Big/');
  await expect(rows(page).first()).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByRole('combobox', { name: 'Search' }).fill('IMG_15000');
  await page.keyboard.press('Enter');
  await expect(page.locator('.viewer .title')).toContainText(name(15000));
  await page.keyboard.press('Escape');
  await expect(cur(page)).toBeInViewport();
  await page.locator('.rows').evaluate((e) => (e.scrollTop = 0));
  await expect(cur(page)).toHaveCount(0);
  await page.keyboard.press('Shift+F10');
  await expect(page.getByRole('menuitem', { name: 'Copy link' })).toBeVisible();
  await expect(cur(page)).toHaveText(name(15000));
  await expect(cur(page)).toBeInViewport();
});

test('coming back up, the folder you came from is in view', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 320 });
  await page.goto('/');
  await page.locator('.rows .row', { hasText: 'Videos' }).dblclick();
  await expect(page).toHaveURL('/Videos/');
  await page.locator('.crumb', { hasText: 'demo' }).click();
  await expect(cur(page)).toHaveText('Videos');
  await expect(cur(page)).toBeInViewport();
});
