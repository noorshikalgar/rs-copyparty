// Changing a text file in the browser, without losing a word.
import { test, expect, type Page } from '@playwright/test';

const V = 'private/noor';
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: name }) });
const box = (p: Page) => p.getByRole('textbox', { name: /^Text of/ });
const read = async (p: Page, name: string) => (await p.request.get(`/${V}/${name}`)).text();
const login = (p: Page, u: string) => p.request.post('/api/login', { data: { username: u, password: `${u}-demo` } });
const put = (p: Page, name: string, text: string) => p.request.post('/api/save', { data: { path: `${V}/${name}`, text } });

test.beforeEach(async ({ page }) => {
  await login(page, 'noor');
  await page.request.post('/api/copy', { data: { paths: ['notes.md', 'setup.sh'], to: V } });
  await page.goto(`/${V}/`);
});
test.afterEach(async ({ page }) => {
  await login(page, 'noor');
  const ls = await (await page.request.get(`/api/ls?path=${V}`)).json();
  const paths = ls.entries.map((e: { name: string }) => `${V}/${e.name}`).filter((p: string) => !p.endsWith('/diary.md'));
  await page.request.post('/api/delete', { data: { paths } });
});

test('E edits, Ctrl S saves, Esc goes back to reading the new text; the old one is in the trash', async ({ page }) => {
  await row(page, 'notes.md').dblclick();
  await expect(page.locator('.md')).toContainText('Back up the photo drive');
  await page.keyboard.press('e');
  await expect(box(page)).toBeFocused();
  await page.keyboard.type('# Shopping\n\n- milk, d f s w e\n\n');
  await page.keyboard.press('Control+s');
  await expect(page.locator('.viewer .tools')).toContainText('Saved');
  expect(await read(page, 'notes.md')).toMatch(/^# Shopping\n\n- milk, d f s w e\n\n# Notes\n/);
  await page.keyboard.press('Escape');
  await expect(page.locator('.md h1').first()).toHaveText('Shopping');
  await page.keyboard.press('Escape');
  await expect(page.locator('.viewer')).toHaveCount(0);
  const trash = await (await page.request.get('/api/trash')).json();
  expect(trash.items[0]).toMatchObject({ name: 'notes.md', replaced: true });
});

test('leaving with unsaved text asks: by Esc, by the arrows, by Back and by the close button', async ({ page }) => {
  await row(page, 'setup.sh').dblclick();
  await page.locator('.viewer').getByRole('button', { name: 'Edit' }).click();
  await page.keyboard.type('# mine\n');
  const ask = page.getByRole('alertdialog', { name: 'Unsaved changes' });
  const stay = async () => {
    await expect(ask).toBeVisible();
    await ask.getByRole('button', { name: 'Keep editing' }).click();
    await expect(ask).toHaveCount(0);
    await expect(box(page)).toHaveValue(/^# mine\n/);
  };
  await page.keyboard.press('Escape');
  await stay();
  await page.locator('.viewer').getByRole('button', { name: 'Next' }).click();
  await stay();
  await page.goBack();
  await stay();
  await page.goBack();
  await stay();
  await page.locator('.viewer').getByRole('button', { name: 'Close' }).click();
  await ask.getByRole('button', { name: 'Save' }).click();
  await expect(page.locator('.viewer')).toHaveCount(0);
  await expect(page).toHaveURL(`/${V}/`);
  expect(await read(page, 'setup.sh')).toMatch(/^# mine\n#!/);
  // Discard means discard.
  await row(page, 'setup.sh').dblclick();
  await expect(page.locator('.code')).toContainText('# mine');
  await page.keyboard.press('e');
  await expect(box(page)).toBeFocused();
  await page.keyboard.type('oops');
  await page.keyboard.press('Escape');
  await ask.getByRole('button', { name: 'Discard' }).click();
  await expect(page.locator('.code')).toContainText('# mine');
  await expect(page.locator('.code')).not.toContainText('oops');
});

test('someone else changed the file: nothing is overwritten without asking, nothing typed is lost', async ({ page }) => {
  await row(page, 'notes.md').dblclick();
  await page.locator('.viewer').getByRole('button', { name: 'Edit' }).click();
  await page.keyboard.type('mine ');
  await put(page, 'notes.md', 'theirs');
  await page.keyboard.press('Control+s');
  const note = page.locator('.viewer .note');
  await expect(note).toContainText('Someone changed this file');
  expect(await read(page, 'notes.md')).toBe('theirs');
  await expect(box(page)).toHaveValue(/^mine # Notes/);
  await note.getByRole('button', { name: 'Save mine anyway' }).click();
  await expect(page.locator('.viewer .tools')).toContainText('Saved');
  expect(await read(page, 'notes.md')).toMatch(/^mine # Notes/);

  // Deleted under the editor, and the folder refreshes: the text stays.
  await page.keyboard.press('End');
  await box(page).focus();
  await page.keyboard.type('more ');
  await page.request.post('/api/delete', { data: { paths: [`${V}/notes.md`] } });
  await page.keyboard.press('Control+s');
  await expect(note).toContainText('moved or deleted');
  await expect(box(page)).toHaveValue(/more /);
});

test('line ends, the hidden mark and tabs stay as the file had them', async ({ page }) => {
  await put(page, 'setup.sh', '\ufeffone\r\n\ttwo\r\n');
  await row(page, 'setup.sh').dblclick();
  await page.locator('.viewer').getByRole('button', { name: 'Edit' }).click();
  await expect(box(page)).toHaveValue('one\n\ttwo\n');
  await page.keyboard.press('Tab');
  await page.keyboard.type('zero\n');
  await page.keyboard.press('Control+s');
  await expect(page.locator('.viewer .tools')).toContainText('Saved');
  const bytes = await (await page.request.get(`/${V}/setup.sh`)).body();
  expect(bytes.toString('utf8')).toBe('\ufeff\tzero\r\none\r\n\ttwo\r\n');
});

test('no Edit where the text can’t be replaced, and a reason where it is too big', async ({ page }) => {
  await put(page, 'setup.sh', 'long line\n'.repeat(120_000));
  await row(page, 'setup.sh').dblclick();
  const btn = page.locator('.viewer').getByRole('button', { name: 'Edit' });
  await expect(btn).toHaveAttribute('aria-disabled', 'true');
  await btn.hover();
  await expect(page.locator('[role=tooltip]').filter({ hasText: 'Only files up to 1.0 MB' })).toBeVisible();
  await login(page, 'sara');
  await page.goto('/');
  await row(page, 'notes.md').dblclick();
  await expect(page.locator('.md')).toBeVisible();
  await expect(page.locator('.viewer').getByRole('button', { name: 'Source' })).toBeVisible();
  await expect(page.locator('.viewer').getByRole('button', { name: 'Edit' })).toHaveCount(0);
});
