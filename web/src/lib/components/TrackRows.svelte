<script lang="ts">
	// Tracks from different albums in one list, with the Tracks page's row: the cover plays
	// it, the title and "artist · album", key and tempo when known, time, and the track's ⋯.
	// Used where a list is not one edition's tracklist (a work's recordings).
	import type { Schemas } from '#lib/api/client.js';
	import { duration, listBpm } from '#lib/format.js';
	import { canPlayTrack } from '#lib/playable.js';
	import { player, type PlayContext } from '#lib/stores/player.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';
	import KeyCell from './KeyCell.svelte';
	import Playing from './Playing.svelte';
	import TrackMenu from './TrackMenu.svelte';

	let {
		tracks,
		context = null,
		label = 'Tracks'
	}: {
		tracks: Schemas['PlayableTrack'][];
		context?: PlayContext | null;
		/** What the list is, for screen readers: "Recordings of Hollow Coast". */
		label?: string;
	} = $props();

	const tuned = $derived(tracks.some((t) => t.file?.key || t.file?.tempo));
</script>

<div class="cols small" class:tuned aria-hidden="true">
	<span></span><span>Title</span>{#if tuned}<span class="key">Key</span><span class="num bpm">
			BPM
		</span>{/if}<span class="num">Time</span><span></span>
</div>
<ol class="rows" class:tuned aria-label={label}>
	{#each tracks as t, i (t.track_id)}
		{@const playing = player.isCurrent(t.track_id)}
		<li class:playing class:off={!canPlayTrack(t)}>
			<button
				class="art"
				onclick={() => player.playOrToggle(tracks, i, context)}
				disabled={!canPlayTrack(t)}
				aria-label={playing && player.playing ? `Pause ${t.title}` : `Play ${t.title}`}
			>
				<Cover id={t.cover_image_id} title={t.release_title} size={64} />
				<span class="glyph" aria-hidden="true">
					{#if playing}<Playing />{:else}<Icon name="playSolid" size={16} />{/if}
				</span>
			</button>
			<div class="main">
				<div class="title">{t.title}</div>
				<div class="small muted sub">
					{#if t.artist_credit}{t.artist_credit}<span class="sep">·</span>{/if}<a
						class="link"
						href="/albums/{t.album_id}?edition={t.release_id}#track-{t.track_id}"
					>
						{t.release_title}
					</a>
				</div>
			</div>
			{#if tuned}
				<span class="key"><KeyCell file={t.file} /></span>
				<span class="num tabular muted bpm">{listBpm(t.file?.tempo?.bpm)}</span>
			{/if}
			<span class="num small muted tabular">{duration(t.length_ms)}</span>
			{#if t.file_id}<TrackMenu tracks={[t]} label={t.title} />{:else}<span></span>{/if}
		</li>
	{/each}
</ol>

<style>
	.cols,
	li {
		display: grid;
		grid-template-columns: 44px minmax(0, 1fr) 3rem 2rem;
		gap: 0.85rem;
		align-items: center;
	}
	.cols.tuned,
	.tuned li {
		grid-template-columns: 44px minmax(0, 1fr) 2.5rem 3rem 3rem 2rem;
	}
	.cols {
		padding: 0 0.5rem 0.45rem;
		border-bottom: 1px solid var(--border);
		color: var(--fg-muted);
		font-weight: 600;
		font-size: 0.78rem;
	}
	.num {
		text-align: right;
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		padding: 0.4rem 0.5rem;
		border-bottom: 1px solid var(--border);
	}
	li:hover,
	li:has(:focus-visible) {
		background: var(--bg-hover);
	}
	li.playing {
		background: var(--bg-elev);
	}
	li.playing .title {
		color: var(--accent-ink);
	}
	li.off .title {
		color: var(--fg-muted);
	}
	.art {
		position: relative;
		display: block;
		width: 44px;
		padding: 0;
		border: 0;
		background: none;
		cursor: pointer;
	}
	.art:disabled {
		cursor: default;
	}
	.art:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.glyph {
		position: absolute;
		inset: 0;
		display: none;
		place-items: center;
		background: color-mix(in srgb, var(--rail) 70%, transparent);
		color: var(--accent-ink);
	}
	li:not(.off):hover .glyph,
	.art:focus-visible .glyph,
	li.playing .glyph {
		display: grid;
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
	.sep {
		margin: 0 0.3em;
	}
	.sub {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	li .key {
		font-weight: 600;
		font-size: 0.85rem;
	}
	/* Phones: cover, title, time, menu. */
	@media (max-width: 760px) {
		.cols,
		li,
		.cols.tuned,
		.tuned li {
			grid-template-columns: 44px minmax(0, 1fr) 3rem auto;
			gap: 0.6rem;
		}
		.key,
		.bpm {
			display: none;
		}
	}
</style>
