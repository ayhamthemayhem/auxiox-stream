<script lang="ts">
	// An album in a grid: its sleeve, title, artist and year. The cover carries a play
	// square (on hover or focus with a pointer, always on touch) that plays the preferred
	// edition without opening the album. The album that is playing carries the level bars
	// on its sleeve, and its square pauses and resumes.
	import type { Schemas } from '#lib/api/client.js';
	import { albumQueue } from '#lib/albums.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';
	import Playing from './Playing.svelte';

	let { album }: { album: Schemas['AlbumCard'] | Schemas['AlbumSummary'] } = $props();
	const credit = $derived('artist_credit' in album ? (album.artist_credit ?? '') : '');
	const cover = $derived('cover_image_id' in album ? album.cover_image_id : null);
	const editions = $derived('edition_count' in album ? album.edition_count : 1);
	let loading = $state(false);
	const here = $derived(!player.failed && player.current?.album_id === album.id);
	const pause = $derived(here && player.playing);

	async function play() {
		loading = true;
		try {
			const q = await albumQueue(album.id);
			player.play(q.tracks, 0, { label: q.label, href: q.href });
		} catch (e) {
			toast.show(`Couldn't play ${album.title}: ${(e as Error).message ?? e}`);
		} finally {
			loading = false;
		}
	}
</script>

<div class="album" class:here>
	<div class="sleeve">
		<a href="/albums/{album.id}" tabindex="-1" aria-hidden="true">
			<Cover id={cover} title={album.title} />
		</a>
		{#if here}<span class="now"><Playing /></span>{/if}
		<button
			class="play"
			onclick={() => (here ? player.toggle() : play())}
			disabled={loading}
			aria-label="{pause ? 'Pause' : here ? 'Resume' : 'Play'} {album.title}"
		>
			<Icon name={pause ? 'pauseSolid' : 'playSolid'} size={18} />
		</button>
		{#if editions > 1}<span class="editions small">{editions} editions</span>{/if}
	</div>
	<a class="meta" href="/albums/{album.id}">
		<span class="title" title={album.title}>{album.title}</span>
		<span class="sub muted small">
			{#if credit}<span class="artist">{credit}</span>{/if}
			{#if album.year}<span class="year">{album.year}</span>{/if}
		</span>
	</a>
</div>

<style>
	.album {
		display: grid;
		gap: 0.6rem;
		min-width: 0;
	}
	.meta:hover .title {
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
	}
	.sleeve {
		position: relative;
	}
	.sleeve > a {
		display: block;
	}
	/* The play square, bottom right of the sleeve: neutral ink, so the spot violet stays
	   with what is playing; the playing album's square is printed in it. */
	.play {
		position: absolute;
		right: 0.5rem;
		bottom: 0.5rem;
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border: 0;
		background: var(--rail);
		color: var(--fg);
		box-shadow:
			var(--shadow),
			inset 0 0 0 1px var(--border);
		cursor: pointer;
		opacity: 0;
		transform: translateY(4px);
		transition:
			opacity 0.15s,
			transform 0.2s cubic-bezier(0.16, 1, 0.3, 1),
			background-color 0.15s;
	}
	.play:hover {
		background: var(--primary-bg);
		color: var(--primary-fg);
	}
	.album.here .play {
		background: var(--accent);
		color: var(--accent-fg);
	}
	.album.here .play:hover {
		background: var(--accent-hover);
	}
	.album.here .play:active {
		background: var(--accent-pressed);
	}
	.album:hover .play,
	.album.here .play,
	.play:focus-visible {
		opacity: 1;
		transform: none;
	}
	/* The playing album: the level bars on the sleeve's corner. */
	.now {
		position: absolute;
		left: 0.5rem;
		bottom: 0.5rem;
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		background: var(--rail);
	}
	@media (hover: none) {
		.play {
			opacity: 1;
			transform: none;
			width: 40px;
			height: 40px;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.play {
			transform: none;
		}
	}
	/* How many editions: printed on the sleeve's corner, so the artist line keeps its room. */
	.editions {
		position: absolute;
		left: 0;
		top: 0;
		padding: 0.15rem 0.45rem;
		background: var(--rail);
		color: var(--fg);
		font-size: 0.75rem;
		font-weight: 600;
	}
	.meta {
		display: grid;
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
		align-items: center;
		min-width: 0;
	}
	.artist {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	/* The same join as every other spec line: a dot with a word space each side. */
	.year::before {
		content: '·';
		margin: 0 0.3em;
	}
	.artist + .year::before {
		display: inline;
	}
	.sub > .year:first-child::before {
		display: none;
	}
</style>
