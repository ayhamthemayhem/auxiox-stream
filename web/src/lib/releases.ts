// Release details for now playing's liner note: fetched once per edition while the app is
// open, so skipping back and forth through an album asks the server once.
import { api, call, type Schemas } from './api/client';

const KEEP = 30;
const cache = new Map<string, Promise<Schemas['ReleaseDetail']>>();

/** The release, from the cache when it was asked for before; a failed load is not kept. */
export function releaseDetail(id: string): Promise<Schemas['ReleaseDetail']> {
	let p = cache.get(id);
	if (p) {
		// Most recently used last, so the oldest goes first.
		cache.delete(id);
		cache.set(id, p);
		return p;
	}
	p = call(api.GET('/api/v1/library/releases/{id}', { params: { path: { id } } }));
	cache.set(id, p);
	p.catch(() => cache.delete(id));
	while (cache.size > KEEP) cache.delete(cache.keys().next().value!);
	return p;
}
