// The Type column and its filter, in a season folder: 12 episodes among 36 subtitles and other leftovers.
import { test, expect, type Page } from '@playwright/test';

const SEASON = '/Videos/Night%20Train%20S01/';
const rows = (p: Page) => p.locator('.rows .row');
const row = (p: Page, name: string) => p.locator('.rows .row', { has: p.locator('.name', { hasText: name }) });
const cursorName = (p: Page) => p.locator('.rows .row.cur .name').textContent();
const status = (p: Page) => p.locator('footer.status');
const tick = (p: Page, name: string) => p.getByRole('menuitemcheckbox', { name });

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem('rcp.test')) {
      localStorage.clear();
      sessionStorage.setItem('rcp.test', '1');
    }
  });
});

test('find the episodes among the subtitles, play one with its subtitles, go to the next', async ({ page }) => {
  await page.goto(SEASON);
  await expect(rows(page)).toHaveCount(62);
  await expect(row(page, 'S01E01.1080p.WEB.en.srt').locator('.type')).toHaveText('SubtitlesSRT');
  await page.locator('.funnel').click();
  await expect(tick(page, 'Subtitles')).toContainText('36');
  await tick(page, 'Videos').click();
  await expect(tick(page, 'Videos')).toBeChecked(); // the menu stays open for a second tick
  await page.keyboard.press('Escape');
  await expect(rows(page)).toHaveCount(13); // the folder stays
  await expect(page.locator('.only')).toContainText('Showing 12 of 61 files');
  await expect(status(page)).toContainText('13 of 62 items');
  expect(await cursorName(page)).toBe('Night.Train.S01E01.1080p.WEB.mp4');

  await page.keyboard.press('Enter');
  const v = page.locator('.viewer');
  await expect(v.locator('.title')).toContainText('E01');
  // The hidden subtitle files are still found.
  await expect(v.locator('track')).toHaveCount(3);
  await page.keyboard.press('Shift+ArrowRight');
  await expect(v.locator('.title')).toContainText('E02.1080p.WEB.mp4');
  await page.keyboard.press('Escape');
  await expect(v).toHaveCount(0);

  await page.keyboard.press('Escape'); // the selection
  await page.keyboard.press('Escape'); // the filter
  await expect(rows(page)).toHaveCount(62);
  await expect(page.locator('.only')).toHaveCount(0);
});

test('several types, take one out, and another folder starts without a filter', async ({ page }) => {
  await page.goto(SEASON);
  await expect(rows(page)).toHaveCount(62);
  await page.keyboard.press('t');
  await tick(page, 'Videos').click();
  await tick(page, 'Images').click();
  await page.keyboard.press('Escape');
  await expect(rows(page)).toHaveCount(14);
  await page.getByRole('button', { name: 'Take Videos out of the filter' }).click();
  await expect(rows(page)).toHaveCount(2);
  await row(page, 'Extras').dblclick();
  await expect(page).toHaveURL(/Extras/);
  await expect(rows(page)).toHaveCount(1);
  await expect(page.locator('.funnel')).toHaveCount(0); // one type: nothing to filter
  await page.keyboard.press('t');
  await expect(page.locator('.toast')).toContainText('same type');
  await page.goBack();
  await expect(rows(page)).toHaveCount(62);
});

test('what is hidden can’t be selected, and search still finds it', async ({ page }) => {
  await page.goto(SEASON);
  await expect(rows(page)).toHaveCount(62);
  await page.keyboard.press('Control+a');
  await expect(status(page)).toContainText('62 selected');
  await page.locator('.funnel').click();
  await tick(page, 'Subtitles').click();
  await page.keyboard.press('Escape');
  await expect(status(page)).toContainText('37 selected'); // hidden files left the selection
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+a');
  await expect(status(page)).toContainText('36 selected'); // the files asked for, not the folder
  await page.keyboard.press('Control+k');
  await page.getByRole('combobox', { name: 'Search' }).fill('poster.jpg');
  await page.keyboard.press('Enter');
  await expect(page.locator('.viewer .title')).toContainText('poster.jpg');
  await page.keyboard.press('Escape');
  await expect(rows(page)).toHaveCount(62); // it was hidden, so the filter stepped aside
});

test('the column sorts, and stays sorted after a reload', async ({ page }) => {
  await page.goto('/Deep/samples/');
  await page.locator('.cols button', { hasText: 'Type' }).click();
  const names = await page.locator('.rows .row .name').allTextContents();
  expect(names.slice(0, 5)).toEqual(['old-camera.avi', 'broken.mp4', 'quiet.mp4', 'walk.mp4', 'walk.en.srt']);
  await page.reload();
  await expect(rows(page).first()).toContainText('old-camera.avi');
});

test('phone: one tap on a chip shows the episodes, a second tap shows all', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 760 });
  await page.goto(SEASON);
  await expect(page.locator('.funnel')).toBeHidden();
  const chip = (name: string) => page.locator('.chip', { hasText: name });
  await chip('Videos').click();
  await expect(rows(page)).toHaveCount(13);
  await expect(chip('Videos')).toHaveAttribute('aria-pressed', 'true');
  await chip('Subtitles').click(); // switches, does not add
  await expect(rows(page)).toHaveCount(37);
  await chip('Subtitles').click();
  await expect(rows(page)).toHaveCount(62);
  await page.goto('/Photos/');
  await expect(rows(page)).toHaveCount(8);
  await expect(page.locator('.chips')).toHaveCount(0); // short folders keep their space
});

test('when everything it shows is gone, the other files come back', async ({ page }) => {
  // The server's answer is faked, so the shared demo folder keeps its files.
  let gone = false;
  await page.route('**/api/ls**', async (r) => {
    const res = await r.fetch();
    const j = await res.json();
    if (gone) j.entries = j.entries.filter((e: { name: string }) => !e.name.endsWith('.srt'));
    await r.fulfill({ response: res, json: j });
  });
  await page.goto(SEASON);
  await expect(rows(page)).toHaveCount(62);
  await page.keyboard.press('t');
  await tick(page, 'Subtitles').click();
  await page.keyboard.press('Escape');
  await expect(rows(page)).toHaveCount(37);
  gone = true;
  await page.keyboard.press('r');
  await expect(rows(page)).toHaveCount(26);
  await expect(page.locator('.only')).toHaveCount(0);
});
