<script lang="ts">
	import { untrack } from 'svelte';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import { count, duration, longDuration } from '#lib/format.js';
	import { Paged } from '#lib/paged.svelte.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { stats } from '#lib/stores/stats.svelte.js';

	const list = new Paged<Schemas['TrackItem']>((cursor) =>
		call(
			api.GET('/api/v1/library/tracks', {
				params: { query: { limit: 100, ...(cursor ? { cursor } : {}) } }
			})
		)
	);

	$effect(() => {
		void live.libraryVersion;
		// untrack: reset() reads the list state it writes; the effect must not depend on it.
		untrack(() => void list.reset());
	});

	$effect(() => {
		void stats.refresh(live.libraryVersion);
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Tracks</h1>
			<p class="spec">
				{stats.value
					? `${count(stats.value.tracks, 'track')} · ${longDuration(stats.value.total_duration_ms)}`
					: ''}
			</p>
		</div>
	</div>
	{#if list.error}<p class="error">{list.error}</p>{/if}
	{#if list.done && !list.items.length && !list.error}<p class="muted">No tracks yet.</p>{/if}
	<ol class="tracks">
		{#each list.items as t (t.id)}
			<li>
				<a
					class="art"
					href="/albums/{t.album_id}?edition={t.release_id}"
					aria-label={t.release_title}
				>
					<Cover id={t.cover_image_id} title={t.release_title} size={64} />
				</a>
				<div class="main">
					<div class="title">{t.title}</div>
					<div class="small muted sub">
						{#if t.artist_credit}<span>{t.artist_credit}</span><span>·</span>{/if}
						<a class="link" href="/albums/{t.album_id}?edition={t.release_id}">{t.release_title}</a>
					</div>
				</div>
				<span class="len small muted tabular">{duration(t.length_ms)}</span>
			</li>
		{/each}
	</ol>
	<LoadMore more={() => list.more()} done={list.done} loading={list.loading} />
</div>

<style>
	.tracks {
		list-style: none;
		margin: 0;
		padding: 0;
		max-width: 1000px;
	}
	li {
		display: grid;
		grid-template-columns: 44px 1fr auto;
		gap: 0.85rem;
		align-items: center;
		padding: 0.4rem 0.5rem;
		border-radius: var(--radius-sm);
	}
	li:hover {
		background: var(--bg-hover);
	}
	.main {
		min-width: 0;
	}
	.title {
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sub {
		display: flex;
		gap: 0.35rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
