<script lang="ts">
	import type { Schemas } from '#lib/api/client.js';
	import Cover from './Cover.svelte';

	let { album }: { album: Schemas['AlbumCard'] | Schemas['AlbumSummary'] } = $props();
	const credit = $derived('artist_credit' in album ? (album.artist_credit ?? '') : '');
	const cover = $derived('cover_image_id' in album ? album.cover_image_id : null);
	const editions = $derived('edition_count' in album ? album.edition_count : 1);
</script>

<a class="album" href="/albums/{album.id}">
	<Cover id={cover} title={album.title} />
	<div class="meta">
		<div class="title" title={album.title}>{album.title}</div>
		<div class="sub muted small">
			{#if credit}<span class="artist">{credit}</span>{/if}
			{#if album.year}<span class="year">{album.year}</span>{/if}
			{#if editions > 1}<span class="badge">{editions} editions</span>{/if}
		</div>
	</div>
</a>

<style>
	.album {
		display: grid;
		gap: 0.6rem;
		min-width: 0;
	}
	.album:hover .title {
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
	}
	.meta {
		min-width: 0;
	}
	.title {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sub {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		min-width: 0;
	}
	.artist {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.year::before {
		content: '·';
		margin-right: 0.4rem;
	}
	.artist + .year::before {
		display: inline;
	}
	.sub > .year:first-child::before {
		display: none;
	}
</style>
