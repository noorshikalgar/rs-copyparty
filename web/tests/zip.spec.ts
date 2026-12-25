// Zip and unzip on the server: from the menu, by key, and from inside the viewer.
import { test, expect, type Page } from '@playwright/test';

const V = 'private/noor';
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: new RegExp(`^${name.replace(/[.()]/g, '\\$&')}$`) }) });
const login = (p: Page, u: string) => p.request.post('/api/login', { data: { username: u, password: `${u}-demo` } });
const toast = (p: Page) => p.locator('.toasts');
const names = async (p: Page, dir = V) => (await (await p.request.get(`/api/ls?path=${encodeURIComponent(dir)}`)).json()).entries.map((e: { name: string }) => e.name) as string[];

test.beforeEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/mkdir', { data: { dir: V, name: 'Logs' } });
  await page.request.post('/api/copy', { data: { paths: ['big-log.txt', 'notes.md'], to: `${V}/Logs` } });
  await page.goto(`/${V}/`);
  await expect(row(page, 'Logs')).toBeVisible();
});
test.afterEach(async ({ page }) => {
  await login(page, 'noor');
  const paths = (await names(page)).map((n) => `${V}/${n}`).filter((p) => !p.endsWith('/diary.md'));
  await page.request.post('/api/delete', { data: { paths } });
});

test('zip a folder from the menu, see what it saved, unzip it again with Z', async ({ page }) => {
  await row(page, 'Logs').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Compress to zip' }).click();
  await expect(toast(page)).toContainText(/Made Logs\.zip: \d+ KB, was 661 KB/);
  await expect(row(page, 'Logs.zip')).toHaveClass(/cur/);
  await page.keyboard.press('z');
  await expect(toast(page)).toContainText('Unzipped into Logs (1)');
  await expect(row(page, 'Logs (1)')).toHaveClass(/cur/);
  await toast(page).getByRole('button', { name: 'Open' }).click();
  await expect(page).toHaveURL(/Logs%20\(1\)\/$/);
  await expect(row(page, 'big-log.txt')).toBeVisible();
  expect((await names(page)).filter((n) => n !== 'diary.md')).toEqual(['Logs', 'Logs (1)', 'Logs.zip']);
});

test('several items become one zip named after the folder; pictures do not pretend to shrink', async ({ page }) => {
  await page.request.post('/api/copy', { data: { paths: ['Deep/samples/huge.jpg', 'setup.sh'], to: V } });
  await page.keyboard.press('r');
  await row(page, 'huge.jpg').click();
  await row(page, 'setup.sh').click({ modifiers: ['Control'] });
  await page.keyboard.press('z');
  await expect(toast(page)).toContainText(/Made noor\.zip: .+ These files were already compressed/);
});

test('unzip from inside the viewer, and a broken zip says what is wrong', async ({ page }) => {
  await page.request.post('/api/pack', { data: { dir: V, names: ['Logs'] } });
  await page.request.post('/api/delete', { data: { paths: [`${V}/Logs`] } });
  await page.keyboard.press('r');
  await row(page, 'Logs.zip').dblclick();
  await page.locator('.viewer').getByRole('button', { name: 'Unzip here' }).click();
  await expect(page.locator('.viewer')).toHaveCount(0);
  await expect(row(page, 'Logs')).toHaveClass(/cur/);

  await page.request.put(`/dav/${V}/broken.zip`, { headers: { authorization: `Basic ${Buffer.from('noor:noor-demo').toString('base64')}` }, data: 'this is no zip' });
  await page.keyboard.press('r');
  await row(page, 'broken.zip').click();
  await page.keyboard.press('z');
  await expect(toast(page)).toContainText('Couldn’t unzip broken.zip. This isn’t a zip that can be opened.');
  expect((await names(page)).filter((n) => n.includes('broken'))).toEqual(['broken.zip']);
});

test('where you can only look, the menu says why and the viewer offers nothing', async ({ page }) => {
  await page.request.post('/api/logout');
  await page.goto('/');
  await row(page, 'notes.md').click({ button: 'right' });
  const mi = page.getByRole('menuitem', { name: 'Compress to zip' });
  await expect(mi).toBeDisabled();
  await expect(mi).toContainText('read-only for visitors');
  await page.keyboard.press('Escape');
  await page.keyboard.press('z');
  await expect(toast(page)).toContainText('nothing was zipped');
});
