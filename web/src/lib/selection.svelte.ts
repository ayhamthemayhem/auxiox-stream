// Select mode for a list of tracks (Tracks, an album's tracklist, a playlist): rows picked
// to play or add together. A click picks or drops one row; Shift+click a run of rows from
// the last one picked.
import { SvelteSet } from 'svelte/reactivity';

export class Selection {
	/** Whether the list is in select mode. */
	on = $state(false);
	readonly ids = new SvelteSet<string>();
	#anchor: number | null = null;

	get size() {
		return this.ids.size;
	}

	has(id: string) {
		return this.ids.has(id);
	}

	/** Picks or drops row `i` of `order` (the list's IDs, in order); with `run`, every row
	 *  from the last one picked to this one goes the same way. */
	pick(order: readonly string[], i: number, run = false) {
		const id = order[i];
		if (id === undefined) return;
		const on = !this.ids.has(id);
		if (run && this.#anchor != null) {
			const [a, b] = this.#anchor < i ? [this.#anchor, i] : [i, this.#anchor];
			for (const x of order.slice(a, b + 1)) {
				if (on) this.ids.add(x);
				else this.ids.delete(x);
			}
		} else if (on) this.ids.add(id);
		else this.ids.delete(id);
		this.#anchor = i;
	}

	clear() {
		this.ids.clear();
		this.#anchor = null;
	}

	toggle() {
		if (this.on) this.stop();
		else this.on = true;
	}

	stop() {
		this.on = false;
		this.clear();
	}
}
