import { defineConfig } from 'vitest/config';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { thirdPartyLicenses } from './third-party-licenses.ts';

// The server (cargo run -p auxiox-server) listens on 8420; `npm run dev` proxies the API to it.
const server = process.env.AUXIOX_DEV_SERVER ?? 'http://127.0.0.1:8420';

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// A single-page app embedded in the server binary (ARCH-001). Every unknown path
			// is answered with index.html by the server.
			adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html', strict: false }),
			// Long-open tabs notice a server update within five minutes.
			version: { pollInterval: 5 * 60 * 1000 }
		}),
		thirdPartyLicenses()
	],
	server: {
		proxy: {
			'/api': { target: server, ws: true, changeOrigin: false },
			'/metrics': server
		}
	},
	test: {
		expect: { requireAssertions: true },
		projects: [
			{
				extends: './vite.config.ts',
				test: {
					name: 'unit',
					environment: 'node',
					include: ['src/**/*.{test,spec}.{js,ts}'],
					exclude: ['src/**/*.svelte.{test,spec}.{js,ts}']
				}
			}
		]
	}
});
