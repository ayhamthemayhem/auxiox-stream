<script lang="ts">
	// The player bar along the bottom of every page: what is playing, the transport, and
	// the file's real format, key and tempo. The spot ink marks only the play button and
	// the progress.
	import { duration, formatLine, keyTitle, mixLine } from '#lib/format.js';
	import { player } from '#lib/stores/player.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';

	let el: HTMLAudioElement | undefined = $state();

	$effect(() => {
		if (el) return player.attach(el);
	});

	const total = $derived(Math.max(player.duration, player.position));
	const pct = $derived(total > 0 ? (player.position / total) * 100 : 0);
	const fmt = $derived(formatLine(player.current?.file));
	const mix = $derived(mixLine(player.current?.file));
	const loud = $derived(player.muted ? 0 : player.volume);
</script>

<audio bind:this={el} preload="auto"></audio>

{#if player.current}
	{@const t = player.current}
	<section class="bar" aria-label="Now playing">
		<div class="meta">
			{#if t.album_id}
				<a
					class="art"
					href="/albums/{t.album_id}?edition={t.release_id}#track-{t.track_id}"
					aria-label="Open {t.release_title || 'the album'}"
				>
					<Cover id={t.cover_image_id} title={t.release_title} size={128} />
				</a>
			{:else}
				<span class="art"><Cover id={t.cover_image_id} title={t.release_title} size={128} /></span>
			{/if}
			<div class="text">
				<div class="title" title={t.title}>{t.title}</div>
				<div class="artist">
					{t.artist_credit ?? ''}
					{#if player.queue.length > 1}
						<span class="count">· {player.index + 1} of {player.queue.length}</span>
					{/if}
				</div>
				{#if player.error}
					<div class="small error" role="status">{player.error}</div>
				{:else if fmt}
					<div class="fmt-line" title="The file being played">{fmt}</div>
				{/if}
			</div>
		</div>

		<div class="transport">
			<div class="controls">
				<button class="icon-btn prev" onclick={() => player.prev()} aria-label="Previous track">
					<Icon name="prev" size={18} />
				</button>
				<button
					class="play"
					onclick={() => player.toggle()}
					aria-label={player.playing ? 'Pause' : 'Play'}
				>
					<Icon name={player.playing ? 'pauseSolid' : 'playSolid'} size={18} />
				</button>
				<button
					class="icon-btn"
					onclick={() => player.next()}
					disabled={!player.hasNext}
					aria-label="Next track"
				>
					<Icon name="next" size={18} />
				</button>
			</div>
			<div class="pos">
				<span class="time">{duration(player.position * 1000)}</span>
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
				<span class="time">{duration(total * 1000)}</span>
			</div>
		</div>

		<div class="side">
			{#if mix}<span class="mix" title={keyTitle(player.current?.file)}>{mix}</span>{/if}
			{#if fmt}<span class="fmt" title="The file being played">{fmt}</span>{/if}
			<div class="volume">
				<button
					class="icon-btn"
					onclick={() => player.toggleMute()}
					aria-label={player.muted ? 'Unmute' : 'Mute'}
				>
					<Icon name={loud === 0 ? 'mute' : 'volume'} size={18} />
				</button>
				<input
					class="level"
					type="range"
					min="0"
					max="1"
					step="0.01"
					value={loud}
					style:--pct="{loud * 100}%"
					oninput={(e) => player.setVolume(Number(e.currentTarget.value))}
					aria-label="Volume"
					aria-valuetext="{Math.round(loud * 100)}%"
				/>
			</div>
			<button
				class="icon-btn close"
				onclick={() => player.stop()}
				aria-label="Stop and close player"
			>
				<Icon name="x" size={18} />
			</button>
		</div>
	</section>
{/if}

<style>
	audio {
		display: none;
	}
	.bar {
		position: fixed;
		left: 0;
		right: 0;
		bottom: 0;
		z-index: 15;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 620px) minmax(0, 1fr);
		align-items: center;
		gap: 1.5rem;
		height: var(--player);
		padding: 0 1rem;
		background: var(--rail);
		border-top: 1px solid var(--border);
	}

	/* What is playing. */
	.meta {
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.85rem;
	}
	.art {
		flex: none;
		width: calc(var(--module) / 3);
	}
	.text {
		min-width: 0;
		display: grid;
		gap: 1px;
	}
	.title,
	.artist,
	.fmt-line {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.title {
		font-weight: 600;
	}
	.artist {
		font-size: 0.82rem;
		color: var(--fg-muted);
	}
	.count {
		color: var(--fg-faint);
	}
	.fmt-line {
		display: none;
		font-size: 0.75rem;
		color: var(--accent-ink);
		font-weight: 500;
	}

	/* Transport. */
	.transport {
		display: grid;
		gap: 0.35rem;
		justify-items: center;
		min-width: 0;
	}
	.controls {
		display: flex;
		align-items: center;
		gap: 0.75rem;
	}
	.icon-btn {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border: 0;
		background: transparent;
		cursor: pointer;
		color: var(--fg-muted);
		transition: color 0.15s;
	}
	.icon-btn:hover {
		color: var(--fg);
	}
	.icon-btn:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.icon-btn:disabled:hover {
		color: var(--fg-muted);
	}
	.play {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border: 0;
		background: var(--accent);
		color: var(--accent-fg);
		cursor: pointer;
		transition: background-color 0.15s;
	}
	.play:hover {
		background: var(--accent-hover);
	}
	.play:active {
		background: var(--accent-pressed);
	}
	.pos {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.time {
		min-width: 3.2em;
		font-size: 0.75rem;
		color: var(--fg-muted);
		text-align: right;
	}
	.time + .seek + .time {
		text-align: left;
	}

	/* Sliders: a hairline track, the filled part in ink, a square thumb on hover. */
	.seek,
	.level {
		--fill: var(--accent);
		flex: 1;
		min-width: 0;
		height: 16px;
		margin: 0;
		background: transparent;
		appearance: none;
		-webkit-appearance: none;
		cursor: pointer;
	}
	.level {
		--fill: var(--fg-muted);
		flex: none;
		width: 96px;
	}
	.seek::-webkit-slider-runnable-track,
	.level::-webkit-slider-runnable-track {
		height: 4px;
		background: linear-gradient(to right, var(--fill) var(--pct), var(--bg-lift) var(--pct));
	}
	.seek::-moz-range-track,
	.level::-moz-range-track {
		height: 4px;
		background: var(--bg-lift);
	}
	.seek::-moz-range-progress,
	.level::-moz-range-progress {
		height: 4px;
		background: var(--fill);
	}
	.seek::-webkit-slider-thumb,
	.level::-webkit-slider-thumb {
		-webkit-appearance: none;
		width: 12px;
		height: 12px;
		margin-top: -4px;
		border: 0;
		border-radius: 0;
		background: var(--fg);
		opacity: 0;
		transition: opacity 0.15s;
	}
	.seek::-moz-range-thumb,
	.level::-moz-range-thumb {
		width: 12px;
		height: 12px;
		border: 0;
		border-radius: 0;
		background: var(--fg);
		opacity: 0;
		transition: opacity 0.15s;
	}
	.seek:hover::-webkit-slider-thumb,
	.seek:focus-visible::-webkit-slider-thumb,
	.level:hover::-webkit-slider-thumb,
	.level:focus-visible::-webkit-slider-thumb {
		opacity: 1;
	}
	.seek:hover::-moz-range-thumb,
	.seek:focus-visible::-moz-range-thumb,
	.level:hover::-moz-range-thumb,
	.level:focus-visible::-moz-range-thumb {
		opacity: 1;
	}
	.level:hover {
		--fill: var(--fg);
	}

	/* The file, volume, close. */
	.side {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 0.75rem;
		min-width: 0;
	}
	.mix {
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--fg-muted);
		white-space: nowrap;
	}
	.fmt {
		padding: 0.2rem 0.5rem;
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0.01em;
		color: var(--accent-ink);
		box-shadow: inset 0 0 0 1px var(--accent-soft);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.volume {
		display: flex;
		align-items: center;
	}

	@media (max-width: 1100px) {
		.fmt,
		.mix {
			display: none;
		}
		.fmt-line {
			display: block;
		}
		.level {
			width: 72px;
		}
	}

	@media (max-width: 760px) {
		.bar {
			bottom: calc(var(--tabbar) + env(safe-area-inset-bottom));
			grid-template-columns: minmax(0, 1fr) auto auto;
			gap: 0.25rem;
			padding: 0 0.25rem 0 0.75rem;
		}
		.art {
			width: 44px;
		}
		.transport {
			display: contents;
		}
		.controls {
			gap: 0.1rem;
		}
		.prev,
		.time,
		.volume {
			display: none;
		}
		/* Progress runs along the top edge of the mini player and stays seekable. */
		.pos {
			position: absolute;
			left: 0;
			right: 0;
			top: -8px;
		}
		.seek::-webkit-slider-runnable-track {
			height: 2px;
		}
		.seek::-moz-range-track,
		.seek::-moz-range-progress {
			height: 2px;
		}
		.seek::-webkit-slider-thumb {
			margin-top: -5px;
		}
		.side {
			display: contents;
		}
	}
</style>
