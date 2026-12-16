// Typed API client generated from the server's OpenAPI document (API-007).
// Regenerate the types with `scripts/gen-api.sh` after changing the API.
import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema.js';

export type Schemas = components['schemas'];

/** RFC 7807 problem returned by the API. */
export class ApiError extends Error {
	constructor(
		public status: number,
		public title: string,
		public detail?: string | null
	) {
		super(detail || title);
	}
}

let csrfToken: string | null = null;
let onUnauthorized: (() => void) | null = null;

export function setCsrfToken(token: string | null) {
	csrfToken = token;
}

/** Called when a request answers 401 (session expired or revoked). */
export function setUnauthorizedHandler(handler: () => void) {
	onUnauthorized = handler;
}

function cookie(name: string): string | null {
	const match = document.cookie.split('; ').find((c) => c.startsWith(name + '='));
	return match ? decodeURIComponent(match.slice(name.length + 1)) : null;
}

const UNSAFE = new Set(['POST', 'PUT', 'PATCH', 'DELETE']);

const auth: Middleware = {
	onRequest({ request }) {
		// AUTH-004: cookie sessions must echo the CSRF token on state-changing requests.
		if (UNSAFE.has(request.method)) {
			const token = csrfToken ?? cookie('auxiox_csrf');
			if (token) request.headers.set('X-CSRF-Token', token);
		}
		return request;
	},
	onResponse({ response, request }) {
		if (response.status === 401 && !request.url.includes('/auth/')) onUnauthorized?.();
		return response;
	}
};

export const api = createClient<paths>({ baseUrl: '', credentials: 'same-origin' });
api.use(auth);

/** Unwraps an openapi-fetch result: returns data or throws an ApiError. */
export async function call<T>(
	promise: Promise<{ data?: T; error?: unknown; response: Response }>
): Promise<T> {
	const { data, error, response } = await promise;
	if (!response.ok) {
		const p = (error ?? {}) as Partial<Schemas['Problem']>;
		throw new ApiError(response.status, p.title ?? response.statusText, p.detail);
	}
	return data as T;
}

/** URL of a cover or artist image at a given pixel size (served immutable). */
export function imageUrl(id: string | null | undefined, size: 64 | 128 | 256 | 512 | 1024 = 256) {
	return id ? `/api/v1/images/${encodeURIComponent(id)}?size=${size}` : null;
}

/** URL of an audio file's original stream (STR-001); cookie auth, like images. */
export function streamUrl(fileId: string) {
	return `/api/v1/stream/${encodeURIComponent(fileId)}`;
}

/** GET /api/v1/search: grouped results, best group first (§6.10). */
export function searchLibrary(q: string, limit?: number, signal?: AbortSignal) {
	return call(api.GET('/api/v1/search', { params: { query: { q, limit } }, signal }));
}

/** GET /api/v1/review/{id}: files, candidates and alignment (§6.5). */
export function reviewDetail(id: string) {
	return call(api.GET('/api/v1/review/{id}', { params: { path: { id } } }));
}
