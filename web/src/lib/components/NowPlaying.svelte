<script lang="ts">
	// Compact now-playing bar for the minimal M2 player.
	import { duration } from '#lib/format.js';
	import { player } from '#lib/stores/player.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';

	let el: HTMLAudioElement | undefined = $state();

	$effect(() => {
		if (el) return player.attach(el);
	});

	const total = $derived(Math.max(player.duration, player.position));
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
					<Cover id={t.cover_image_id} title={t.release_title} size={64} />
				</a>
			{/if}
			<div class="text">
				<div class="title" title={t.title}>{t.title}</div>
				<div class="artist small muted">
					{t.artist_credit ?? ''}
					{#if player.queue.length > 1}
						<span class="faint">· {player.index + 1} of {player.queue.length}</span>
					{/if}
				</div>
				{#if player.error}<div class="small error" role="status">{player.error}</div>{/if}
			</div>
		</div>
		<div class="controls">
			<button class="icon-btn" onclick={() => player.prev()} aria-label="Previous track">
				<Icon name="prev" size={18} />
			</button>
			<button
				class="icon-btn play"
				onclick={() => player.toggle()}
				aria-label={player.playing ? 'Pause' : 'Play'}
			>
				<Icon name={player.playing ? 'pause' : 'play'} size={20} />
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
		<div class="pos small muted tabular">
			<span>{duration(player.position * 1000)}</span>
			<input
				type="range"
				min="0"
				max={Math.max(1, Math.round(total))}
				step="1"
				value={Math.round(player.position)}
				oninput={(e) => player.seek(Number(e.currentTarget.value))}
				aria-label="Position"
				aria-valuetext="{duration(player.position * 1000)} of {duration(total * 1000)}"
			/>
			<span>{duration(total * 1000)}</span>
		</div>
		<button class="icon-btn close" onclick={() => player.stop()} aria-label="Stop and close player">
			<Icon name="x" size={18} />
		</button>
	</section>
{/if}

<style>
	audio {
		display: none;
	}
	.bar {
		position: fixed;
		left: var(--sidebar);
		right: 0;
		bottom: 0;
		z-index: 15;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto minmax(0, 1.2fr) auto;
		align-items: center;
		gap: 1rem;
		height: var(--player);
		padding: 0 1.25rem;
		background: color-mix(in srgb, var(--bg-elev) 92%, transparent);
		backdrop-filter: blur(16px);
		-webkit-backdrop-filter: blur(16px);
		border-top: 1px solid var(--border);
	}
	.meta {
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.75rem;
	}
	.art {
		flex: none;
		width: 2.75rem;
	}
	.text {
		min-width: 0;
	}
	.title {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.artist {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.controls {
		display: flex;
		align-items: center;
		gap: 0.25rem;
	}
	.icon-btn {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: 50%;
		border: 0;
		background: transparent;
		cursor: pointer;
		color: var(--fg);
	}
	.icon-btn:hover {
		background: var(--bg-hover);
	}
	.icon-btn:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.icon-btn:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.icon-btn.play {
		width: 42px;
		height: 42px;
		background: var(--accent);
		color: var(--accent-fg);
	}
	.pos {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.pos input {
		flex: 1;
		min-width: 0;
		accent-color: var(--accent);
	}
	.close {
		color: var(--fg-muted);
	}

	@media (max-width: 760px) {
		.bar {
			left: 0;
			bottom: calc(var(--tabbar) + env(safe-area-inset-bottom));
			grid-template-columns: minmax(0, 1fr) auto auto;
			grid-template-rows: auto auto;
			gap: 0.2rem 0.5rem;
			padding: 0.4rem 0.75rem;
			height: var(--player);
		}
		.pos {
			grid-column: 1 / -1;
			grid-row: 2;
		}
		.close {
			grid-column: 3;
			grid-row: 1;
		}
	}
</style>
