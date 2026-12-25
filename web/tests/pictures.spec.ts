// Smaller copies of pictures, and HEIC to JPG.
import { readFileSync } from 'node:fs';
import { test, expect, type Page } from '@playwright/test';

const V = 'private/noor';
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: new RegExp(`^${name.replace(/[.()]/g, '\\$&')}$`) }) });
const login = (p: Page, u: string) => p.request.post('/api/login', { data: { username: u, password: `${u}-demo` } });
const toast = (p: Page) => p.locator('.toasts');
const names = async (p: Page) => (await (await p.request.get(`/api/ls?path=${V}`)).json()).entries.map((e: { name: string }) => e.name) as string[];
const dims = async (p: Page, name: string) => p.evaluate(async (u) => { const i = await createImageBitmap(await (await fetch(u)).blob()); return [i.width, i.height]; }, `/${V}/${encodeURIComponent(name)}`);

test.beforeEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/copy', { data: { paths: ['Deep/samples/huge.jpg', 'Photos/IMG_2041.jpg', 'setup.sh'], to: V } });
  await page.request.put(`/dav/${V}/IMG_7.heic`, { headers: { authorization: `Basic ${Buffer.from('noor:noor-demo').toString('base64')}` }, data: readFileSync('../tests/fixtures/photo.heic') });
  await page.goto(`/${V}/`);
  await expect(row(page, 'huge.jpg')).toBeVisible();
});
test.afterEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/delete', { data: { paths: (await names(page)).filter((n) => n !== 'diary.md').map((n) => `${V}/${n}`) } });
});

test('a smaller copy beside the original', async ({ page }) => {
  await row(page, 'huge.jpg').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Make smaller…' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg.getByRole('radio', { name: /^Medium/ })).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(dlg.getByRole('radio', { name: /^Small/ })).toHaveAttribute('aria-checked', 'true');
  await expect(dlg.getByRole('switch', { name: 'Keep the location' })).toHaveAttribute('aria-checked', 'false');
  await dlg.getByRole('button', { name: 'Make a copy' }).click();
  await expect(toast(page)).toContainText(/Made huge small\.jpg: \d+ KB, was .+ MB/, { timeout: 30_000 });
  await expect(row(page, 'huge small.jpg')).toHaveClass(/cur/);
  expect(await dims(page, 'huge small.jpg')).toEqual([1280, 853]);
  await expect(row(page, 'huge.jpg')).toBeVisible();
});

test('HEIC to JPG', async ({ page }) => {
  await row(page, 'IMG_7.heic').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Convert to JPG…' }).click();
  await expect(page.getByRole('radio', { name: /^Same size/ })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('button', { name: 'Make a copy' }).click();
  await expect(toast(page)).toContainText('Made IMG_7.jpg', { timeout: 15_000 });
  expect(await dims(page, 'IMG_7.jpg')).toEqual([1200, 900]);
});

test('several at once: the copies are picked, other files are left alone', async ({ page }) => {
  await page.keyboard.press('Control+a');
  await row(page, 'huge.jpg').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Make pictures smaller…' }).click();
  await expect(page.getByRole('dialog')).toContainText('Make 3 pictures smaller');
  await page.getByRole('radio', { name: /^Small/ }).click();
  await page.getByRole('button', { name: 'Make copies' }).click();
  await expect(toast(page)).toContainText(/Made \d copies: /, { timeout: 30_000 });
  await expect(row(page, 'huge small.jpg')).toHaveAttribute('aria-selected', 'true');
  await expect(row(page, 'huge.jpg')).toHaveAttribute('aria-selected', 'false');
  await expect(row(page, 'setup.sh')).toHaveAttribute('aria-selected', 'false');
});

test('not offered for other files; visitors see why not', async ({ page }) => {
  await row(page, 'setup.sh').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Compress to zip' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: /smaller|JPG/ })).toHaveCount(0);
  await page.request.post('/api/logout');
  await page.goto('/Photos/');
  await row(page, 'IMG_2041.jpg').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Make smaller…' })).toBeDisabled();
});
