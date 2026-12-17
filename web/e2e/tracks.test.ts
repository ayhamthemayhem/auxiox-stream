import { expect, test } from '@playwright/test';
import { collectErrors, isMobile, shot, signIn } from './helpers';

// The tracks page as a crate (SCAN-009): sort and filter by tempo and key, play from a row.
test('tracks sort and filter by key and tempo, and play from a row', async ({ page }) => {
	const errors = collectErrors(page);
	await signIn(page);

	await page.goto('/tracks');
	await expect(page.getByText('Tidewater').first()).toBeVisible();
	// On phones the filters fold behind a button.
	if (isMobile()) await page.getByRole('button', { name: /^Sort and filter/ }).click();

	await page.getByRole('combobox', { name: 'Sort by' }).selectOption('key');
	await expect(page).toHaveURL(/sort=key/);
	await expect(page.locator('.page-head .spec')).toContainText('by key, then tempo');

	// Every row left is in the chosen key; with "keys that mix", in it or a neighbour. Fixture 1
	// carries a tagger's key on each track; a copy without tags (fixture 2, once matched to
	// the same release) must not hide them.
	await page.getByRole('combobox', { name: 'Key', exact: true }).selectOption('8A');
	await expect(page).toHaveURL(/key=8A/);
	await expect(page.locator('.page-head .spec')).toContainText('8A only');
	await expect(page.locator('ol.tracks .key')).toHaveCount(2);
	await expect(page.locator('ol.tracks')).toContainText('Tidewater');
	for (const k of await page.locator('ol.tracks .key').allTextContents())
		expect(k.trim()).toBe('8A');
	await page.getByLabel('Include keys that mix').check();
	await expect(page).toHaveURL(/mix=1/);
	await expect(page.locator('ol.tracks .key')).toHaveCount(6);
	for (const k of await page.locator('ol.tracks .key').allTextContents()) {
		expect(['7A', '8A', '9A', '8B']).toContain(k.trim());
	}

	await page.getByLabel('Slowest tempo').fill('60');
	await page.getByLabel('Slowest tempo').press('Enter');
	await expect(page).toHaveURL(/bpm_min=60/);
	await expect(page.locator('ol.tracks .key')).toHaveCount(6);
	await shot(page, '7-tracks-filtered');

	await page.getByRole('button', { name: 'Clear filters' }).click();
	await expect(page).not.toHaveURL(/key=|bpm_min=/);
	await expect(page).toHaveURL(/sort=key/);

	await page.getByRole('combobox', { name: 'Sort by' }).selectOption('title');
	await page.getByRole('button', { name: 'Play Tidewater' }).first().click();
	await expect(page.getByRole('region', { name: 'Now playing' })).toContainText('Tidewater');

	expect(errors).toEqual([]);
});
