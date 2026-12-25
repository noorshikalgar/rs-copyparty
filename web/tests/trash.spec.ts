// The trash: see what was deleted, take it back, or remove it for good.
import { test, expect, type Page } from '@playwright/test';

const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: name }) });
const box = (p: Page) => p.getByRole('dialog', { name: 'Trash' });
const item = (p: Page, name: string) => box(p).locator('.it', { hasText: name });
const login = (p: Page, u: string) => p.request.post('/api/login', { data: { username: u, password: `${u}-demo` } });

/** Three things in the trash: a folder, a file, and an older version of a file that is there again. */
async function fill(page: Page) {
  await login(page, 'noor');
  const old = await (await page.request.get('/api/trash')).json();
  await page.request.post('/api/purge', { data: { dir: 'private/noor', ids: old.items.map((i: { id: string }) => i.id) } });
  const V = 'private/noor';
  await page.request.post('/api/mkdir', { data: { dir: V, name: 'Taxes' } });
  await page.request.post('/api/copy', { data: { paths: ['notes.md', 'setup.sh'], to: V } });
  await page.request.post('/api/copy', { data: { paths: ['Photos/IMG_2041.jpg'], to: `${V}/Taxes` } });
  await page.request.post('/api/delete', { data: { paths: [`${V}/Taxes`] } });
  await page.request.post('/api/delete', { data: { paths: [`${V}/setup.sh`] } });
  await page.request.post('/api/delete', { data: { paths: [`${V}/notes.md`] } });
  await page.request.post('/api/copy', { data: { paths: ['notes.md'], to: V } });
}
test.afterEach(async ({ page }) => {
  await login(page, 'noor');
  const ls = await (await page.request.get('/api/ls?path=private/noor')).json();
  const paths = ls.entries.map((e: { name: string }) => `private/noor/${e.name}`).filter((p: string) => !p.endsWith('/diary.md'));
  await page.request.post('/api/delete', { data: { paths } });
});

test('restore one with its button, others together; the folder shows them at once', async ({ page }) => {
  await fill(page);
  await page.goto('/private/noor/');
  await page.getByRole('button', { name: 'Trash' }).click();
  await expect(box(page).locator('.it')).toHaveCount(3);
  await expect(item(page, 'notes.md')).toContainText('Older version');
  await expect(item(page, 'Taxes')).toContainText('/private/noor');
  await item(page, 'setup.sh').getByRole('button', { name: 'Restore setup.sh' }).click();
  await expect(page.locator('.toasts')).toContainText('Restored setup.sh');
  await expect(box(page).locator('.it')).toHaveCount(2);
  await page.keyboard.press('Control+a');
  await box(page).getByRole('button', { name: 'Restore 2' }).click();
  await expect(box(page)).toContainText('The trash is empty');
  await page.keyboard.press('Escape');
  for (const n of ['setup.sh', 'Taxes', 'notes (1).md']) await expect(row(page, n)).toBeVisible();
});

test('removing for good asks first, and Esc backs out step by step', async ({ page }) => {
  await fill(page);
  await page.goto('/private/noor/');
  await page.getByRole('button', { name: 'Trash' }).click();
  await item(page, 'setup.sh').getByRole('checkbox').click();
  await box(page).getByRole('button', { name: 'Remove for good…' }).click();
  await expect(box(page)).toContainText('This can’t be undone');
  await page.keyboard.press('Escape'); // no longer asking
  await page.keyboard.press('Escape'); // nothing picked
  await expect(box(page).getByRole('button', { name: 'Empty trash…' })).toBeVisible();
  await expect(box(page).locator('.it')).toHaveCount(3);
  await item(page, 'setup.sh').getByRole('checkbox').click();
  await box(page).getByRole('button', { name: 'Remove for good…' }).click();
  await box(page).getByRole('button', { name: 'Remove for good', exact: true }).click();
  await expect(box(page).locator('.it')).toHaveCount(2);
  await expect(item(page, 'Taxes')).toBeVisible();
  await box(page).getByRole('button', { name: 'Empty trash…' }).click();
  await expect(box(page)).toContainText('Remove 2 items');
  await box(page).getByRole('button', { name: 'Remove for good', exact: true }).click();
  await expect(box(page)).toContainText('The trash is empty');
  await page.keyboard.press('Escape');
  await expect(row(page, 'notes.md')).toBeVisible(); // the one in the folder was never touched
});

test('people who may not delete are not offered a trash', async ({ page }) => {
  await login(page, 'sara');
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Settings' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Trash' })).toHaveCount(0);
});

test('search everywhere by type, size and date, with or without a name', async ({ page }) => {
  await page.goto('/Music/');
  await page.keyboard.press('Control+k');
  const pal = page.getByRole('dialog', { name: 'Search and actions' });
  const hits = pal.locator('.res').getByRole('option');
  // "Biggest files" from the list of actions, before typing anything.
  await pal.getByRole('option', { name: 'Biggest files' }).click();
  await expect(pal.getByLabel('Order')).toHaveValue('size');
  await expect(hits.first()).toContainText('MB');
  const sizes = await pal.locator('.meta').allTextContents();
  expect(sizes.length).toBeGreaterThan(50);
  // All PDFs, then only those with a name.
  await pal.getByRole('button', { name: 'Clear filters' }).click();
  await pal.getByLabel('Type of file').selectOption({ label: 'Videos' });
  await expect(hits.filter({ hasText: 'eid-2026.mp4' })).toBeVisible();
  await expect(hits.filter({ hasText: '.srt' })).toHaveCount(0);
  await pal.getByRole('combobox', { name: 'Search' }).fill('E07');
  await expect(hits).toHaveCount(1);
  await pal.getByLabel('Size').selectOption({ label: 'Over 1 GB' });
  await expect(pal).toContainText('No file matches “E07” with these filters.');
  await pal.getByLabel('Size').selectOption({ label: 'Any size' });
  await pal.getByLabel('Changed').selectOption({ label: 'Last 24 hours' });
  await expect(hits).toHaveCount(1);
  await hits.first().click();
  await expect(page).toHaveURL(/Night%20Train/);
  await expect(page.locator('.rows .row.cur .name')).toHaveText('Night.Train.S01E07.1080p.WEB.mp4');
  // Next time it starts clean.
  await page.keyboard.press('Control+k');
  await expect(pal.getByLabel('Type of file')).toHaveValue('');
});
