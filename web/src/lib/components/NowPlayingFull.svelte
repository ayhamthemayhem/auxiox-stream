<script lang="ts">
	// Now playing, the whole screen, laid out as the track's liner note: who wrote, played,
	// produced and engineered it, where it was recorded and on which label, with the cover
	// and the transport around that. A phone opens it from the mini player, a wide screen
	// from the player bar. The queue follows (beside it when there is room).
	import { goto } from '$app/navigation';
	import type { Schemas } from '#lib/api/client.js';
	import { linerNote, type LinerRow } from '#lib/credits.js';
	import { duration, formatLine, keyTitle, mixLine } from '#lib/format.js';
	import type { MenuItem } from '#lib/menu.js';
	import { releaseDetail } from '#lib/releases.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';
	import Menu from './Menu.svelte';
	import QueuePanel from './QueuePanel.svelte';

	let { onclose }: { onclose: () => void } = $props();

	const t = $derived(player.current);
	const total = $derived(Math.max(player.duration, player.position));
	const pct = $derived(total > 0 ? (player.position / total) * 100 : 0);
	const fmt = $derived(formatLine(t?.file));
	const mix = $derived(mixLine(t?.file));
	const loud = $derived(player.muted ? 0 : player.volume);
	const albumHref = $derived(t?.album_id ? `/albums/${t.album_id}?edition=${t.release_id}` : null);
	const trackHref = $derived(albumHref && t ? `${albumHref}#track-${t.track_id}` : null);

	// The edition's credits, loaded for each track (from the cache within an album).
	let release = $state<Schemas['ReleaseDetail'] | null>(null);
	let failed = $state(false);
	let attempt = $state(0);
	$effect(() => {
		const id = t?.release_id;
		void attempt;
		release = null;
		failed = false;
		if (!id) return;
		let live = true;
		releaseDetail(id).then(
			(r) => {
				if (live) release = r;
			},
			() => {
				if (live) failed = true;
			}
		);
		return () => {
			live = false;
		};
	});

	const rows = $derived<LinerRow[]>(release && t ? linerNote(release, t.track_id) : []);
	const year = $derived(release?.date?.slice(0, 4) ?? '');
	const repeatLabel = $derived(
		player.repeat === 'one'
			? 'Repeat: this track'
			: player.repeat === 'all'
				? 'Repeat: the whole queue'
				: 'Repeat: off'
	);

	/** Leaves now playing for one of the app's pages. */
	function open(href: string) {
		onclose();
		void goto(href);
	}

	const menu = $derived<(MenuItem | null)[]>(
		t
			? [
					{ label: 'Add to playlist…', icon: 'playlistAdd', run: () => picker.open([t], t.title) },
					...(albumHref
						? [{ label: 'Go to album', icon: 'album', run: () => open(albumHref) } as MenuItem]
						: []),
					...(t.artist_id
						? [
								{
									label: 'Go to artist',
									icon: 'artist',
									run: () => open(`/artists/${t.artist_id}`)
								} as MenuItem
							]
						: []),
					null,
					{
						label: 'Close player',
						icon: 'x',
						run: () => {
							onclose();
							player.close();
							void toast.focusAction();
						}
					}
				]
			: []
	);
</script>

