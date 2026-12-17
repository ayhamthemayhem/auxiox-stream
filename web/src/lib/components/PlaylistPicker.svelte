<script lang="ts">
	// "Add to playlist": opened from any track menu, album page or the player with
	// `picker.open(tracks, label)`. Name a new playlist, or pick one of yours (or one shared
	// as editable); the latest changed come first. Tracks already in it are not added twice
	// unless asked ("Add again"), each playlist says if it has them already, and every
	// addition can be undone from the toast.
	import { goto } from '$app/navigation';
	import { api, call } from '#lib/api/client.js';
	import { count } from '#lib/format.js';
	import { picker, playlists } from '#lib/stores/playlists.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import Icon from './Icon.svelte';
	import PlaylistCover from './PlaylistCover.svelte';
	import Sheet from './Sheet.svelte';

	let name = $state('');
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);

	$effect(() => {
		if (picker.isOpen) {
			name = picker.suggest;
			error = null;
		}
	});

	const what = $derived(
		picker.tracks.length === 1 ? `“${picker.label}”` : count(picker.tracks.length, 'track')
	);
	/** The sheet's line: what is being added, by name ("Half Light · 3 tracks"). */
	const named = $derived(
		picker.tracks.length > 1 && picker.label && picker.label !== what
			? `${picker.label} · ${what}`
			: what
	);

	/** How many of the tracks each playlist holds already, for its mark. */
	let holds = $state<Record<string, number>>({});
	$effect(() => {
		if (!picker.isOpen) return;
		const ids = Array.from(new Set(picker.tracks.map((t) => t.track_id)));
		const total = ids.length;
		const c = new AbortController();
		holds = {};
		call(api.POST('/api/v1/playlists/containing', { body: { track_ids: ids }, signal: c.signal }))
			.then((rows) => {
				holds = Object.fromEntries(rows.map((r) => [r.playlist_id, Math.min(r.tracks, total)]));
			})
			// The mark is a help, not a step: without it adding still works.
			.catch(() => {});
		return () => c.abort();
	});
	const unique = $derived(new Set(picker.tracks.map((t) => t.track_id)).size);

	function hasLine(n: number | undefined) {
		if (!n) return '';
		if (unique === 1) return 'Has it';
		return n >= unique ? 'Has them all' : `Has ${n} of ${unique}`;
	}

	function undo(id: string, itemIds: string[], to: string) {
		return {
			label: 'Undo',
			run: () => {
				playlists
					.remove(id, itemIds)
					.then(() => toast.show(`Took ${what} out of ${to} again`))
					.catch((e: unknown) => toast.show(`Couldn't undo: ${message(e)}`));
			}
		};
	}

	function specOf(p: (typeof playlists.list)[number]) {
		const whose = p.is_owner
			? p.sharing === 'private'
				? ''
				: 'Shared'
			: `${p.owner.display_name}’s`;
		return [count(p.track_count, 'track'), whose].filter(Boolean).join(' · ');
	}

	function message(e: unknown) {
		return e instanceof Error ? e.message : String(e);
	}

	async function addTo(id: string, title: string, allowDuplicates = false) {
		const tracks = picker.tracks;
		const label = what;
		busy = id;
		error = null;
		try {
			const { result, itemIds } = await playlists.add(id, tracks, { allowDuplicates });
			picker.close();
			const to = `“${title}”`;
			if (result.added === 0 && result.skipped_duplicates > 0) {
				toast.show(
					tracks.length === 1 ? `${label} is already in ${to}` : `They're all in ${to} already`,
					{ label: 'Add again', run: () => void addAgain(id, title, tracks, label) }
				);
			} else if (result.skipped_duplicates > 0) {
				toast.show(
					`Added ${count(result.added, 'track')} to ${to}; ${result.skipped_duplicates} were in it already`,
					undo(id, itemIds, to)
				);
			} else {
				toast.show(`Added ${label} to ${to}`, undo(id, itemIds, to));
			}
		} catch (e) {
			error = `Couldn't add to “${title}”: ${message(e)}`;
		} finally {
			busy = null;
		}
	}

	/** "Add again": the same tracks, duplicates allowed (the picker is closed by then). */
	async function addAgain(id: string, title: string, tracks: typeof picker.tracks, label: string) {
		try {
			const { itemIds } = await playlists.add(id, tracks, { allowDuplicates: true });
			toast.show(`Added ${label} to “${title}” again`, undo(id, itemIds, `“${title}”`));
		} catch (e) {
			toast.show(`Couldn't add to “${title}”: ${message(e)}`);
		}
	}

	async function create(e: SubmitEvent) {
		e.preventDefault();
		const title = name.trim();
		if (!title) return;
		const label = what;
		busy = 'new';
		error = null;
		try {
			const p = await playlists.create(title, picker.tracks);
			picker.close();
			toast.show(`Created “${p.name}” with ${label}`, {
				label: 'Open',
				run: () => void goto(`/playlists/${p.id}`)
			});
		} catch (e) {
			error = `Couldn't make the playlist: ${message(e)}`;
		} finally {
			busy = null;
		}
	}
