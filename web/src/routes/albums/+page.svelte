<script lang="ts">
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import { Paged } from '#lib/paged.svelte.js';
	import { count } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { stats } from '#lib/stores/stats.svelte.js';

	type Sort = Schemas['AlbumSort'];
	const SORTS: { value: Sort; label: string }[] = [
		{ value: 'title', label: 'Title' },
		{ value: 'artist', label: 'Artist' },
		{ value: 'year', label: 'Year' },
		{ value: 'added', label: 'Recently added' }
	];

	const sort = $derived((page.url.searchParams.get('sort') as Sort) || 'title');
	const sortLabel = $derived(SORTS.find((s) => s.value === sort)?.label ?? 'Title');

	$effect(() => {
		void stats.refresh(live.libraryVersion);
	});

	const list = new Paged<Schemas['AlbumCard']>((cursor) =>
		call(
			api.GET('/api/v1/library/release-groups', {
				params: { query: { sort, limit: 60, ...(cursor ? { cursor } : {}) } }
			})
		)
	);

	$effect(() => {
		void sort;
		void live.libraryVersion;
		// untrack: reset() reads the list state it writes; the effect must not depend on it.
		untrack(() => void list.reset());
	});

	function setSort(e: Event) {
		const value = (e.currentTarget as HTMLSelectElement).value;
		void goto(`/albums?sort=${value}`, { replace: true, reset: false });
	}
</script>

<PageTitle value="Albums" />

<div class="page">
	<div class="page-head">
		<div>
			<h1>Albums</h1>
			<p class="spec">
				{stats.value ? `${count(stats.value.albums, 'album')} · ` : ''}sorted by {sortLabel.toLowerCase()}
			</p>
		</div>
		<label class="sort small muted">
			Sort by
			<select class="input" value={sort} onchange={setSort}>
				{#each SORTS as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
			</select>
		</label>
	</div>

	{#if list.done && !list.items.length && !list.error}
		<p class="muted">No albums yet.</p>
	{/if}

	<div class="grid">
		{#each list.items as album (album.id)}
			<AlbumCard {album} />
		{/each}
	</div>
	<LoadMore more={() => list.more()} done={list.done} loading={list.loading} />
	{#if list.error}
		<LoadFailed what="the albums" error={list.error} onretry={() => list.retry()} />
	{/if}
</div>

<style>
	.sort {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-weight: 600;
	}
	.sort select {
		width: auto;
		padding: 0.4rem 0.6rem;
	}
</style>
