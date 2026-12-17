import { expect, test } from '@playwright/test';
import {
	ADMIN,
	MEMBER,
	collectErrors,
	ensureMember,
	isMobile,
	shot,
	signIn,
	signInAs
} from './helpers';

// Playlists (§4.3): made from an album, added to from a row menu (no duplicates unless asked),
// reordered with the keyboard, an entry taken out and put back with Undo, then shared
// read-only with another listener and made private again.
test('make, fill, reorder and share a playlist', async ({ page, browser }) => {
	const errors = collectErrors(page);
	await signIn(page);
	// Both projects run against one server: each makes its own playlist.
	const name = `Late night ${test.info().project.name} ${Date.now().toString(36)}`;
	const toast = page.locator('.toast');

	await page.goto('/albums');
	await page
		.getByRole('link', { name: /^Hollow Coast/ })
		.first()
		.click();
	if (isMobile()) {
		// Phones keep the hero to Play, Shuffle and ⋯.
		// (Track 8 is also called Hollow Coast: the hero's ⋯ is the one in the header.)
		await page
			.locator('header')
			.getByRole('button', { name: 'More for the album Hollow Coast' })
			.click();
		await page.getByRole('menuitem', { name: 'Add to playlist…' }).click();
	} else {
		await page.getByRole('button', { name: 'Add to playlist' }).click();
	}
	const picker = page.getByRole('dialog', { name: 'Add to playlist' });
	await picker.getByLabel('Name of a new playlist').fill(name);
	await picker.getByRole('button', { name: 'Create', exact: true }).click();
	await expect(toast).toContainText(`Created “${name}” with 8 tracks`);

	// Tidewater is in it already: the picker says so and offers to add it again.
	await page
		.locator('ol.tracklist li')
		.first()
		.getByRole('button', { name: /^More for / })
		.click();
	await page.getByRole('menuitem', { name: 'Add to playlist…' }).click();
	const mine = picker.getByRole('button', { name: new RegExp(`^${name}`) });
	await expect(mine).toContainText('Has it');
	await mine.click();
	await expect(toast).toContainText(`“Tidewater” is already in “${name}”`);
	await expect(toast.getByRole('button', { name: 'Add again' })).toBeVisible();

	await page.goto('/playlists');
	await page
		.getByRole('main')
		.getByRole('link', { name: new RegExp(`^${name}`) })
		.click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
	await expect(page.locator('.kind')).toContainText('Private playlist');
	const rows = page.locator('ol.tracklist .name');
	await expect(rows).toHaveCount(8);
	await expect(rows.first()).toHaveText('Tidewater');

	// Arrow keys on the handle move the entry; the order is saved.
	await page.getByRole('button', { name: 'Move Tidewater: use the arrow keys' }).press('ArrowDown');
	await expect(rows.nth(1)).toHaveText('Tidewater');
	await expect(
		page.getByRole('button', { name: 'Move Tidewater: use the arrow keys' })
	).toBeFocused();
	await page.reload();
	await expect(rows.nth(1)).toHaveText('Tidewater');

	// Take one out, then Undo puts it back in its place.
	await page
		.locator('ol.tracklist li')
		.first()
		.getByRole('button', { name: /^More for / })
		.click();
	await page.getByRole('menuitem', { name: 'Take out of this playlist' }).click();
	await expect(rows).toHaveCount(7);
	await toast.getByRole('button', { name: 'Undo' }).click();
	await expect(rows).toHaveCount(8);
	await expect(rows.first()).toHaveText('Salt in the Lamps');
	await shot(page, '9-playlist');

	// Shared read-only: a member finds it, can play it, cannot change it.
	await page.getByRole('button', { name: `More for the playlist ${name}` }).click();
	await page.getByRole('menuitem', { name: 'Who can see it…' }).click();
	// The radio sits inside its card; the card is what takes the click.
	await page.locator('label.choice', { hasText: 'Shared, read-only' }).click();
	await expect(page.getByRole('radio', { name: /^Shared, read-only/ })).toBeChecked();
	await page.keyboard.press('Escape');
	await expect(page.locator('.kind')).toContainText('Shared, read-only');
	const url = page.url();

	await ensureMember(page);
	const other = await (await browser.newContext()).newPage();
	await signInAs(other, MEMBER);
	await other.goto(url);
	await expect(other.getByRole('heading', { level: 1 })).toHaveText(name);
	await expect(other.locator('.kind')).toContainText(`${ADMIN.name}’s playlist`);
	await expect(other.getByRole('button', { name: 'Play', exact: true })).toBeEnabled();
	await expect(other.locator('[data-handle]')).toHaveCount(0);

	// Private again: gone for the member.
	await page.getByRole('button', { name: `More for the playlist ${name}` }).click();
	await page.getByRole('menuitem', { name: 'Who can see it…' }).click();
	await page.locator('label.choice', { hasText: 'Private' }).click();
	await expect(page.getByRole('radio', { name: /^Private/ })).toBeChecked();
	await page.keyboard.press('Escape');
	await other.reload();
	await expect(other.getByText('isn’t shared with you')).toBeVisible();
	await other.context().close();

	expect(errors).toEqual([]);
});