{#if t}
	<div class="np">
		<div class="top">
			<button class="icon-btn" onclick={onclose} aria-label="Close now playing">
				<Icon name="chevron" size={22} />
			</button>
			<p class="small muted from">
				{#if player.context}
					Playing from
					{#if player.context.href}<a class="link" href={player.context.href} onclick={onclose}>
							{player.context.label}
						</a>{:else}{player.context.label}{/if}
				{:else}Now playing{/if}
			</p>
			<span class="more"><Menu items={menu} label="More for {t.title}" title={t.title} /></span>
		</div>

		<div class="body">
			<div class="deck">
				<div class="sleeve">
					<Cover id={t.cover_image_id} title={t.release_title} size={1024} />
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
					<div class="times small muted">
						<span>{duration(player.position * 1000)}</span>
						<span>{duration(total * 1000)}</span>
					</div>
				</div>

				<div class="controls">
					<button
						class="icon-btn mode"
						class:on={player.shuffleOn}
						onclick={() => player.toggleShuffle()}
						aria-pressed={player.shuffleOn}
						aria-label="Shuffle"
						title={player.shuffleOn ? 'Shuffle: on' : 'Shuffle: off'}
					>
						<Icon name="shuffle" size={20} />
					</button>
					<button class="icon-btn big" onclick={() => player.prev()} aria-label="Previous track">
						<Icon name="prev" size={24} />
					</button>
					<button
						class="play"
						onclick={() => player.toggle()}
						aria-label={player.playing ? 'Pause' : 'Play'}
					>
						<Icon name={player.playing ? 'pauseSolid' : 'playSolid'} size={26} />
					</button>
					<button
						class="icon-btn big"
						onclick={() => player.next()}
						disabled={!player.hasNext}
						aria-label="Next track"
					>
						<Icon name="next" size={24} />
					</button>
					<button
						class="icon-btn mode"
						class:on={player.repeat !== 'off'}
						onclick={() => player.cycleRepeat()}
						aria-label={repeatLabel}
						title={repeatLabel}
					>
						<Icon name={player.repeat === 'one' ? 'repeatOne' : 'repeat'} size={20} />
					</button>
				</div>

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
			</div>

			<div class="note">
				<div class="head">
					<h2 class="title">
						{#if trackHref}<a href={trackHref} onclick={onclose}>{t.title}</a>{:else}{t.title}{/if}
					</h2>
					{#if t.artist_credit}
						<p class="artist">
							{#if t.artist_id}<a href="/artists/{t.artist_id}" onclick={onclose}>
									{t.artist_credit}
								</a>{:else}{t.artist_credit}{/if}
						</p>
					{/if}
					<p class="spec">
						{#if albumHref}<a href={albumHref} onclick={onclose}>
								{t.release_title}
							</a>{:else}{t.release_title}{/if}{#if year}<span class="year">{year}</span>{/if}
					</p>
					{#if player.error}
						<p class="error small" role="status">{player.error}</p>
					{:else if fmt || mix}
						<p class="file small">
							{#if fmt}<span class="fmt">{fmt}</span>{/if}
							{#if mix}<span class="mix" title={keyTitle(t.file)}>{mix}</span>{/if}
						</p>
					{/if}
				</div>

				<section class="liner" aria-labelledby="liner-head">
					<h3 id="liner-head" class="sr-only">Credits for {t.title}</h3>
					{#if failed}
						<p class="muted">
							Couldn't load the credits.
							<button class="btn ghost" onclick={() => attempt++}>Try again</button>
						</p>
					{:else if !release}
						<div class="loading" aria-busy="true" aria-label="Loading the credits">
							{#each [70, 55, 62, 40] as w (w)}<span style:width="{w}%"></span>{/each}
						</div>
					{:else if rows.length}
						<dl>
							{#each rows as row (row.key)}
								<div class="row">
									<dt>{row.label}</dt>
									<dd>
										<ul>
											{#each row.entries as e (e.key)}
												<li>
													{#if e.href}<a class="name" href={e.href} onclick={onclose}>
															{e.name}
														</a>{:else}<span class="name">{e.name}</span>{/if}
													{#if e.detail}<span class="muted detail">{e.detail}</span>{/if}
												</li>
											{/each}
										</ul>
									</dd>
								</div>
							{/each}
						</dl>
						{#if albumHref}
							<a class="link small all" href="{albumHref}#credits" onclick={onclose}>
								All credits for {t.release_title}
							</a>
						{/if}
					{:else}
						<p class="muted">
							No credits for this track yet.
							{#if albumHref}<a class="link" href={albumHref} onclick={onclose}>
									Open the album
								</a>{/if}
						</p>
					{/if}
				</section>
			</div>

			<div class="queue">
				<QueuePanel onnavigate={onclose} nowPlaying={false} />
			</div>
		</div>
	</div>
{/if}

<style>
	.np {
		min-height: 100%;
		padding: 0 1.25rem calc(2rem + env(safe-area-inset-bottom));
	}
	.top {
		position: sticky;
		top: 0;
		z-index: 1;
		display: grid;
		grid-template-columns: 44px minmax(0, 1fr) 44px;
		align-items: center;
		margin: 0 -1.25rem;
		padding: env(safe-area-inset-top) 0.5rem 0;
		background: var(--bg);
	}
	.from {
		margin: 0;
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.more {
		display: grid;
		place-items: center;
	}
	.more :global(.more-btn) {
		width: 44px;
		height: 44px;
	}

	/* Phone: the sleeve beside the title, the transport under them, then the liner note. */
	.body {
		display: grid;
		grid-template-columns: minmax(0, 34%) minmax(0, 1fr);
		grid-template-areas:
			'sleeve head'
			'pos pos'
			'controls controls'
			'liner liner'
			'queue queue';
		gap: 1rem 1rem;
		max-width: 560px;
		margin: 0.5rem auto 0;
	}
	.deck,
	.note {
		display: contents;
	}
	.sleeve {
		grid-area: sleeve;
		align-self: start;
	}
	.head {
		grid-area: head;
		align-self: end;
		min-width: 0;
		display: grid;
		gap: 0.2rem;
	}
	.pos {
		grid-area: pos;
	}
	.controls {
		grid-area: controls;
	}
	.liner {
		grid-area: liner;
	}
	.queue {
		grid-area: queue;
		margin: 0.5rem -1.25rem 0;
		border-top: 1px solid var(--rule);
	}
	.volume {
		display: none;
	}

	.title {
		margin: 0;
		font-size: 1.25rem;
		line-height: 1.15;
		letter-spacing: -0.015em;
		overflow-wrap: anywhere;
	}
	/* Links in the note carry the house rule: a faint underline at rest, full on hover. */
	.title a,
	.artist a,
	.spec a,
	a.name {
		color: inherit;
		text-decoration: underline;
		text-decoration-color: color-mix(in srgb, currentColor 35%, transparent);
		text-decoration-thickness: 1px;
		text-underline-offset: 0.2em;
		transition: text-decoration-color 0.15s;
	}
	.title a:hover,
	.artist a:hover,
	.spec a:hover,
	a.name:hover {
		text-decoration-color: currentColor;
	}
	.artist {
		margin: 0;
		font-weight: 550;
	}
	.spec {
		margin: 0;
		font-size: 0.85rem;
		letter-spacing: 0.01em;
		color: var(--fg-muted);
	}
	.year::before {
		content: '·';
		margin: 0 0.3em;
	}
	.file {
		display: flex;
		flex-wrap: wrap;
		gap: 0.15rem 0.75rem;
		margin: 0.25rem 0 0;
	}
	.fmt {
		color: var(--accent-ink);
		font-weight: 600;
	}
	.mix {
		color: var(--fg-muted);
		font-weight: 600;
	}
	.error {
		margin: 0.25rem 0 0;
	}

	/* Transport. */
	.seek,
	.level {
		--fill: var(--accent);
		width: 100%;
		height: 28px;
		margin: 0;
		background: transparent;
		appearance: none;
		-webkit-appearance: none;
		cursor: pointer;
	}
	.level {
		--fill: var(--fg-muted);
		height: 20px;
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
	/* Touch screens have no hover: the thumb stays, so the bar reads as something to drag. */
	@media (hover: none) {
		.seek::-webkit-slider-thumb,
		.level::-webkit-slider-thumb {
			opacity: 1;
		}
		.seek::-moz-range-thumb,
		.level::-moz-range-thumb {
			opacity: 1;
		}
	}
	.times {
		display: flex;
		justify-content: space-between;
	}
	.controls {
		display: flex;
		align-items: center;
		justify-content: space-between;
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
		transition:
			color 0.15s,
			background-color 0.15s;
	}
	.icon-btn:hover {
		color: var(--fg);
	}
	.icon-btn:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.icon-btn.big {
		width: 56px;
		height: 56px;
		color: var(--fg);
	}
	/* Shuffle and repeat: paper white on lifted ink when on, never violet. */
	.icon-btn.mode.on {
		color: var(--fg);
		background: var(--bg-lift);
	}
	.play {
		display: grid;
		place-items: center;
		width: 64px;
		height: 64px;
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

	/* The liner note: what they did in the label style, who did it in the body. */
	.liner {
		border-top: 1px solid var(--rule);
	}
	dl {
		margin: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 7.5rem minmax(0, 1fr);
		gap: 0.75rem;
		padding: 0.7rem 0;
		border-bottom: 1px solid var(--rule);
	}
	dt {
		padding-top: 0.1rem;
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--fg-muted);
	}
	dd {
		margin: 0;
	}
	ul {
		display: grid;
		gap: 0.3rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: 0.5rem;
	}
	.name {
		font-weight: 550;
	}
	.detail {
		font-size: 0.85rem;
	}
	.all {
		display: inline-block;
		margin-top: 0.9rem;
	}
	.liner > p {
		margin: 0.9rem 0 0;
	}
	.liner > p .btn {
		margin-left: 0.25rem;
	}
	.loading {
		display: grid;
		gap: 0.9rem;
		padding: 1rem 0;
	}
	.loading span {
		height: 0.8rem;
		background: var(--bg-lift);
	}

	/* Wide screens: the sleeve and transport in a column of their own, the note beside it,
	   the queue on the right when there is room for it. */
	@media (min-width: 761px) {
		.np {
			padding: 0 2.5rem 3rem;
		}
		.top {
			margin: 0 -2.5rem;
			padding: 0.5rem 1rem 0;
		}
		.body {
			grid-template-columns: minmax(260px, 340px) minmax(0, 1fr);
			grid-template-areas: none;
			gap: 2.5rem;
			align-items: start;
			max-width: 1440px;
			margin-top: 1.5rem;
		}
		.deck,
		.note {
			display: grid;
			align-content: start;
		}
		.deck {
			position: sticky;
			top: 4rem;
			gap: 1rem;
		}
		.note {
			gap: 1.75rem;
		}
		.sleeve,
		.head,
		.pos,
		.controls,
		.liner {
			grid-area: auto;
		}
		.volume {
			display: flex;
			align-items: center;
			gap: 0.25rem;
		}
		/* The note leads here, so the title stays at headline scale and the names in the
		   credits carry the weight. */
		.title {
			font-size: 2.25rem;
			line-height: 1.15;
			letter-spacing: -0.03em;
		}
		.artist {
			font-size: 1.1rem;
		}
		.row {
			grid-template-columns: 10rem minmax(0, 1fr);
			gap: 1.5rem;
			padding: 0.95rem 0;
		}
		dt {
			padding-top: 0.3rem;
		}
		.name {
			font-size: 1.1rem;
			font-weight: 600;
		}
		.queue {
			grid-area: auto;
			grid-column: 2;
			margin: 0;
			border: 1px solid var(--rule);
		}
	}
	@media (min-width: 1280px) {
		.body {
			grid-template-columns: minmax(280px, 340px) minmax(0, 1fr) 340px;
		}
		.queue {
			grid-column: 3;
			grid-row: 1;
			position: sticky;
			top: 4rem;
			max-height: calc(100dvh - 6rem);
			overflow: auto;
		}
	}
</style>
