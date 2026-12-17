<script lang="ts">
	// The player along the bottom of every page: a bar of smoked glass floating over the
	// page, with what is playing, the transport, and the file's real format, key and tempo.
	// The spot ink marks only the play button and the progress. Wide screens open the queue
	// in a drawer and now playing (the track's liner note) from the cover; on a phone the
	// whole mini player opens now playing.
	import { fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { ms } from '#lib/motion.js';
	import { withKey } from '#lib/shortcuts.js';
	import { duration, formatLine, keyTitle, mixLine } from '#lib/format.js';
	import { panels } from '#lib/stores/panels.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';
	import NowPlayingFull from './NowPlayingFull.svelte';
	import QueuePanel from './QueuePanel.svelte';
	import Sheet from './Sheet.svelte';

	let el: HTMLAudioElement | undefined = $state();

	$effect(() => {
		const user = session.me?.id;
		if (el && user) return player.attach(el, user);
	});

	// Nothing left to show: close the sheets with the player.
	$effect(() => {
		if (!player.current) {
			panels.queue = false;
			panels.credits = false;
		}
	});

	const total = $derived(Math.max(player.duration, player.position));
	const pct = $derived(total > 0 ? (player.position / total) * 100 : 0);
	const fmt = $derived(formatLine(player.current?.file));
	const mix = $derived(mixLine(player.current?.file));
	const loud = $derived(player.muted ? 0 : player.volume);
	const repeatLabel = $derived(
		player.repeat === 'one'
			? 'Repeat: this track'
			: player.repeat === 'all'
				? 'Repeat: the whole queue'
				: 'Repeat: off'
	);
	const trackHref = $derived(
		player.current?.album_id
			? `/albums/${player.current.album_id}?edition=${player.current.release_id}#track-${player.current.track_id}`
			: null
	);
</script>

<audio bind:this={el} preload="auto"></audio>

{#if player.current}
	{@const t = player.current}
	<section
		class="bar"
		id="player"
		tabindex="-1"
		aria-label="Now playing"
		transition:fly={{ y: 32, duration: ms(320), easing: cubicOut }}
	>
		<div class="meta">
			<button class="art" onclick={() => (panels.credits = true)} aria-label="Credits and queue">
				<Cover id={t.cover_image_id} title={t.release_title} size={128} />
				<!-- Says what the cover opens, on hover and on focus. -->
				<span class="cap" aria-hidden="true">Credits</span>
			</button>
			<div class="text">
				<div class="title" title={t.title}>
					{#if trackHref}<a class="link" href={trackHref}>{t.title}</a>{:else}{t.title}{/if}
				</div>
				<div class="artist">
					{#if t.artist_id && t.artist_credit}<a class="link" href="/artists/{t.artist_id}">
							{t.artist_credit}
						</a>{:else}{t.artist_credit ?? ''}{/if}
					{#if player.queue.length > 1}
						<span class="count">· {player.index + 1} of {player.queue.length}</span>
					{/if}
				</div>
				{#if player.error}
					<div class="small error" role="status">{player.error}</div>
				{:else if fmt}
					<div class="fmt-line">
						<span class="fmt-name">{fmt}</span>{#if mix}<span class="mix-line">· {mix}</span>{/if}
					</div>
				{/if}
			</div>
			<!-- Phones: the whole mini player opens now playing. -->
			<button
				class="open-full"
				onclick={() => (panels.credits = true)}
				aria-label="Open now playing: {t.title}"
			></button>
		</div>

		<div class="transport">
			<div class="controls">
				<button
					class="icon-btn mode"
					class:on={player.shuffleOn}
					onclick={() => player.toggleShuffle()}
					aria-pressed={player.shuffleOn}
					aria-label="Shuffle"
					title={withKey(player.shuffleOn ? 'Shuffle: on' : 'Shuffle: off', 'S')}
				>
					<Icon name="shuffle" size={18} />
				</button>
				<button
					class="icon-btn prev"
					onclick={() => player.prev()}
					aria-label="Previous track"
					title={withKey('Previous track', 'Shift ←')}
				>
					<Icon name="prev" size={18} />
				</button>
				<button
					class="play"
					onclick={() => player.toggle()}
					aria-label={player.playing ? 'Pause' : 'Play'}
					title={withKey(player.playing ? 'Pause' : 'Play', 'Space')}
				>
					<Icon name={player.playing ? 'pauseSolid' : 'playSolid'} size={18} />
				</button>
				<button
					class="icon-btn"
					onclick={() => player.next()}
					disabled={!player.hasNext}
					aria-label="Next track"
					title={withKey('Next track', 'Shift →')}
				>
					<Icon name="next" size={18} />
				</button>
				<button
					class="icon-btn mode"
					class:on={player.repeat !== 'off'}
					onclick={() => player.cycleRepeat()}
					aria-label={repeatLabel}
					title={withKey(repeatLabel, 'R')}
				>
					<Icon name={player.repeat === 'one' ? 'repeatOne' : 'repeat'} size={18} />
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
			<!-- Phones: a hairline along the top edge; seeking happens in now playing. -->
			<div class="hairline" style:--pct="{pct}%" aria-hidden="true"></div>
		</div>

		<div class="side">
			{#if mix}<span class="mix" title={keyTitle(player.current?.file)}>{mix}</span>{/if}
			{#if fmt}<span class="fmt">{fmt}</span>{/if}
			<button
				class="icon-btn"
				onclick={() => picker.open([t], t.title)}
				aria-label="Add {t.title} to a playlist"
				title="Add to playlist"
			>
				<Icon name="playlistAdd" size={18} />
			</button>
			<!-- The liner note: named in words, so the way to who made it is never a guess. -->
			<button
				class="credits"
				onclick={() => (panels.credits = true)}
				aria-label="Credits and queue"
				aria-haspopup="dialog"
				title={withKey('Credits and queue', 'C')}
			>
				<Icon name="credits" size={18} />
				<span class="word">Credits</span>
			</button>
			<button
				class="icon-btn"
				class:on={panels.queue}
				onclick={() => (panels.queue = true)}
				aria-label="Queue"
				aria-haspopup="dialog"
				title={withKey('Queue', 'Q')}
			>
				<Icon name="queue" size={18} />
			</button>
			<div class="volume">
				<button
					class="icon-btn"
					onclick={() => player.toggleMute()}
					aria-label={player.muted ? 'Unmute' : 'Mute'}
					title={withKey(player.muted ? 'Unmute' : 'Mute', 'M')}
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
				onclick={() => {
					player.close();
					void toast.focusAction();
				}}
				aria-label="Close the player"
			>
				<Icon name="x" size={18} />
			</button>
		</div>
	</section>

	<Sheet bind:open={panels.queue} label="Queue" variant="drawer">
		<QueuePanel onnavigate={() => (panels.queue = false)} />
	</Sheet>
	<Sheet bind:open={panels.credits} label="Now playing" variant="full">
		{#snippet head()}{/snippet}
		<NowPlayingFull onclose={() => (panels.credits = false)} />
	</Sheet>
{/if}

<style>
	audio {
		display: none;
	}
	/* Smoked glass floating a finger's width off the edges: the page scrolls on beneath it. */
	.bar {
		position: fixed;
		left: calc(var(--float-gap) + var(--safe-left));
		right: calc(var(--float-gap) + var(--safe-right));
		bottom: calc(var(--float-gap) + var(--safe-bottom));
		z-index: 15;
		display: grid;
		/* The side column takes what the format, key and controls need: the format is never cut. */
		grid-template-columns: minmax(200px, 1fr) minmax(240px, 560px) auto;
		align-items: center;
		gap: 1.5rem;
		height: var(--player);
		padding: 0 0.75rem 0 0.6rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-xl);
		background: var(--glass-bar);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		box-shadow: var(--sheen), var(--shadow);
	}

	.bar:focus-visible {
		outline-offset: 2px;
	}

	/* What is playing. */
	.meta {
		position: relative;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.85rem;
	}
	.open-full,
	.hairline {
		display: none;
	}
	.art {
		--r-cover: var(--r-sm);
		flex: none;
		width: 52px;
		padding: 0;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		cursor: pointer;
		position: relative;
		transition: transform var(--t-open) var(--ease-out);
	}
	.art:hover {
		transform: scale(1.04);
	}
	.cap {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		border-radius: var(--r-sm);
		font-size: 0.75rem;
		font-weight: 600;
		color: #fff;
		background: rgb(0 0 0 / 0.6);
		opacity: 0;
		transition: opacity 0.15s;
	}
	.art:hover .cap,
	.art:focus-visible .cap {
		opacity: 1;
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
		font-weight: 650;
	}
	.artist {
		font-size: 0.85rem;
		color: var(--fg-muted);
	}
	.count {
		color: var(--fg-muted);
	}
	.fmt-line {
		display: none;
		font-size: 0.75rem;
		color: var(--accent-ink);
		font-weight: 500;
	}
	.mix-line {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--fg-muted);
	}
	.fmt-name {
		flex: none;
	}

	/* Transport. */
	.transport {
		display: grid;
		gap: 0.3rem;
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
		border-radius: var(--r-full);
		background: transparent;
		cursor: pointer;
		color: var(--fg-muted);
		transition:
			color 0.15s,
			background-color 0.15s,
			transform var(--t-quick) var(--ease-out);
	}
	.icon-btn:hover {
		color: var(--fg);
		background: var(--bg-hover);
	}
	.icon-btn:active:not(:disabled) {
		transform: scale(0.9);
	}
	.icon-btn:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.icon-btn:disabled:hover {
		color: var(--fg-muted);
		background: transparent;
	}
	.icon-btn.on {
		color: var(--fg);
		background: var(--bg-hover);
	}
	/* Shuffle and repeat when on: paper white on lifted ink, never violet. */
	.icon-btn.mode.on {
		background: var(--bg-lift);
		box-shadow: var(--sheen);
	}
	/* Play: the round violet light at the centre. */
	.play {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border: 0;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-fg);
		cursor: pointer;
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.22),
			0 6px 16px -6px rgb(0 0 0 / 0.7);
		transition:
			background-color 0.15s,
			transform var(--t-quick) var(--ease-out);
	}
	.play:hover {
		background: var(--accent-hover);
		transform: scale(1.06);
	}
	.play:active {
		background: var(--accent-pressed);
		transform: scale(0.94);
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

	/* Sliders: a rounded hairline track, the filled part in ink, a round thumb on hover. */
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
		width: 80px;
	}
	.seek::-webkit-slider-runnable-track,
	.level::-webkit-slider-runnable-track {
		height: 4px;
		border-radius: 2px;
		background: linear-gradient(to right, var(--fill) var(--pct), var(--bg-lift) var(--pct));
	}
	.seek::-moz-range-track,
	.level::-moz-range-track {
		height: 4px;
		border-radius: 2px;
		background: var(--bg-lift);
	}
	.seek::-moz-range-progress,
	.level::-moz-range-progress {
		height: 4px;
		border-radius: 2px;
		background: var(--fill);
	}
	.seek::-webkit-slider-thumb,
	.level::-webkit-slider-thumb {
		-webkit-appearance: none;
		width: 12px;
		height: 12px;
		margin-top: -4px;
		border: 0;
		border-radius: 50%;
		background: var(--fg);
		box-shadow: 0 1px 3px rgb(0 0 0 / 0.5);
		opacity: 0;
		transition: opacity 0.15s;
	}
	.seek::-moz-range-thumb,
	.level::-moz-range-thumb {
		width: 12px;
		height: 12px;
		border: 0;
		border-radius: 50%;
		background: var(--fg);
		box-shadow: 0 1px 3px rgb(0 0 0 / 0.5);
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
		gap: 0.5rem;
	}
	.mix {
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--fg-muted);
		white-space: nowrap;
	}
	.fmt {
		flex: none;
		padding: 0.2rem 0.55rem;
		border-radius: var(--r-full);
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0.01em;
		color: var(--accent-ink);
		box-shadow: inset 0 0 0 1px var(--accent-soft);
		white-space: nowrap;
	}
	.volume {
		display: flex;
		align-items: center;
	}
	.credits {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		height: 36px;
		padding: 0 0.85rem 0 0.65rem;
		border: 1px solid var(--border);
		border-radius: var(--r-full);
		background: transparent;
		color: var(--fg-muted);
		font-size: 0.85rem;
		font-weight: 600;
		cursor: pointer;
		transition:
			color 0.15s,
			border-color 0.15s,
			background-color 0.15s;
	}
	.credits:hover {
		color: var(--fg);
		border-color: var(--fg-faint);
		background: var(--bg-hover);
	}

	/* Narrower: the format and key move under the title, whole, and the volume slider goes
	   (the mute button stays). */
	@media (max-width: 1280px) {
		.fmt,
		.mix {
			display: none;
		}
		.fmt-line {
			display: flex;
			gap: 0.3em;
		}
	}
	@media (max-width: 1100px) {
		.level {
			display: none;
		}
		/* The word goes; the button keeps its place and its name. */
		.credits {
			width: 36px;
			padding: 0;
			justify-content: center;
			border-color: transparent;
		}
		.credits .word {
			display: none;
		}
	}

	/* Phones: a card of smoked glass above the tabs. */
	@media (max-width: 760px) {
		.bar {
			bottom: calc(var(--tabbar) + var(--safe-bottom) + var(--float-gap));
			grid-template-columns: minmax(0, 1fr) auto auto;
			gap: 0.25rem;
			padding: 0 0.25rem 0 0.5rem;
			border-radius: var(--r-lg);
		}
		.art {
			width: 44px;
		}
		.art:hover {
			transform: none;
		}
		.transport {
			display: contents;
		}
		.controls {
			gap: 0.1rem;
		}
		.prev,
		.mode,
		.pos,
		.side {
			display: none;
		}
		.fmt-line .mix-line {
			display: none;
		}
		/* The whole mini player (but its buttons) opens now playing. */
		.open-full {
			display: block;
			position: absolute;
			inset: 0;
			border: 0;
			background: transparent;
			cursor: pointer;
		}
		.text .link {
			pointer-events: none;
		}
		/* Progress: a hairline along the card's foot. Seeking happens in now playing. */
		.hairline {
			display: block;
			position: absolute;
			left: 0.75rem;
			right: 0.75rem;
			bottom: 0;
			height: 2px;
			border-radius: 1px;
			background: linear-gradient(to right, var(--accent) var(--pct), var(--edge) var(--pct));
		}
		.controls .icon-btn,
		.controls .play {
			width: 44px;
			height: 44px;
		}
		.controls .play {
			width: 42px;
			height: 42px;
			margin: 1px;
		}
	}
</style>
