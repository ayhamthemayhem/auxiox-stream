import { expect, test } from '@playwright/test';
import { collectErrors, shot, signIn } from './helpers';

test('setup, browse albums, editions and artists', async ({ page }) => {
	const errors = collectErrors(page);

	await signIn(page);
	await expect(page.getByText('Recently added')).toBeVisible();
	await shot(page, '1-home');

	await page.goto('/albums');
	await expect(page.getByRole('link', { name: /^Hollow Coast/ }).first()).toBeVisible();
	await shot(page, '2-albums');

	// Two editions of Meridian, matched to MusicBrainz and switchable.
	await page
		.getByRole('link', { name: /^Meridian/ })
		.first()
		.click();
	await expect(page.getByRole('heading', { level: 1, name: 'Meridian' })).toBeVisible();
	await expect(
		page.locator('header.head').getByRole('link', { name: 'Vela Quartet' })
	).toBeVisible();
	const editions = page.getByRole('tablist', { name: 'Editions' }).getByRole('tab');
	await expect(editions).toHaveCount(2);
	await editions.filter({ hasText: 'Deluxe Remaster' }).click();
	await expect(editions.filter({ hasText: 'Deluxe Remaster' })).toHaveAttribute(
		'aria-selected',
		'true'
	);
	await expect(page).toHaveURL(/\?edition=/);
	await expect(page.getByRole('heading', { name: /^Disc 2/ })).toBeVisible();
	await expect(page.getByText('Meridian (Live in Oslo)')).toBeVisible();
	await expect(page.getByRole('region', { name: 'Release' })).toContainText('MusicBrainz');
	await shot(page, '3-album');

	// Featured artist split out, AC/DC kept whole.
	await page.goto('/artists');
	await expect(page.getByRole('link', { name: /^AC\/DC/ })).toBeVisible();
	await expect(page.getByRole('link', { name: /^Dax Rowan/ })).toBeVisible();
	await shot(page, '4-artists');
	await page.getByRole('link', { name: /^Dax Rowan/ }).click();
	await expect(page.getByRole('heading', { name: 'Appears on' })).toBeVisible();

	await page.goto('/tracks');
	await expect(page.getByText('Tidewater').first()).toBeVisible();

	expect(errors).toEqual([]);
});

test('admin sees library, jobs and updates', async ({ page }) => {
	await signIn(page);
	await page.goto('/admin');
	await expect(page.getByRole('heading', { name: 'Updates' })).toBeVisible();
	await expect(
		page
			.locator('code')
			.filter({ hasText: /library$/ })
			.first()
	).toBeVisible();
	await expect(page.getByRole('cell', { name: 'library.scan' }).first()).toBeVisible();
	await expect(page.getByText('AC/DC', { exact: true })).toBeVisible();
	// With or without ffmpeg on this machine, the library card says which (SCAN-007).
	await expect(page.getByText(/ffmpeg (is not available|\S+ ·)/).first()).toBeVisible();
	await shot(page, '5-admin');

	await page.goto('/settings');
	await expect(page.getByText('This device')).toBeVisible();
	await shot(page, '6-settings');
});
