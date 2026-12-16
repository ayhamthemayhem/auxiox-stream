// Infinite list over the API's cursor pagination (API-003).
export class Paged<T> {
	items = $state<T[]>([]);
	done = $state(false);
	loading = $state(false);
	error = $state<string | null>(null);
	#cursor: string | null = null;
	#generation = 0;

	constructor(
		private fetchPage: (
			cursor: string | null
		) => Promise<{ items: T[]; next_cursor?: string | null }>
	) {}

	/** Starts over (sort changed, library changed). */
	async reset() {
		this.#generation++;
		this.#cursor = null;
		this.done = false;
		this.loading = false;
		this.error = null;
		this.items = [];
		await this.more();
	}

	async more() {
		if (this.loading || this.done) return;
		const gen = this.#generation;
		this.loading = true;
		try {
			const page = await this.fetchPage(this.#cursor);
			if (gen !== this.#generation) return;
			this.items = [...this.items, ...page.items];
			this.#cursor = page.next_cursor ?? null;
			this.done = !this.#cursor;
		} catch (e) {
			if (gen === this.#generation) {
				this.error = String((e as Error).message ?? e);
				this.done = true;
			}
		} finally {
			if (gen === this.#generation) this.loading = false;
		}
	}
}
