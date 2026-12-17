// M2: metadata and credits. Runs against the in-process fixture world (no real
// MusicBrainz or Discogs requests). Both projects (desktop, mobile) share one server,
// so tests that change data either undo the change or cope with the other project's run.
import { expect, test, type Page } from '@playwright/test';
import {
	MEMBER,
	closePlayer,
	collectErrors,
	ensureMember,
	isMobile,
	shot,
	signIn,
	signInAs
} from './helpers';

async function openAlbum(page: Page, title: string) {
	await page.goto('/albums');
	await page
		.getByRole('link', { name: new RegExp(`^${title}`) })
		.first()
		.click();
	await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
}

test('album page shows every section of §6.7', async ({ page }) => {
	const errors = collectErrors(page);
	await signIn(page);
	await openAlbum(page, 'Hollow Coast');
	// Once the review test has run in the other project, the CD edition has two folders,
	// or (if another edition was accepted) the album has edition tabs: stay on the CD.
	const editionTabs = page.getByRole('tablist', { name: 'Editions' }).getByRole('tab');
	if (await editionTabs.count()) await editionTabs.filter({ hasText: '· CD' }).click();

	// Header: gallery, artist credit, type, years, counts, quality, play and shuffle.
	const head = page.locator('header.head');
	await expect(head.getByRole('link', { name: 'The Lanterns' })).toBeVisible();
	// Type, years, counts and length share one spec line under the title.
	await expect(head).toContainText(/Album · 2011 · 8 tracks · \d+ min/);
	await expect(head).toContainText('FLAC · 16 bit · 44.1 kHz');
	await expect(head.getByRole('button', { name: 'Play', exact: true })).toBeEnabled();
	await expect(head.getByRole('button', { name: 'Shuffle' })).toBeEnabled();
	await head.getByRole('button', { name: /^Show all \d+ images of Hollow Coast$/ }).click();
	const gallery = page.getByRole('dialog', { name: 'Images of Hollow Coast' });
	await expect(gallery).toBeVisible();
	await gallery.getByRole('button', { name: 'Close' }).click();
	await expect(gallery).toBeHidden();

	// 1. Tracklist with expandable track credits.
	const tracks = page.getByRole('region', { name: 'Tracks' });
	await expect(tracks.locator('li[id^="track-"]')).toHaveCount(8);
	// Phones hide the chevron but it still carries the expanded state.
	const more = tracks.getByRole('button', { name: 'Credits for Tidewater', includeHidden: true });
	// Phones open credits from the row's ⋯ menu.
	if (isMobile()) {
		await tracks.getByRole('button', { name: 'More for Tidewater' }).click();
		await page.getByRole('menuitem', { name: 'Show credits' }).click();
	} else await more.click();
	await expect(more).toHaveAttribute('aria-expanded', 'true');
	const trackCredits = page.locator(`#${await more.getAttribute('aria-controls')}`);
	await expect(trackCredits).toContainText('Bass guitar');
	await expect(trackCredits).toContainText('Mae Lund');
	await shot(page, 'm2-album-top');

	// 2. About, with source and licence.
	const about = page.getByRole('region', { name: 'About' });
	await expect(about).toContainText('debut album');
	await expect(about).toContainText('CC BY-SA 4.0');
	await expect(about.getByRole('link', { name: 'Wikipedia' }).first()).toBeVisible();

	// 3. Release facts and Discogs extras.
	const release = page.getByRole('region', { name: 'Release' });
	await expect(release.getByRole('link', { name: 'Driftwood Records' })).toBeVisible();
	await expect(release).toContainText('DW-041');
	await expect(release).toContainText('5060000000417');
	await expect(release).toContainText('From Discogs');
	await expect(release).toContainText('Matrix / Runout');
	await expect(release).toContainText('Recorded in Whitby');

	// 4. Credits by category with track ranges, source labels and studios with dates.
	const credits = page.getByRole('region', { name: 'Credits' });
	await expect(credits.getByRole('heading', { name: 'Performance' })).toBeVisible();
	await expect(credits.getByRole('heading', { name: 'Studios' })).toBeVisible();
	const bass = credits.locator('li', { hasText: 'Bass guitar' });
	await expect(bass).toContainText('Mae Lund');
	await expect(bass).toContainText('(tracks 1–3)');
	// Sources show for every credit when asked.
	await expect(bass.getByText('Discogs')).toHaveCount(0);
	await credits.getByLabel('Show sources').check();
	await expect(bass.getByText('Discogs')).toBeVisible();
	const recorded = credits.locator('li', { hasText: 'Recorded at' });
	await expect(recorded.getByRole('link', { name: 'Saltmarsh Studio' })).toBeVisible();
	await expect(recorded).toContainText('Sep 2010 – Oct 2010');

	// Admins can hide a credit and show it again.
	const vocals = credits.locator('li', { hasText: 'Background vocals' });
	await credits.getByLabel('Edit which credits show').check();
	await vocals.getByRole('button', { name: 'Hide credit: Background vocals, June Hale' }).click();
	await expect(vocals.getByText('hidden', { exact: true })).toBeVisible();
	await vocals.getByRole('button', { name: 'Show credit: Background vocals, June Hale' }).click();
	await expect(vocals.getByText('hidden', { exact: true })).toBeHidden();

	// By person.
	await credits.getByRole('radio', { name: 'By person' }).click();
	await expect(credits.getByRole('radio', { name: 'By person' })).toHaveAttribute(
		'aria-checked',
		'true'
	);
	const mae = credits.locator('li', { has: page.getByRole('link', { name: 'Mae Lund' }) });
	await expect(mae).toContainText('Bass guitar');
	await expect(mae).toContainText('Composer');
	await credits.getByRole('radio', { name: 'By role' }).click();

	// 5. Genres and tags with weights and sources.
	const genres = page.getByRole('region', { name: 'Genres & tags' });
	await expect(genres).toContainText('Indie Folk');
	await expect(genres).toContainText('MusicBrainz');

	// 6. Listener data, global numbers with source, inside About.
	const listeners = page.getByRole('region', { name: 'Listeners' });
	await expect(listeners).toContainText(/1\D?904/);
	await expect(listeners).toContainText('ListenBrainz');

	// 7. Other editions: the ones not in the library are listed on request.
	const editions = page.getByRole('region', { name: 'Other editions' });
	await editions.getByRole('button', { name: /Show all editions/ }).click();
	await expect(editions.locator('#all-editions')).toContainText('Digital Media');

	// 8. Links.
	const links = page.getByRole('region', { name: 'Links' });
	await expect(links.getByRole('link', { name: /^MusicBrainz album/ })).toBeVisible();
	await expect(links.getByRole('link', { name: /^Discogs/ })).toBeVisible();

	// 9. Admin: fix match, refresh, edit fields with revert.
	const admin = page.getByRole('region', { name: 'Admin' });
	// Folded away at the foot of the album; open it first.
	await admin.locator('summary').click();
	await expect(admin.getByRole('link', { name: /Fix match/ }).first()).toHaveAttribute(
		'href',
		/^\/review\//
	);
	await admin.getByRole('button', { name: 'Refresh metadata' }).click();
	await expect(page.getByRole('status').filter({ hasText: 'Metadata refreshed' })).toBeVisible();
	await admin.getByLabel('Field').selectOption({ label: 'Album title' });
	await admin.getByLabel('New value').fill('Hollow Coast (edited)');
	await admin.getByRole('radio', { name: 'Just me' }).check();
	await admin.getByRole('button', { name: 'Save' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Hollow Coast (edited)');
	await admin.getByRole('button', { name: 'Revert Album title' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Hollow Coast');
	await shot(page, 'm2-album-bottom');

	// More by this artist (an artist with several albums).
	await openAlbum(page, 'Stellar Drift');
	await expect(page.getByRole('region', { name: /^More by / })).toContainText('Quiet Rooms');

	// Editions in the library are tabs (Meridian has two).
	await openAlbum(page, 'Meridian');
	await expect(page.getByRole('tablist', { name: 'Editions' }).getByRole('tab')).toHaveCount(2);

	expect(errors).toEqual([]);
});

test('person page: credits by role, play all and the other tabs', async ({ page }) => {
	const errors = collectErrors(page);
	await signIn(page);
	// People only in the credits are listed once the list shows everyone credited.
	await page.goto('/artists');
	await expect(page.getByRole('link', { name: /^The Lanterns/ })).toBeVisible();
	await expect(page.getByRole('link', { name: /^Mae Lund/ })).toBeHidden();
	await page.getByRole('combobox', { name: 'Show' }).selectOption('Everyone credited');
	await expect(page).toHaveURL(/who=all/);
	await page
		.getByRole('navigation', { name: 'Names starting with' })
		.getByRole('link', { name: 'L', exact: true })
		.click();
	await expect(page.getByRole('link', { name: /^AC\/DC/ })).toBeHidden();
	await page.getByRole('link', { name: /^Mae Lund/ }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Mae Lund' })).toBeVisible();
	await expect(page.getByRole('link', { name: 'The Lanterns' }).first()).toBeVisible();

	// With no albums of her own, her page opens on Credits and its Play plays them.
	await expect(page.getByRole('tab', { name: 'Credits' })).toHaveAttribute('aria-selected', 'true');
	await expect(page.getByRole('button', { name: 'Play all credits' })).toBeVisible();
	// One row per release, her roles on it in one line; grouped by role on request.
	const byRelease = page.getByRole('list', { name: 'Credits by release' });
	await expect(byRelease.getByRole('listitem')).toHaveCount(1);
	await expect(byRelease).toContainText(/Bass guitar \(3 of 8\) · Composer \(1 of 8\)/);
	await page.getByRole('combobox', { name: 'Group by' }).selectOption('Role');
	await expect(page.getByRole('region', { name: /^Bass guitar/ })).toBeVisible();

	// Discography: library only by default.
	await page.getByRole('tab', { name: 'Discography' }).click();
	await expect(page).toHaveURL(/tab=discography/);
	await expect(page.getByLabel('In my library only')).toBeChecked();

	await page.getByRole('tab', { name: 'Credits' }).click();
	await expect(page).not.toHaveURL(/tab=/);
	const bass = page.getByRole('region', { name: /^Bass guitar/ });
	await expect(bass).toContainText(/\d+ releases? · \d+ tracks/);
	await expect(bass.getByRole('link', { name: /Hollow Coast/ })).toBeVisible();
	await expect(page.getByRole('region', { name: /^Composer/ })).toBeVisible();

	// Filter by role, then play everything the filter keeps.
	await page.getByRole('combobox', { name: /^Role/ }).selectOption({ label: 'Bass guitar' });
	await expect(page.getByRole('region', { name: /^Composer/ })).toBeHidden();
	await page.getByRole('button', { name: 'Play these', exact: true }).click();

	const bar = page.getByRole('region', { name: 'Now playing' });
	await expect(bar).toContainText('Tidewater');
	await expect(bar).toContainText(/1 of \d+/);
	await expect(page.locator('audio')).toHaveAttribute('src', /^\/api\/v1\/stream\//);
	await shot(page, 'm2-person-credits');
	await bar.getByRole('button', { name: 'Next track' }).click();
	await expect(bar).toContainText('Salt in the Lamps');
	await closePlayer(page);

	// Per-role play button.
	await page.getByRole('button', { name: 'Play all Bass guitar credits' }).click();
	await expect(bar).toContainText('Tidewater');
	await closePlayer(page);

	// Writing: works with recordings in the library.
	await page.getByRole('tab', { name: 'Writing' }).click();
	await expect(page.getByRole('link', { name: 'Cormorant' })).toBeVisible();
	await page.getByRole('button', { name: 'Show recordings' }).first().click();
	await expect(page.getByRole('button', { name: 'Play Cormorant' }).first()).toBeVisible();

	// A group: members, and its photo from Wikimedia Commons with the attribution.
	await page.goto('/artists');
	await page.getByRole('link', { name: /^The Lanterns/ }).click();
	const members = page.getByRole('region', { name: 'Members' });
	await expect(members.getByRole('link', { name: 'Rhys Calder' })).toBeVisible();
	await expect(members.getByRole('link', { name: 'Mae Lund' })).toBeVisible();
	const photo = page.locator('img.photo');
	await expect(photo).toBeVisible();
	await expect
		.poll(() => photo.evaluate((i: HTMLImageElement) => i.naturalWidth))
		.toBeGreaterThan(0);
	await expect(page.getByText(/Example Photographer/).first()).toBeVisible();

	expect(errors).toEqual([]);
});

test('search folds case and scripts, and track hits open their album', async ({ page }) => {
	const errors = collectErrors(page);
	await signIn(page);

	if (!isMobile()) {
		// The search box in the sidebar: grouped results, keyboard driven.
		const box = page.getByRole('combobox', { name: 'Search the library' });
		await box.fill('AKARI HOSHINO');
		const option = page.getByRole('option', { name: /星野アカリ/ });
		await expect(option).toBeVisible();
		await expect(box).toHaveAttribute('aria-expanded', 'true');
		await box.press('ArrowDown');
		await expect(option).toHaveAttribute('aria-selected', 'true');
		await box.press('Enter');
		await expect(page.getByRole('heading', { level: 1, name: '星野アカリ' })).toBeVisible();

		await box.fill('tidewater');
		await page.getByRole('option', { name: /^Tidewater The Lanterns/ }).click();
	} else {
		// On phones, search is a tab of its own.
		await page.getByRole('link', { name: 'Search', exact: true }).click();
		const input = page.getByRole('searchbox', { name: 'Search the library' });
		await input.fill('akari hoshino');
		await expect(page.getByRole('link', { name: /星野アカリ/ })).toBeVisible();
		await expect(page).toHaveURL(/q=akari/);

		await input.fill('tidewater');
		await expect(page.getByRole('heading', { name: 'Tracks' })).toBeVisible();
		await shot(page, 'm2-search');
		await page.getByRole('link', { name: /^Tidewater The Lanterns/ }).click();
	}
	await expect(page).toHaveURL(/\/albums\/[^/?#]+(\?edition=[^#]+)?#track-/);
	await expect(page.getByRole('heading', { level: 1, name: 'Hollow Coast' })).toBeVisible();
	const hash = new URL(page.url()).hash;
	await expect(page.locator(hash)).toContainText('Tidewater');

	expect(errors).toEqual([]);
});

test('review queue: fix a match by hand and accept it', async ({ page }) => {
	const errors = collectErrors(page);
	await signIn(page);
	await page.goto('/review');
	await expect(page.getByRole('heading', { level: 1, name: 'Review matches' })).toBeVisible();
	await expect(page.getByText(/^Matched \d+ of \d+ editions$/)).toBeVisible();

	// Fixture 02 (untagged Hollow Coast) unless the other project accepted it already.
	const items = page.locator('a.item');
	await expect(items.first()).toBeVisible();
	const fixture2 = items.filter({ hasText: '02 Untagged' });
	const item = (await fixture2.count()) ? fixture2 : items.first();
	const folder = (await item.locator('.folder').textContent())?.trim() ?? '';
	expect(folder).not.toBe('');
	await item.click();

	await expect(page.getByRole('region', { name: 'Local files' })).toBeVisible();
	const candidates = page.getByRole('region', { name: 'Candidates' });
	await expect(candidates.getByRole('button', { name: 'Selected' })).toHaveCount(1);
	// Candidate covers come through the server. Hollow Coast's editions have cover art;
	// fixture 12's candidates have none.
	const covers = candidates.locator('li.cand img');
	if (folder.includes('02 Untagged')) await expect(covers.first()).toBeVisible();
	for (const cover of await covers.all()) {
		await expect(cover).toHaveAttribute('src', /^\/api\/v1\/review\//);
		await expect
			.poll(() => cover.evaluate((i: HTMLImageElement) => i.naturalWidth))
			.toBeGreaterThan(0);
	}
	// For Hollow Coast, pick the CD edition (the one already in the library), so the
	// album stays as the other tests expect it.
	const cd = candidates.locator('li.cand').filter({ hasText: '· CD ·' });
	if (await cd.count()) {
		await cd
			.first()
			.getByRole('button', { name: /^Select/ })
			.click();
		await expect(cd.first().getByRole('button', { name: 'Selected' })).toBeVisible();
	}
	await candidates.getByText('Why this score').first().click();
	await expect(candidates.getByRole('columnheader', { name: 'Signal' }).first()).toBeVisible();
	await expect(page.getByRole('heading', { name: /^Track alignment/ })).toBeVisible();

	// Reassign with the list (the accessible alternative to drag and drop), then undo.
	const first = page.getByLabel(/^Track for /).first();
	const second = page.getByLabel(/^Track for /).nth(1);
	const firstValue = await first.inputValue();
	const secondValue = await second.inputValue();
	await first.selectOption(secondValue);
	await expect(second).toHaveValue(firstValue);
	await page.getByRole('button', { name: 'Undo changes' }).click();
	await expect(first).toHaveValue(firstValue);
	if (!isMobile()) {
		// Drag the second file's track onto the first file: the two swap.
		const rows = page.locator('ol.alist > li');
		await rows.nth(1).locator('.chip').dragTo(rows.nth(0));
		await expect(first).toHaveValue(secondValue);
		await expect(second).toHaveValue(firstValue);
		await page.getByRole('button', { name: 'Undo changes' }).click();
		await expect(first).toHaveValue(firstValue);
	}
	await shot(page, 'm2-review-detail');

	await page.getByRole('button', { name: 'Accept this release' }).click();
	await expect(page).toHaveURL(/\/review$/);
	await expect(page.getByRole('status').filter({ hasText: 'is now matched to' })).toBeVisible();
	await expect(page.locator('a.item', { hasText: folder })).toHaveCount(0);

	expect(errors).toEqual([]);
});

test('admin metadata panel: sources, write-only keys and unmapped roles', async ({ page }) => {
	const errors = collectErrors(page);
	await signIn(page);
	await page.goto('/admin');
	await page.getByRole('link', { name: 'Metadata sources' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Metadata sources' })).toBeVisible();
	await expect(page.getByText(/^Matched \d+ of \d+ editions$/)).toBeVisible();
	await expect(page.getByRole('button', { name: 'Match new albums now' })).toBeVisible();

	// Sources with switches and status.
	const sources = page.getByRole('region', { name: 'Sources' });
	await expect(sources.getByRole('switch', { name: 'Use MusicBrainz' })).toBeChecked();
	const wikidata = sources.getByRole('switch', { name: 'Use Wikidata' });
	await wikidata.click();
	await expect(wikidata).not.toBeChecked();
	await wikidata.click();
	await expect(wikidata).toBeChecked();

	// Keys are write-only: the page says where a key comes from, never what it is.
	const keys = page.getByRole('region', { name: 'API keys' });
	const discogs = keys.locator('form', { has: page.getByLabel('Discogs token') });
	await expect(discogs).toContainText('From the config file');
	await expect(discogs.getByLabel('Discogs token')).toHaveValue('');
	await expect(page.getByText('e2e', { exact: true })).toHaveCount(0);

	const lastfm = keys.locator('form', { has: page.getByLabel('Last.fm API key') });
	await expect(lastfm).toContainText('Not set');
	await lastfm.getByLabel('Last.fm API key').fill('not-a-real-key');
	await lastfm.getByRole('button', { name: 'Save' }).click();
	await expect(lastfm).toContainText('Set here');
	await expect(lastfm.getByLabel('Last.fm API key')).toHaveValue('');
	await expect(page.locator('body')).not.toContainText('not-a-real-key');
	await lastfm.getByRole('button', { name: 'Remove' }).click();
	// The house sheet says what removing it does; backing out keeps it.
	const sheet = page.getByRole('dialog', { name: 'Remove the Last.fm API key?' });
	await expect(sheet).toContainText('Sources that need it stop');
	await sheet.getByRole('button', { name: 'Cancel' }).click();
	await expect(lastfm).toContainText('Set here');
	await lastfm.getByRole('button', { name: 'Remove' }).click();
	await sheet.getByRole('button', { name: 'Remove key' }).click();
	await expect(lastfm).toContainText('Not set');

	// Roles the sources use that Auxiox does not know.
	const roles = page.getByRole('region', { name: 'Unmapped roles' });
	await expect(roles.getByRole('cell', { name: 'Cat Wrangler' })).toBeVisible();
	await shot(page, 'm2-metadata');

	expect(errors).toEqual([]);
});

test('members get no admin tools', async ({ page }) => {
	await signIn(page);
	await ensureMember(page);
	await page.context().clearCookies();

	const errors = collectErrors(page);
	await page.goto('/login');
	await signInAs(page, MEMBER);
	await expect(page.getByRole('link', { name: 'Review' })).toHaveCount(0);

	await page.goto('/review');
	await expect(page.getByRole('heading', { name: 'Only admins can review matches' })).toBeVisible();
	await page.goto('/admin');
	await expect(
		page.getByRole('heading', { name: 'Only admins can open Administration' })
	).toBeVisible();

	await openAlbum(page, 'Hollow Coast');
	await expect(page.getByRole('region', { name: 'Credits' })).toBeVisible();
	await expect(page.getByRole('region', { name: 'Admin' })).toHaveCount(0);
	await expect(page.getByRole('button', { name: /^Hide credit/ })).toHaveCount(0);
	await expect(page.getByLabel('Edit which credits show')).toHaveCount(0);

	// 403s from the review API are expected for members; nothing else should fail.
	expect(errors.filter((e) => !e.includes('403'))).toEqual([]);
});
