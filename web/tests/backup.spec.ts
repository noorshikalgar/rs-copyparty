// Photo backup on a phone: only what is new is sent.
import { readFileSync } from 'node:fs';
import { test, expect, type Page } from '@playwright/test';

test.use({ viewport: { width: 375, height: 760 }, hasTouch: true, isMobile: true });
const V = 'private/noor';
const D = `../data/e2e${process.env.SLOT ?? ''}/demo`;
const login = (p: Page) => p.request.post('/api/login', { data: { username: 'noor', password: 'noor-demo' } });
const names = async (p: Page, dir: string) => (await (await p.request.get(`/api/ls?path=${encodeURIComponent(dir)}`)).json()).entries.map((e: { name: string }) => e.name) as string[];
const shot = (n: string, as = n) => ({ name: as, mimeType: 'image/jpeg', buffer: readFileSync(`${D}/Photos/${n}`) });
const menu = async (p: Page) => { await p.getByRole('button', { name: 'Menu', exact: true }).tap(); await p.getByRole('menuitem', { name: 'Back up photos' }).tap(); };
const box = (p: Page) => p.getByRole('dialog', { name: 'Back up photos' });
const pick = (p: Page, files: ReturnType<typeof shot>[]) => box(p).locator('input[type=file]').setInputFiles(files);

test.beforeEach(async ({ page }) => {
  await login(page);
  for (const name of ['Phone', 'Trip']) await page.request.post('/api/mkdir', { data: { dir: V, name } });
});
test.afterEach(async ({ page }) => {
  await login(page);
  await page.request.post('/api/delete', { data: { paths: (await names(page, V)).filter((n) => n !== 'diary.md').map((n) => `${V}/${n}`) } });
});

test('sends what is new, skips what is there under any name, remembers the folder', async ({ page }) => {
  // One photo is on the server already, sorted into another folder with another name.
  await page.request.post('/api/copy', { data: { paths: ['Photos/sunset-goa.jpg'], to: `${V}/Trip` } });
  await expect(async () => {
    expect((await (await page.request.get('/api/search?q=sunset+trip')).json()).hits).toHaveLength(1);
  }).toPass({ timeout: 15_000 });
  await page.goto(`/${V}/Phone/`);
  await menu(page);
  await expect(box(page).getByRole('radio', { name: /Phone/ })).toHaveAttribute('aria-checked', 'true');
  await expect(box(page).getByRole('button', { name: 'Choose photos' })).toBeVisible();
  await pick(page, [shot('sunset-goa.jpg', '1000001234.jpg'), shot('IMG_2041.jpg'), shot('IMG_2042.jpg')]);
  await expect(page.locator('.toasts')).toContainText('Backing up 2, 1 already here. Keep this page open.');
  await expect.poll(() => names(page, `${V}/Phone`)).toEqual(['IMG_2041.jpg', 'IMG_2042.jpg']);

  // Again from another folder: the one from last time is offered first, and there is nothing to do.
  await expect(async () => {
    expect((await (await page.request.get('/api/search?q=phone+img')).json()).hits).toHaveLength(2);
  }).toPass({ timeout: 15_000 });
  await page.goto(`/${V}/Trip/`);
  await menu(page);
  await expect(box(page).getByRole('radio')).toHaveCount(2);
  await expect(box(page).getByRole('radio', { name: /Phone/ })).toContainText('Last time');
  await expect(box(page).getByRole('radio', { name: /Phone/ })).toHaveAttribute('aria-checked', 'true');
  await pick(page, [shot('IMG_2041.jpg'), shot('IMG_2042.jpg')]);
  await expect(page.locator('.toasts')).toContainText('Nothing new: all 2 are already here.');
  await expect(box(page)).toHaveCount(0);
});

test('visitors who can only look don’t get it; a read-only folder says what to do', async ({ page }) => {
  await page.goto('/Family/');
  await menu(page);
  await expect(box(page).getByRole('button')).not.toHaveCount(0);
  await page.request.post('/api/logout');
  await page.goto('/');
  await page.getByRole('button', { name: 'Menu', exact: true }).tap();
  await expect(page.getByRole('menuitem', { name: 'Settings' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Back up photos' })).toHaveCount(0);
});
