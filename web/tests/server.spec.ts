// What applies to the whole server: the dashboard key and the nearly-full warning.
import { test, expect, type Page } from '@playwright/test';

const login = (p: Page, u: string) => p.request.post('/api/login', { data: { username: u, password: `${u}-demo` } });
const settings = (p: Page) => p.getByRole('dialog', { name: 'Settings' });
const open = async (p: Page, section: string) => {
  await p.goto('/');
  await expect(p.locator('.rows .row').first()).toBeVisible();
  await p.keyboard.press(',');
  await settings(p).getByRole('button', { name: section, exact: true }).click();
};
const notice = (p: Page) => p.locator('.disk');
test.afterEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/settings', { data: { disk_warn: 1e9 } });
  await page.request.delete('/api/stats/key');
});

test('make a dashboard key, copy it, read the numbers with it, remove it', async ({ page, request }) => {
  await login(page, 'noor');
  await page.request.delete('/api/stats/key');
  await open(page, 'Links & drive');
  const s = settings(page);
  await s.getByRole('button', { name: 'Make a key' }).click();
  const key = await s.getByLabel('Dashboard key').inputValue();
  expect(key).toMatch(/^rcp_[\w-]{32}$/);
  await expect(s.getByRole('button', { name: 'Copy', exact: true })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(s.getByRole('button', { name: 'Copied' })).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(key);
  const stats = () => request.get('/api/stats', { headers: { 'x-api-key': key } });
  const n = await (await stats()).json();
  expect(n.files).toBeGreaterThan(50);
  expect(n.disks[0].free).toBeGreaterThan(0);

  // After a reload the key itself is gone, and says so by not being there.
  await open(page, 'Links & drive');
  await expect(s.getByText('Made just now.')).toBeVisible();
  await expect(s.getByLabel('Dashboard key')).toHaveCount(0);
  await s.getByRole('button', { name: 'Remove…' }).click();
  await expect(s.getByText('stops showing numbers')).toBeVisible();
  await expect(s.getByRole('button', { name: 'Keep it' })).toBeFocused();
  await page.keyboard.press('Enter');
  expect((await stats()).status()).toBe(200);
  await s.getByRole('button', { name: 'Remove…' }).click();
  await s.getByRole('button', { name: 'Remove key' }).click();
  await expect(s.getByRole('button', { name: 'Make a key' })).toBeFocused();
  expect((await stats()).status()).toBe(401);
});

test('an admin sets the limit; people who can add files see the warning, visitors do not', async ({ page, browser }) => {
  await login(page, 'noor');
  await page.request.post('/api/settings', { data: { disk_warn: 1e9 } });
  await open(page, 'Server');
  await expect(notice(page)).toHaveCount(0);
  const s = settings(page);
  // No disk has this much: put there by hand, and the list shows it too.
  await page.request.post('/api/settings', { data: { disk_warn: 9e14 } });
  await open(page, 'Server');
  await expect(s.getByLabel('Nearly full means less than')).toHaveValue('900000000000000');
  await page.keyboard.press('Escape');
  await expect(notice(page)).toContainText(/Disk nearly full\. .+ left for /);
  await expect(page.locator('.storage .lowt')).toBeVisible();

  const other = await (await browser.newContext({ baseURL: new URL(page.url()).origin })).newPage();
  await other.goto('/');
  await expect(other.locator('.rows .row').first()).toBeVisible();
  await expect(notice(other)).toHaveCount(0);
  await other.keyboard.press(',');
  await expect(settings(other)).toBeVisible();
  await expect(settings(other).getByRole('button', { name: 'Server', exact: true })).toHaveCount(0);
  await other.context().close();

  // Straight to what fills the disk.
  await notice(page).getByRole('button', { name: 'Biggest files' }).click();
  await expect(page.getByLabel('Order')).toHaveValue('size');
  await expect(page.locator('#pal-list .mi').first()).toContainText('MB');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+k');
  await expect(page.getByLabel('Order')).toHaveValue('');
  await page.keyboard.press('Escape');

  // Hidden for a day, also after a reload.
  await notice(page).getByRole('button', { name: 'Hide until tomorrow' }).click();
  await expect(notice(page)).toHaveCount(0);
  await page.reload();
  await expect(page.locator('.storage .lowt')).toBeVisible();
  await expect(notice(page)).toHaveCount(0);

  // Off, and on again with the same limit.
  await page.keyboard.press(',');
  await s.getByRole('button', { name: 'Server', exact: true }).click();
  const sw = s.getByRole('switch', { name: 'Warn when a disk is nearly full' });
  await sw.click();
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  await expect(page.locator('.storage .lowt')).toHaveCount(0);
  await expect(s.getByLabel('Nearly full means less than')).toHaveCount(0);
  await sw.click();
  await s.getByLabel('Nearly full means less than').selectOption({ label: '20 GB' });
  await expect.poll(async () => (await (await page.request.get('/api/info')).json()).disk_warn).toBe(20e9);
});
