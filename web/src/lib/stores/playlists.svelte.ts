// Playlists in the PWA: the listener's list (for the sidebar, the picker and the Playlists
// page) and the "Add to playlist" picker, which any track list opens with
// `picker.open(tracks, label)`. Changes go to the server first; the list then takes the
// summary the server answers with, so counts and covers are always the server's.
import { api, call, type Schemas } from '#lib/api/client.js';
import { loadError, type LoadError } from '#lib/load-error.js';

type Track = Schemas['PlayableTrack'];
type Summary = Schemas['PlaylistSummary'];
type Sharing = Schemas['PlaylistSharing'];

/** A new entry ID (OFF-004): a retried request then adds nothing twice, and Undo knows
 *  exactly which entries to take out again. */
export function newItemId(): string {
	return crypto.randomUUID();
}

/** Mine first, then the ones shared with me; each by last change. */
function order(a: Summary, b: Summary): number {
	if (a.is_owner !== b.is_owner) return a.is_owner ? -1 : 1;
	return b.updated_at.localeCompare(a.updated_at);
}

export interface Added {
	result: Schemas['PlaylistItemsAdded'];
	/** The entry IDs that were sent, in order; those skipped as duplicates never existed. */
	itemIds: string[];
}

class Playlists {
	list = $state<Summary[]>([]);
	loaded = $state(false);
	error = $state<LoadError | null>(null);
	#loading: Promise<void> | null = null;

	mine = $derived(this.list.filter((p) => p.is_owner));
	shared = $derived(this.list.filter((p) => !p.is_owner));
	/** The ones the listener may add to: theirs, and those shared as editable. */
	editable = $derived(this.list.filter((p) => p.can_edit));

	get(id: string): Summary | undefined {
		return this.list.find((p) => p.id === id);
	}

	load(): Promise<void> {
		this.#loading ??= call(api.GET('/api/v1/playlists'))
			.then((list) => {
				this.list = [...list].sort(order);
				this.loaded = true;
				this.error = null;
			})
			.catch((e: unknown) => {
				this.error = loadError(e);
			})
			.finally(() => (this.#loading = null));
		return this.#loading;
	}

	/** Loads once; later calls reuse the list. */
	ensure(): Promise<void> {
		return this.loaded ? Promise.resolve() : this.load();
	}

	/** Takes the server's latest summary of one playlist. */
	put(p: Summary) {
		this.list = [...this.list.filter((x) => x.id !== p.id), p].sort(order);
	}

	drop(id: string) {
		this.list = this.list.filter((p) => p.id !== id);
	}

	clear() {
		this.list = [];
		this.loaded = false;
	}

	async create(name: string, tracks: readonly Track[] = [], sharing: Sharing = 'private') {
		const p = await call(
			api.POST('/api/v1/playlists', {
				body: {
					name,
					sharing,
					items: tracks.map((t) => ({ track_id: t.track_id, file_id: t.file_id ?? null }))
				}
			})
		);
		this.put(p);
		return p;
	}

	async update(id: string, body: Schemas['UpdatePlaylist']) {
		const p = await call(api.PATCH('/api/v1/playlists/{id}', { params: { path: { id } }, body }));
		this.put(p);
		return p;
	}

	async delete(id: string) {
		await call(api.DELETE('/api/v1/playlists/{id}', { params: { path: { id } } }));
		this.drop(id);
	}

	/** Adds tracks (each its own copy); `position` inserts instead of appending. */
	async add(
		id: string,
		tracks: readonly { track_id: string; file_id?: string | null; item_id?: string }[],
		opts: { allowDuplicates?: boolean; position?: number } = {}
	): Promise<Added> {
		const items = tracks.map((t) => ({
			track_id: t.track_id,
			file_id: t.file_id ?? null,
			item_id: t.item_id ?? newItemId()
		}));
		const result = await call(
			api.POST('/api/v1/playlists/{id}/items', {
				params: { path: { id } },
				body: {
					items,
					allow_duplicates: opts.allowDuplicates ?? false,
					position: opts.position ?? null
				}
			})
		);
		this.put(result.playlist);
		return { result, itemIds: items.map((i) => i.item_id) };
	}

	async remove(id: string, itemIds: string[]) {
		const p = await call(
			api.POST('/api/v1/playlists/{id}/items/remove', {
				params: { path: { id } },
				body: { item_ids: itemIds }
			})
		);
		this.put(p);
		return p;
	}

	async reorder(id: string, itemIds: string[]) {
		const p = await call(
			api.PUT('/api/v1/playlists/{id}/order', {
				params: { path: { id } },
				body: { item_ids: itemIds }
			})
		);
		this.put(p);
		return p;
	}
}

export const playlists = new Playlists();

class Picker {
	/** The tracks being added. */
	tracks = $state<Track[]>([]);
	/** What they are, for the picker's title: a track or album title, "12 tracks". */
	label = $state('');
	/** A name to offer for a new playlist ("Mixes with Tidewater"). */
	suggest = $state('');
	isOpen = $state(false);

	open(tracks: readonly Track[], label = '', suggest = '') {
		this.tracks = [...tracks];
		this.label = label || (tracks.length === 1 ? tracks[0].title : `${tracks.length} tracks`);
		this.suggest = suggest;
		this.isOpen = true;
		void playlists.ensure();
	}

	close() {
		this.isOpen = false;
	}
}

export const picker = new Picker();
