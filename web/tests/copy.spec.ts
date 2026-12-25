// Copying (C), and dragging files onto folders, several at once.
import { test, expect, type Page, type Locator } from '@playwright/test';

const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`) }) });
const toast = (p: Page) => p.locator('.toasts');

test.beforeEach(async ({ page }) => {
  await page.request.post('/api/login', { data: { username: 'noor', password: 'noor-demo' } });
});
test.afterEach(async ({ page }) => {
  // Leave the demo as it was for the other tests.
  await page.request.post('/api/login', { data: { username: 'noor', password: 'noor-demo' } });
  const ls = await (await page.request.get('/api/ls?path=private/noor')).json();
  const paths = ls.entries.map((e: { name: string }) => `private/noor/${e.name}`).filter((p: string) => !p.endsWith('/diary.md'));
  await page.request.post('/api/delete', { data: { paths } });
});
const mkdir = (p: Page, dir: string, name: string) => p.request.post('/api/mkdir', { data: { dir, name } });

/** Drag with a key held, stopping over the target first. Returns what the status bar promised. */
async function drag(page: Page, from: Locator, to: Locator, key?: 'Control' | 'Shift') {
  await from.hover();
  await page.mouse.down();
  const b = (await to.boundingBox())!;
  const at = { x: b.x + Math.min(60, b.width / 2), y: b.y + b.height / 2 };
  await page.mouse.move(at.x - 5, at.y - 3, { steps: 4 });
  if (key) await page.keyboard.down(key);
  await page.mouse.move(at.x, at.y, { steps: 3 });
  await page.waitForTimeout(80);
  const says = (await page.locator('footer.status').textContent())!.replace(/\s+/g, ' ');
  await page.mouse.up();
  if (key) await page.keyboard.up(key);
  return says;
}

test('C copies to a folder found by typing, even one never opened; the original stays', async ({ page }) => {
  await mkdir(page, 'private/noor', 'Keepsakes');
  await page.waitForTimeout(400); // the search index hears about it
  await page.goto('/Photos/');
  await row(page, 'cat-on-sofa.jpg').click();
  await page.keyboard.press('c');
  const dlg = page.getByRole('dialog', { name: 'Copy to' });
  // The first offer is a second copy right here.
  await expect(dlg.getByRole('option').first()).toContainText('Here, as a second copy');
  await dlg.getByRole('combobox').fill('keeps');
  await dlg.getByRole('option').filter({ hasText: 'Keepsakes' }).first().click();
  await expect(toast(page)).toContainText('Copied cat-on-sofa.jpg to Keepsakes');
  await expect(row(page, 'cat-on-sofa.jpg')).toBeVisible();
  await toast(page).getByRole('button', { name: 'Open' }).click();
  await expect(row(page, 'cat-on-sofa.jpg')).toBeVisible();
});

test('a copy beside the original gets its own name', async ({ page }) => {
  await page.request.post('/api/copy', { data: { paths: ['Photos/sunset-goa.jpg'], to: 'private/noor' } });
  await page.goto('/private/noor/');
  await row(page, 'sunset-goa.jpg').click();
  await page.keyboard.press('c');
  await expect(page.getByRole('dialog', { name: 'Copy to' }).getByRole('option').first()).toContainText('second copy');
  await page.keyboard.press('Enter');
  await expect(row(page, 'sunset-goa (1).jpg')).toBeVisible();
  await expect(row(page, 'sunset-goa.jpg')).toBeVisible();
});

test('several files dragged onto a folder move together, and Ctrl Z brings them back', async ({ page }) => {
  await mkdir(page, 'private/noor', 'Album');
  for (const to of ['private/noor', 'private/noor']) await page.request.post('/api/copy', { data: { paths: ['Photos/IMG_2041.jpg', 'Photos/IMG_2042.jpg'], to } });
  await page.goto('/private/noor/');
  await row(page, 'IMG_2041.jpg').click();
  await row(page, 'IMG_2042.jpg').click({ modifiers: ['Control'] });
  const says = await drag(page, row(page, 'IMG_2042.jpg'), row(page, 'Album'));
  expect(says).toContain('Move to Album');
  await expect(toast(page)).toContainText('Moved 2 items to Album');
  await expect(row(page, 'IMG_2041.jpg')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await expect(row(page, 'IMG_2041.jpg')).toBeVisible();
  await expect(row(page, 'IMG_2042.jpg')).toBeVisible();

  // With Ctrl it copies.
  expect(await drag(page, row(page, 'IMG_2041.jpg'), row(page, 'Album'), 'Control')).toContain('Copy to Album');
  await expect(toast(page)).toContainText('Copied IMG_2041.jpg to Album');
  await expect(row(page, 'IMG_2041.jpg')).toBeVisible();
  await row(page, 'Album').dblclick();
  await expect(row(page, 'IMG_2041.jpg')).toBeVisible();
  await expect(row(page, 'IMG_2042.jpg')).toHaveCount(0);

  // Up through the path.
  expect(await drag(page, row(page, 'IMG_2041.jpg'), page.locator('.crumb', { hasText: 'Noor' }))).toContain('Move to');
  await expect(row(page, 'IMG_2041.jpg')).toHaveCount(0);
  await expect(toast(page)).toContainText('Moved IMG_2041.jpg');
});

test('a drop that is not allowed does nothing', async ({ page }) => {
  await page.context().clearCookies();
  await page.goto('/Photos/');
  const says = await drag(page, row(page, 'IMG_2041.jpg'), row(page, '2026'));
  expect(says).not.toMatch(/(Move|Copy) to/);
  await expect(row(page, 'IMG_2041.jpg')).toBeVisible();
  await expect(toast(page)).not.toContainText('Moved');
  await row(page, 'IMG_2041.jpg').click();
  await page.keyboard.press('c');
  await expect(toast(page)).toContainText('Visitors can’t add files anywhere');
});
