<script lang="ts">
	import { untrack } from 'svelte';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import { count } from '#lib/format.js';
	import { Paged } from '#lib/paged.svelte.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { stats } from '#lib/stores/stats.svelte.js';

	const list = new Paged<Schemas['ArtistCard']>((cursor) =>
		call(
			api.GET('/api/v1/library/artists', {
				params: { query: { limit: 100, ...(cursor ? { cursor } : {}) } }
			})
		)
	);

	$effect(() => {
		void stats.refresh(live.libraryVersion);
	});

	$effect(() => {
		void live.libraryVersion;
		// untrack: reset() reads the list state it writes; the effect must not depend on it.
		untrack(() => void list.reset());
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Artists</h1>
			<p class="spec">
				{stats.value ? `${count(stats.value.artists, 'artist')} in the library` : ''}
			</p>
		</div>
	</div>
	{#if list.error}<p class="error">{list.error}</p>{/if}
	{#if list.done && !list.items.length && !list.error}<p class="muted">No artists yet.</p>{/if}
	<div class="artists">
		{#each list.items as a (a.id)}
			<a class="artist" href="/artists/{a.id}">
				<div class="pic"><Cover id={a.image_id} title={a.name} size={128} person /></div>
				<div class="meta">
					<div class="name">{a.name}</div>
					<div class="small muted">
						{a.album_count > 0 ? count(a.album_count, 'album') : count(a.track_count, 'track')}
						{#if a.disambiguation}· {a.disambiguation}{/if}
					</div>
				</div>
			</a>
		{/each}
	</div>
	<LoadMore more={() => list.more()} done={list.done} loading={list.loading} />
</div>

<style>
	.artists {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
		gap: 0.25rem 1rem;
	}
	.artist {
		display: flex;
		align-items: center;
		gap: 0.85rem;
		padding: 0.5rem;
		border-radius: var(--radius);
		min-width: 0;
	}
	.artist:hover {
		background: var(--bg-hover);
	}
	.pic {
		width: 52px;
		flex-shrink: 0;
	}
	.meta {
		min-width: 0;
	}
	.name {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
