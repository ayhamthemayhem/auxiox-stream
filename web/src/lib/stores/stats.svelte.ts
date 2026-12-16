// Library totals for the spec lines under index page titles, reloaded when the library
// changes (live.libraryVersion).
import { api, call, type Schemas } from '#lib/api/client.js';

class Stats {
	value = $state<Schemas['LibraryStats'] | null>(null);
	#version = -1;

	async refresh(version: number) {
		if (version === this.#version) return;
		this.#version = version;
		try {
			this.value = await call(api.GET('/api/v1/library/stats'));
		} catch {
			// The spec line stays empty; the page itself still works.
		}
	}
}

export const stats = new Stats();
