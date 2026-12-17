<script lang="ts">
	// Now playing on a phone, the whole screen: the cover large, the file's real format, a
	// seek bar big enough for a thumb, the transport, and the queue below. Opened by tapping
	// the mini player.
	import { duration, formatLine, keyTitle, mixLine } from '#lib/format.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';
	import QueuePanel from './QueuePanel.svelte';

	let { onclose }: { onclose: () => void } = $props();

	const t = $derived(player.current);
	const total = $derived(Math.max(player.duration, player.position));
	const pct = $derived(total > 0 ? (player.position / total) * 100 : 0);
	const fmt = $derived(formatLine(t?.file));
	const mix = $derived(mixLine(t?.file));
	const albumHref = $derived(
		t?.album_id ? `/albums/${t.album_id}?edition=${t.release_id}#track-${t.track_id}` : null
	);

	function closePlayer() {
		onclose();
		player.close();
	}
</script>

{#if t}
	<div class="full">
		<div class="top">
			<button class="icon-btn" onclick={onclose} aria-label="Close now playing">
				<Icon name="chevron" size={22} />
			</button>
			<span class="small muted from">
				{#if player.context}Playing from {player.context.label}{:else}Now playing{/if}
			</span>
			<span class="icon-btn" aria-hidden="true"></span>
		</div>

		<div class="art"><Cover id={t.cover_image_id} title={t.release_title} size={1024} /></div>

		<div class="meta">
			<h2 class="title">
				{#if albumHref}<a href={albumHref} onclick={onclose}>{t.title}</a>{:else}{t.title}{/if}
			</h2>
			<p class="muted artist">
				{#if t.artist_id && t.artist_credit}<a href="/artists/{t.artist_id}" onclick={onclose}>
						{t.artist_credit}
					</a>{:else}{t.artist_credit ?? ''}{/if}
			</p>
			{#if player.error}
				<p class="error small" role="status">{player.error}</p>
			{:else}
				<p class="spec-line small">
					{#if fmt}<span class="fmt">{fmt}</span>{/if}
					{#if mix}<span class="mix muted" title={keyTitle(t.file)}>{mix}</span>{/if}
				</p>
			{/if}
		</div>

		<div class="pos">
			<input
				class="seek"
				type="range"
				min="0"
				max={Math.max(1, Math.round(total))}
				step="1"
				value={Math.round(player.position)}
				style:--pct="{pct}%"
				oninput={(e) => player.seek(Number(e.currentTarget.value))}
				aria-label="Position"
				aria-valuetext="{duration(player.position * 1000)} of {duration(total * 1000)}"
			/>
			<div class="times small muted tabular">
				<span>{duration(player.position * 1000)}</span>
				<span>{duration(total * 1000)}</span>
			</div>
		</div>

		<div class="controls">
			<button class="icon-btn big" onclick={() => player.prev()} aria-label="Previous track">
				<Icon name="prev" size={26} />
			</button>
			<button
				class="play"
				onclick={() => player.toggle()}
				aria-label={player.playing ? 'Pause' : 'Play'}
			>
				<Icon name={player.playing ? 'pauseSolid' : 'playSolid'} size={28} />
			</button>
			<button
				class="icon-btn big"
				onclick={() => player.next()}
				disabled={!player.hasNext}
				aria-label="Next track"
			>
				<Icon name="next" size={26} />
			</button>
		</div>

		<div class="actions">
			<button class="btn" onclick={() => picker.open([t], t.title)}>
				<Icon name="playlistAdd" size={18} /> Add to playlist
			</button>
			<button class="btn" onclick={closePlayer}>
				<Icon name="x" size={18} /> Close player
			</button>
		</div>

		<div class="queue">
			<QueuePanel onnavigate={onclose} nowPlaying={false} />
		</div>
	</div>
{/if}

<style>
	.full {
		display: grid;
		gap: 1.1rem;
		padding: 0.5rem 1.25rem calc(2rem + env(safe-area-inset-bottom));
		max-width: 520px;
		margin: 0 auto;
	}
	.top {
		display: grid;
		grid-template-columns: 44px minmax(0, 1fr) 44px;
		align-items: center;
		padding-top: env(safe-area-inset-top);
	}
	.from {
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.icon-btn {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border: 0;
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.icon-btn:disabled {
		opacity: 0.35;
	}
	.icon-btn.big {
		width: 56px;
		height: 56px;
		color: var(--fg);
	}
	.art {
		width: 100%;
	}
	.meta {
		display: grid;
		gap: 0.2rem;
	}
	.title {
		font-size: 1.5rem;
		letter-spacing: -0.02em;
	}
	.artist,
	.spec-line {
		margin: 0;
	}
	.spec-line {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.75rem;
		margin-top: 0.3rem;
	}
	.fmt {
		color: var(--accent-ink);
		font-weight: 600;
	}
	.mix {
		font-weight: 600;
	}
	.seek {
		width: 100%;
		height: 28px;
		margin: 0;
		background: transparent;
		appearance: none;
		-webkit-appearance: none;
		cursor: pointer;
	}
	.seek::-webkit-slider-runnable-track {
		height: 4px;
		background: linear-gradient(to right, var(--accent) var(--pct), var(--bg-lift) var(--pct));
	}
	.seek::-moz-range-track {
		height: 4px;
		background: var(--bg-lift);
	}
	.seek::-moz-range-progress {
		height: 4px;
		background: var(--accent);
	}
	.seek::-webkit-slider-thumb {
		-webkit-appearance: none;
		width: 16px;
		height: 16px;
		margin-top: -6px;
		border: 0;
		border-radius: 0;
		background: var(--fg);
	}
	.seek::-moz-range-thumb {
		width: 16px;
		height: 16px;
		border: 0;
		border-radius: 0;
		background: var(--fg);
	}
	.times {
		display: flex;
		justify-content: space-between;
	}
	.controls {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 1.5rem;
	}
	.play {
		display: grid;
		place-items: center;
		width: 72px;
		height: 72px;
		border: 0;
		background: var(--accent);
		color: var(--accent-fg);
		cursor: pointer;
	}
	.play:active {
		background: var(--accent-pressed);
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.actions .btn {
		flex: 1;
		min-height: 44px;
	}
	.queue {
		margin: 0.5rem -1.25rem 0;
		border-top: 1px solid var(--rule);
	}
</style>