</script>

<Sheet bind:open={picker.isOpen} label="Add to playlist">
	<p class="what small muted">{named}</p>

	<form class="new" onsubmit={create}>
		<label class="sr-only" for="new-playlist">Name of a new playlist</label>
		<input
			id="new-playlist"
			class="input"
			placeholder="New playlist"
			maxlength="200"
			autocomplete="off"
			bind:value={name}
		/>
		<button class="btn primary" disabled={!name.trim() || !!busy}>
			{busy === 'new' ? 'Creating…' : 'Create'}
		</button>
	</form>

	{#if error}<p class="error small" role="alert">{error}</p>{/if}

	{#if playlists.editable.length}
		<ul class="lists" aria-label="Your playlists">
			{#each playlists.editable as p (p.id)}
				<li>
					<button class="row" disabled={!!busy} onclick={() => addTo(p.id, p.name)}>
						<span class="art">
							<PlaylistCover ids={p.cover_image_ids} title={p.name} size={64} />
						</span>
						<span class="txt">
							<span class="name">{p.name}</span>
							<span class="spec small muted tabular">{specOf(p)}</span>
						</span>
						{#if busy === p.id}
							<span class="small muted">Adding…</span>
						{:else if holds[p.id]}
							<span class="has small"><Icon name="check" size={16} />{hasLine(holds[p.id])}</span>
						{/if}
					</button>
				</li>
			{/each}
		</ul>
	{:else if !playlists.loaded && !playlists.error}
		<p class="small muted">Loading your playlists…</p>
	{:else if playlists.error}
		<p class="small muted">
			Couldn't load your playlists. <button class="link" onclick={() => playlists.load()}>
				Try again
			</button>
		</p>
	{:else}
		<p class="small muted">No playlists yet. Name one above to start it with {what}.</p>
	{/if}
</Sheet>

<style>
	.what {
		margin: 0 0 0.9rem;
	}
	.new {
		display: flex;
		gap: 0.5rem;
		margin-bottom: 1rem;
	}
	.new .input {
		flex: 1;
		min-width: 0;
	}
	.error {
		color: var(--danger);
		margin: -0.4rem 0 0.8rem;
	}
	.lists {
		list-style: none;
		margin: 0 -0.5rem;
		padding: 0;
		display: grid;
		gap: 2px;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		width: 100%;
		min-height: 56px;
		padding: 0.4rem 0.5rem;
		border-radius: var(--r-sm);
		text-align: left;
		background: none;
		border: 0;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	.row:hover:not(:disabled) {
		background: var(--bg-hover);
	}
	.row:disabled {
		cursor: default;
		opacity: 0.6;
	}
	.art {
		flex: none;
		width: 44px;
	}
	.txt {
		display: grid;
		min-width: 0;
		flex: 1;
	}
	.name {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.has {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		color: var(--fg-muted);
	}
	.link {
		background: none;
		border: 0;
		padding: 0;
		color: var(--fg);
		text-decoration: underline;
		font: inherit;
		cursor: pointer;
	}
</style>
