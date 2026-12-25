// Find duplicates: tick what goes to the trash, one copy always stays.
import { test, expect, type Page } from '@playwright/test';

const V = 'private/noor';
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: new RegExp(`^${name.replace(/[.()]/g, '\\$&')}$`) }) });
const login = (p: Page, u: string) => p.request.post('/api/login', { data: { username: u, password: `${u}-demo` } });
const box = (p: Page) => p.getByRole('dialog', { name: /^Duplicates/ });
const names = async (p: Page, dir = V) => (await (await p.request.get(`/api/ls?path=${encodeURIComponent(dir)}`)).json()).entries.map((e: { name: string }) => e.name) as string[];

test.beforeEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/mkdir', { data: { dir: V, name: 'Old phone' } });
  // big-log.txt three times, notes.md twice.
  for (const to of [V, V, `${V}/Old phone`]) await page.request.post('/api/copy', { data: { paths: ['big-log.txt'], to } });
  for (const to of [V, `${V}/Old phone`]) await page.request.post('/api/copy', { data: { paths: ['notes.md'], to } });
  // The search index hears about new files a moment later.
  await expect(async () => {
    const hits = async (q: string) => (await (await page.request.get(`/api/search?q=${q}`)).json()).hits.filter((h: { path: string }) => h.path.startsWith(V)).length;
    expect([await hits('big-log'), await hits('notes')]).toEqual([3, 2]);
  }).toPass({ timeout: 15_000 });
  await page.goto(`/${V}/`);
  await expect(row(page, 'Old phone')).toBeVisible();
});
test.afterEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/delete', { data: { paths: (await names(page)).filter((n) => n !== 'diary.md').map((n) => `${V}/${n}`) } });
});

test('in one folder: pick all but the oldest, move them to the trash', async ({ page }) => {
  await page.locator('.rows').click({ button: 'right', position: { x: 300, y: 500 } });
  await page.getByRole('menuitem', { name: 'Find duplicates…' }).click();
  await expect(box(page).getByRole('heading')).toHaveText('Duplicates in noor');
  // The most space first.
  await expect(box(page).getByRole('region')).toHaveCount(2);
  await expect(box(page).getByRole('region').first()).toContainText('3 copies, 661 KB each');
  await box(page).getByRole('button', { name: 'Pick all but the oldest' }).click();
  await expect(box(page).locator('footer')).toContainText('3 picked · 1.3 MB');
  // The last copy can't be ticked.
  await expect(box(page).getByRole('checkbox', { checked: false }).first()).toBeDisabled();
  await box(page).getByRole('button', { name: 'Move to trash' }).click();
  await expect(box(page)).toContainText('No duplicates');
  await expect(page.locator('.toasts')).toContainText('Moved 3 files to trash. Empty it to free 1.3 MB.');
  await page.keyboard.press('Escape');
  const left = [...(await names(page)), ...(await names(page, `${V}/Old phone`))].filter((n) => /log|notes/.test(n));
  expect(left).toHaveLength(2);
  await page.locator('.toasts').getByRole('button', { name: 'Open trash' }).click();
  await expect(page.getByRole('dialog', { name: 'Trash' })).toContainText('big-log');
});

test('one by one, with keys; look everywhere; show in folder', async ({ page }) => {
  await page.keyboard.press('Control+k');
  await page.keyboard.type('duplicates');
  await page.keyboard.press('Enter');
  await expect(box(page).getByRole('heading')).toHaveText('Duplicates in all folders');
  const g = box(page).getByRole('region', { name: 'big-log.txt' });
  await expect(g).toContainText('4 copies');
  // The one in the demo folder can't be deleted by anybody, so all others may go.
  await expect(g.getByRole('checkbox', { name: 'big-log.txt in /', exact: true })).toBeDisabled();
  const mine = g.getByRole('checkbox', { name: /private/ });
  await expect(mine).toHaveCount(3);
  await mine.first().focus();
  await page.keyboard.press('Space');
  await expect(mine.first()).toHaveAttribute('aria-checked', 'true');
  await mine.nth(1).click();
  await mine.nth(2).click();
  await expect(box(page).locator('footer')).toContainText('3 picked');
  await page.keyboard.press('Escape'); // first lets go of the ticks
  await expect(box(page).locator('footer')).toContainText('Pick what can go');
  await g.getByRole('button', { name: /Show .*Old phone/ }).click();
  await expect(page).toHaveURL('/private/noor/Old%20phone/');
  await expect(row(page, 'big-log.txt')).toHaveClass(/cur/);
});
