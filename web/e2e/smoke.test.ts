import { expect, test, type Page } from '@playwright/test';

const ADMIN = { username: 'admin', password: 'correct horse battery' };
const shots = process.env.AUXIOX_E2E_SHOTS;

async function shot(page: Page, name: string) {
	if (shots) await page.screenshot({ path: `${shots}/${test.info().project.name}-${name}.png` });
}

async function signIn(page: Page) {
	await page.goto('/');
	// First run creates the admin account; later runs sign in.
	await page.waitForURL(/\/(setup|login)$/);
	if (page.url().endsWith('/setup')) {
		await shot(page, '0-setup');
		await page.getByLabel('Username').fill(ADMIN.username);
		await page.getByLabel('Display name').fill('Admin');
		await page.getByLabel('Password', { exact: true }).fill(ADMIN.password);
		await page.getByLabel('Confirm password').fill(ADMIN.password);
		await page.getByRole('button', { name: 'Create account' }).click();
	} else {
		await shot(page, '0-login');
		await page.getByLabel('Username').fill(ADMIN.username);
		await page.getByLabel('Password', { exact: true }).fill(ADMIN.password);
		await page.getByRole('button', { name: 'Sign in' }).click();
	}
	await expect(page.getByRole('heading', { level: 1 })).toContainText('Admin');
}

test('setup, browse albums, editions and artists', async ({ page }) => {
	const errors: string[] = [];
	page.on('pageerror', (e) => errors.push(e.message));
	page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));

	await signIn(page);
	await expect(page.getByText('Recently added')).toBeVisible();
	await shot(page, '1-home');

	await page.goto('/albums');
	await expect(page.getByRole('link', { name: /Hollow Coast/ }).first()).toBeVisible();
	await shot(page, '2-albums');

	// Two editions of Meridian, switchable.
	await page
		.getByRole('link', { name: /^Meridian/ })
		.first()
		.click();
	await expect(page.getByRole('heading', { level: 1, name: 'Meridian' })).toBeVisible();
	const editions = page.getByRole('tab');
	await expect(editions).toHaveCount(2);
	await editions.filter({ hasText: 'Deluxe Remaster' }).click();
	await expect(page.getByText('Disc 2')).toBeVisible();
	await expect(page.getByText('Meridian (Live in Oslo)')).toBeVisible();
	await shot(page, '3-album');

	// Featured artist split out, AC/DC kept whole.
	await page.goto('/artists');
	await expect(page.getByRole('link', { name: /^AC\/DC/ })).toBeVisible();
	await expect(page.getByRole('link', { name: /^Dax Rowan/ })).toBeVisible();
	await shot(page, '4-artists');
	await page.getByRole('link', { name: /^Dax Rowan/ }).click();
	await expect(page.getByText('Appears on')).toBeVisible();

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
	await shot(page, '5-admin');

	await page.goto('/settings');
	await expect(page.getByText('This device')).toBeVisible();
	await shot(page, '6-settings');
});
