import { defineConfig, devices } from '@playwright/test';

// End-to-end tests run against a real Auxiox server that serves the built PWA and has
// scanned the fixture library. `scripts/e2e.sh` prepares and starts one.
export default defineConfig({
	testDir: 'e2e',
	fullyParallel: false,
	workers: 1,
	retries: process.env.CI ? 1 : 0,
	reporter: process.env.CI ? 'github' : 'list',
	use: {
		baseURL: process.env.AUXIOX_E2E_URL ?? 'http://127.0.0.1:18420',
		trace: 'retain-on-failure'
	},
	projects: [
		{ name: 'desktop', use: { ...devices['Desktop Chrome'] } },
		{ name: 'mobile', use: { ...devices['Pixel 7'] } }
	]
});
