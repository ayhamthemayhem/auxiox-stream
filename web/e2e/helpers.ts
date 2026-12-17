import { expect, test, type BrowserContext, type Page } from '@playwright/test';

export const ADMIN = { username: 'admin', password: 'correct horse battery', name: 'Admin' };
export const MEMBER = { username: 'mira', password: 'quiet harbour lamps', name: 'Mira' };

const shots = process.env.AUXIOX_E2E_SHOTS;

export async function shot(page: Page, name: string) {
	if (shots) await page.screenshot({ path: `${shots}/${test.info().project.name}-${name}.png` });
}

type Cookies = Awaited<ReturnType<BrowserContext['cookies']>>;

// The server allows five sign-ins per minute and user (AUTH-005), so each test worker
// signs in once and later tests reuse the session cookies.
let adminCookies: Cookies | null = null;

/** Signs in as the admin; the first run of the suite creates the account. */
export async function signIn(page: Page) {
	if (adminCookies) {
		await page.context().addCookies(adminCookies);
		await page.goto('/');
		await expect(page.getByRole('heading', { level: 1 })).toContainText(ADMIN.name);
		return;
	}
	await page.goto('/');
	await page.waitForURL(/\/(setup|login)$/);
	if (page.url().endsWith('/setup')) {
		await shot(page, '0-setup');
		await page.getByLabel('Username').fill(ADMIN.username);
		await page.getByLabel('Display name').fill(ADMIN.name);
		await page.getByLabel('Password', { exact: true }).fill(ADMIN.password);
		await page.getByLabel('Confirm password').fill(ADMIN.password);
		await page.getByRole('button', { name: 'Create account' }).click();
	} else {
		await shot(page, '0-login');
		await signInAs(page, ADMIN);
	}
	await expect(page.getByRole('heading', { level: 1 })).toContainText(ADMIN.name);
	adminCookies = await page.context().cookies();
}

/** Signs in on the login page with an existing account. */
export async function signInAs(
	page: Page,
	user: { username: string; password: string; name: string }
) {
	if (!page.url().endsWith('/login')) {
		await page.goto('/login');
	}
	await page.getByLabel('Username').fill(user.username);
	await page.getByLabel('Password', { exact: true }).fill(user.password);
	await page.getByRole('button', { name: 'Sign in' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toContainText(user.name);
}

/** Creates the member account through the API with the admin's session (once per run). */
export async function ensureMember(page: Page) {
	const csrf = (await page.context().cookies()).find((c) => c.name === 'auxiox_csrf')?.value ?? '';
	const res = await page.request.post('/api/v1/users', {
		headers: { 'X-CSRF-Token': csrf },
		data: {
			username: MEMBER.username,
			password: MEMBER.password,
			display_name: MEMBER.name,
			role: 'member'
		}
	});
	expect([200, 201, 409]).toContain(res.status());
}

/** Collects page errors and failed console messages (a broken image counts too). */
export function collectErrors(page: Page): string[] {
	const errors: string[] = [];
	page.on('pageerror', (e) => errors.push(e.message));
	page.on('console', (m) => {
		if (m.type() === 'error') errors.push(`${m.text()} (${m.location().url})`);
	});
	return errors;
}

export const isMobile = () => test.info().project.name === 'mobile';

/** Closes the player: its X on wide screens, the ⋯ menu of now playing on phones. */
export async function closePlayer(page: Page) {
	const bar = page.getByRole('region', { name: 'Now playing' });
	if (isMobile()) {
		await bar.getByRole('button', { name: /^Open now playing/ }).click();
		const full = page.getByRole('dialog', { name: 'Now playing' });
		await full.getByRole('button', { name: /^More for / }).click();
		await page.getByRole('menuitem', { name: 'Close player' }).click();
	} else {
		await bar.getByRole('button', { name: 'Close the player' }).click();
	}
	await expect(bar).toBeHidden();
}
