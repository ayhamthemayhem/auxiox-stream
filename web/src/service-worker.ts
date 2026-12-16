/// <reference no-default-lib="true"/>
/// <reference lib="esnext" />
/// <reference lib="webworker" />
/// <reference types="@sveltejs/kit" />
// App-shell service worker. Caches the built app per version so the PWA starts fast
// and survives a flaky connection; cover images are cached because their URLs are
// immutable. API responses are never cached here (offline mode is M4).
import { version } from '$app/env';
import { assets, immutable } from '$app/manifest';
import { self as sw } from '$app/service-worker';

const SHELL = `shell-${version}`;
const IMAGES = 'images-v1';
const IMAGE_LIMIT = 1500;
// Manifest paths are relative to the base path ('/').
const abs = (p: string) => (p.startsWith('/') ? p : '/' + p);
const ASSETS = [...immutable.map((f) => abs(f.path)), ...assets.map((f) => abs(f.path)), '/'];

sw.addEventListener('install', (event) => {
	event.waitUntil(
		caches
			.open(SHELL)
			.then((cache) => cache.addAll(ASSETS))
			.then(() => sw.skipWaiting())
	);
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		(async () => {
			for (const key of await caches.keys()) {
				if (key !== SHELL && key !== IMAGES) await caches.delete(key);
			}
			await sw.clients.claim();
		})()
	);
});

async function trimImages() {
	const cache = await caches.open(IMAGES);
	const keys = await cache.keys();
	for (const k of keys.slice(0, Math.max(0, keys.length - IMAGE_LIMIT))) await cache.delete(k);
}

sw.addEventListener('fetch', (event) => {
	const req = event.request;
	if (req.method !== 'GET') return;
	const url = new URL(req.url);
	if (url.origin !== sw.location.origin) return;

	// Covers: cache first (the URL changes when the image does).
	if (url.pathname.startsWith('/api/v1/images/')) {
		event.respondWith(
			(async () => {
				const cache = await caches.open(IMAGES);
				const hit = await cache.match(req);
				if (hit) return hit;
				const res = await fetch(req);
				if (res.ok) {
					await cache.put(req, res.clone());
					void trimImages();
				}
				return res;
			})()
		);
		return;
	}

	if (url.pathname.startsWith('/api/') || url.pathname === '/metrics') return;

	// Built assets: from the versioned cache.
	if (ASSETS.includes(url.pathname)) {
		event.respondWith(caches.match(url.pathname).then((hit) => hit ?? fetch(req)));
		return;
	}

	// Page navigations: network first, the cached shell when offline.
	if (req.mode === 'navigate') {
		event.respondWith(fetch(req).catch(async () => (await caches.match('/')) ?? Response.error()));
	}
});
