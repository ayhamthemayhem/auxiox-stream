<script lang="ts">
	// A playlist in a grid: its 2×2 sleeve with the play square, its name, and a spec line
	// (how many tracks, how long; whose, when someone shared it).
	import type { Schemas } from '#lib/api/client.js';
	import { count, longDuration } from '#lib/format.js';
	import { playlistQueue, playlistSpec } from '#lib/playlists.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import Icon from './Icon.svelte';
	import Playing from './Playing.svelte';
	import PlaylistCover from './PlaylistCover.svelte';

	let { playlist: p }: { playlist: Schemas['PlaylistSummary'] } = $props();
	let loading = $state(false);
	const here = $derived(player.inContext(`/playlists/${p.id}`));
	const pause = $derived(here && player.playing);
	const playable = $derived(p.track_count > p.missing_count);
	const spec = $derived(
		[
			p.is_owner ? (p.sharing === 'private' ? '' : 'Shared') : p.owner.display_name,
			playlistSpec(p, count, longDuration)
		]
			.filter(Boolean)
			.join(' · ')
	);

	async function play() {
		loading = true;
		try {
			const q = await playlistQueue(p.id);
			player.play(q.tracks, 0, { label: q.label, href: q.href });
		} catch (e) {
			toast.show(`Couldn't play ${p.name}: ${(e as Error).message ?? e}`);
		} finally {
			loading = false;
		}
	}
</script>

<div class="playlist" class:here>
	<div class="sleeve">
		<a href="/playlists/{p.id}" tabindex="-1" aria-hidden="true">
			<PlaylistCover ids={p.cover_image_ids} title={p.name} />
		</a>
		{#if playable}
			{#if here}<span class="now"><Playing /></span>{/if}
			<button
				class="play"
				onclick={() => (here ? player.toggle() : play())}
				disabled={loading}
				aria-label="{pause ? 'Pause' : here ? 'Resume' : 'Play'} {p.name}"
			>
				<Icon name={pause ? 'pauseSolid' : 'playSolid'} size={18} />
			</button>
		{/if}
	</div>
	<a class="meta" href="/playlists/{p.id}">
		<span class="title" title={p.name}>{p.name}</span>
		<span class="sub muted small tabular">{spec}</span>
	</a>
</div>

<style>
	.playlist {
		display: grid;
		gap: 0.6rem;
		min-width: 0;
	}
	.meta:hover .title {
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
	}
	/* The sleeve lifts a little toward the pointer. */
	.sleeve {
		position: relative;
		transition: transform var(--t-open) var(--ease-out);
	}
	.playlist:hover .sleeve {
		transform: translateY(-3px);
	}
	.sleeve > a {
		display: block;
	}
	.play {
		position: absolute;
		right: 0.5rem;
		bottom: 0.5rem;
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border: 1px solid var(--edge);
		border-radius: 50%;
		background: var(--glass-bar);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		color: var(--fg);
		box-shadow: var(--sheen), var(--shadow);
		cursor: pointer;
		opacity: 0;
		transform: translateY(6px) scale(0.92);
		transition:
			opacity 0.15s,
			transform var(--t-open) var(--ease-out),
			background-color 0.15s;
	}
	.play:hover {
		background: var(--primary-bg);
		color: var(--primary-fg);
	}
	.playlist.here .play {
		background: var(--accent);
		color: var(--accent-fg);
	}
	.playlist.here .play:hover {
		background: var(--accent-hover);
	}
	.playlist:hover .play,
	.playlist.here .play,
	.play:focus-visible {
		opacity: 1;
		transform: none;
	}
	/* The playing playlist: the level bars on the sleeve's corner. */
	.now {
		position: absolute;
		left: 0.5rem;
		bottom: 0.5rem;
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border-radius: 50%;
		background: var(--glass-bar);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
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
		.play,
		.playlist:hover .sleeve {
			transform: none;
		}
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
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
