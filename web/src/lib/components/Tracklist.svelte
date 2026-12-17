<script lang="ts">
	// Tracklist by medium (§6.7 section 1): disc format and title, per-track artist when it
	// differs from the album's, key and tempo (SCAN-009), local quality, missing tracks
	// greyed; a track expands to show its credits. A row plays on a tap (touch) or a double
	// click, and a single click selects it; hovering a row turns its number into the play
	// glyph, which is also the play button for keyboards; "⋯" holds Play next, Add to queue
	// and Add to playlist.
	import type { Schemas } from '#lib/api/client.js';
	import { trackLiner } from '#lib/credits.js';
	import { duration, formatLine, listBpm } from '#lib/format.js';
	import { canPlay } from '#lib/playable.js';
	import { roving } from '#lib/roving.js';
	import type { Selection } from '#lib/selection.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import Credits from './Credits.svelte';
	import Icon from './Icon.svelte';
	import KeyCell from './KeyCell.svelte';
	import LinerList from './LinerList.svelte';
	import Playing from './Playing.svelte';
	import TrackMenu from './TrackMenu.svelte';

	let {
		release,
		credits,
		playables,
		onplay,
		selection
	}: {
		release: Schemas['ReleaseDetail'];
		credits: Schemas['CreditEntry'][];
		/** The release's tracks as the player takes them, for the row menus. */
		playables: Schemas['PlayableTrack'][];
		/** Plays the release from this track (or pauses it when it is the one playing). */
		onplay: (trackId: string) => void;
		/** Select mode, when the page offers it: the number's place holds a checkbox. */
		selection?: Selection;
	} = $props();

	const picking = $derived(!!selection?.on);
	/** What can be picked: the tracks that can play, in album order. */
	const order = $derived(playables.map((p) => p.track_id));

	let open = $state<Record<string, boolean>>({});
	/** The row last clicked: marked, so a double click is seen to be next. */
	let selected = $state<string | null>(null);
	const multiDisc = $derived(release.media.length > 1);
	const byId = $derived(new Map(playables.map((p) => [p.track_id, p])));
	/** Key and tempo columns only when some track has them. */
	const hasMix = $derived(
		release.media.some((m) => m.tracks.some((t) => t.files[0]?.key || t.files[0]?.tempo))
	);

	/** A Format column only when the files differ: one shared format is the hero's badge. */
	const hasFmt = $derived(
		new Set(
			release.media.flatMap((m) =>
				m.tracks.flatMap((t) => (t.files[0] ? [formatLine(t.files[0])] : []))
			)
		).size > 1
	);

	/** A tap on a touch screen or a double click plays (or, while selecting, a click picks);
	 *  clicks on links and buttons are theirs. */
	function rowPlay(e: MouseEvent, trackId: string, playable: boolean) {
		if ((e.target as Element).closest('a, button, input, label, select, [popover]')) return;
		if (picking) {
			const i = order.indexOf(trackId);
			if (e.type === 'click' && i >= 0) selection?.pick(order, i, e.shiftKey);
			return;
		}
		if (!playable) return;
		if (e.type === 'dblclick' || matchMedia('(pointer: coarse)').matches) onplay(trackId);
		else selected = trackId;
	}
</script>

<div class="cols small" class:nomix={!hasMix} class:nofmt={!hasFmt} aria-hidden="true">
	<span class="c-no">#</span><span>Title</span>{#if hasMix}<span class="mix">Key</span><span
			class="mix bpm"
		>
			BPM
		</span>{/if}{#if hasFmt}<span class="fmt">Format</span>{/if}<span class="len">Time</span><span
		class="more-space"
	></span><span></span>
</div>
<!-- One Tab stop for the whole list: arrows move between tracks and across a track's
     buttons (lib/roving.ts). -->
<div class="tl" use:roving>
	<p class="sr-only">
		Up and down arrows move between tracks, left and right between a track’s buttons.
	</p>
	{#each release.media as medium (medium.id)}
		{#if multiDisc || medium.title}
			<h3 class="disc">
				<Icon name="disc" size={16} />
				<span>Disc {medium.position}{medium.title ? ` — ${medium.title}` : ''}</span>
				{#if medium.format}<span class="faint small">{medium.format}</span>{/if}
			</h3>
		{/if}
		<ol class="tracklist">
			{#each medium.tracks as t (t.id)}
				{@const playing = player.isCurrent(t.id)}
				{@const playable = canPlay(t.files[0])}
				{@const tc = trackLiner(credits, t.id)}
				{@const p = byId.get(t.id)}
				<li
					id="track-{t.id}"
					class:missing={!t.files.length}
					class:playing
					class:selected={selected === t.id && !picking}
					class:chosen={!!selection?.has(t.id)}
				>
					<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
					<div
						class="row"
						class:nomix={!hasMix}
						class:nofmt={!hasFmt}
						class:can-play={playable}
						class:picking={picking && !!p}
						onclick={(e) => rowPlay(e, t.id, playable)}
						ondblclick={(e) => rowPlay(e, t.id, playable)}
					>
						{#if picking && p && selection}
							<label class="no tick">
								<input
									type="checkbox"
									checked={selection.has(t.id)}
									onclick={(e) => selection.pick(order, order.indexOf(t.id), e.shiftKey)}
								/>
								<span class="sr-only">Select {t.title}</span>
							</label>
						{:else if playable && !picking}
							<button
								class="no tabular"
								onclick={() => onplay(t.id)}
								aria-label={playing && player.playing ? `Pause ${t.title}` : `Play ${t.title}`}
							>
								<span class="num">
									{#if playing}<Playing />{:else}{t.number}{/if}
								</span>
								<span class="icon">
									<Icon name={playing && player.playing ? 'pauseSolid' : 'playSolid'} size={14} />
								</span>
							</button>
						{:else}
							<span class="no tabular"><span class="num">{t.number}</span></span>
						{/if}
						<span class="title">
							<span class="name">{t.title}</span>
							{#if t.artist_credit.length}
								<span class="small muted"><Credits credit={t.artist_credit} /></span>
							{/if}
							{#if !t.files.length}
								<span class="small faint">Not in library</span>
							{:else if !playable}
								<span class="small faint">
									{formatLine(t.files[0])} · can't play in this browser
								</span>
							{/if}
						</span>
						{#if hasMix}
							<span class="mix key muted">
								{#if t.files[0]?.key}<span class="sr-only">Key</span>{/if}
								<KeyCell file={t.files[0]} />
							</span>
							<span class="mix bpm tabular muted">
								{#if t.files[0]?.tempo?.bpm}<span class="sr-only">Tempo</span>{/if}
								{listBpm(t.files[0]?.tempo?.bpm)}
								{#if t.files[0]?.tempo?.bpm}<span class="sr-only">BPM</span>{/if}
							</span>
						{/if}
						{#if hasFmt}
							<span class="fmt small faint">{t.files[0] ? formatLine(t.files[0]) : ''}</span>
						{/if}
						<span class="len tabular muted">
							<span class="sr-only">Length</span>
							{duration(t.length_ms)}
						</span>
						{#if tc.length}
							<button
								class="more"
								aria-expanded={!!open[t.id]}
								aria-controls="tc-{t.id}"
								aria-label="Credits for {t.title}"
								onclick={() => (open[t.id] = !open[t.id])}
							>
								<Icon name="chevron" size={16} />
							</button>
						{:else}
							<span class="more-space"></span>
						{/if}
						{#if p && t.files.length}
							<TrackMenu
								tracks={[p]}
								label={t.title}
								album={false}
								extra={tc.length
									? [
											{
												label: open[t.id] ? 'Hide credits' : 'Show credits',
												icon: 'chevron',
												run: () => (open[t.id] = !open[t.id])
											}
										]
									: []}
							/>
						{:else}
							<span></span>
						{/if}
					</div>
					{#if open[t.id]}
						<div class="tc" id="tc-{t.id}">
							<LinerList rows={tc} compact />
						</div>
					{/if}
				</li>
			{/each}
		</ol>
	{/each}
</div>

<style>
	.disc {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.9rem;
		margin: 1.25rem 0 0.4rem;
		color: var(--fg-muted);
	}
	.disc:first-of-type {
		margin-top: 0;
	}
	.tracklist {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.tracklist li {
		border-bottom: 1px solid var(--border);
		scroll-margin-top: 4rem;
	}
	.cols,
	.row {
		display: grid;
		grid-template-columns: 2.5rem minmax(0, 1fr) 2.5rem 3rem 11.5rem 3.5rem 2rem var(--menu-col);
		gap: 0.75rem;
		align-items: center;
	}
	.cols.nomix,
	.row.nomix {
		grid-template-columns: 2.5rem minmax(0, 1fr) 11.5rem 3.5rem 2rem var(--menu-col);
	}
	.cols.nofmt,
	.row.nofmt {
		grid-template-columns: 2.5rem minmax(0, 1fr) 2.5rem 3rem 3.5rem 2rem var(--menu-col);
	}
	.cols.nomix.nofmt,
	.row.nomix.nofmt {
		grid-template-columns: 2.5rem minmax(0, 1fr) 3.5rem 2rem var(--menu-col);
	}
	.bpm {
		text-align: right;
	}
	.cols {
		padding: 0 0.5rem 0.45rem;
		border-bottom: 1px solid var(--border);
		color: var(--fg-muted);
		font-weight: 600;
		font-size: 0.78rem;
	}
	.c-no {
		text-align: right;
	}
	/* Keyboard focus anywhere in a row washes the whole row, as the pointer does. */
	.tracklist li:has(:focus-visible),
	.tracklist li:hover {
		background: var(--bg-hover);
	}
	/* Arriving from search or the player: the row is marked, then the mark fades. */
	.tracklist li:target {
		animation: found 2.4s cubic-bezier(0.16, 1, 0.3, 1);
	}
	@keyframes found {
		from,
		40% {
			background: var(--bg-lift);
			box-shadow: inset 0 0 0 1px var(--fg-faint);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.tracklist li:target {
			animation: none;
			background: var(--bg-lift);
		}
	}
	/* Missing from the library: faint text, said in words, never faded below contrast. */
	.tracklist li.missing .name,
	.tracklist li.missing .no,
	.tracklist li.missing .len {
		color: var(--fg-faint);
	}
	.row.can-play {
		cursor: default;
	}
	.tracklist li.playing {
		background: var(--bg-elev);
	}
	.tracklist li.playing .name {
		color: var(--accent-ink);
	}
	.row {
		padding: 0.5rem 0.5rem;
	}
	.fmt {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.no {
		display: grid;
		place-items: center end;
		border: 0;
		background: none;
		padding: 0;
		color: var(--fg-muted);
		cursor: pointer;
		height: 1.8rem;
	}
	button.no:focus-visible {
		outline: 2px solid var(--focus);
		border-radius: var(--r-xs);
	}
	.no > * {
		grid-area: 1 / 1;
	}
	.no .icon {
		display: none;
		color: var(--accent-ink);
	}
	/* Hovering anywhere on a row turns its number into the play glyph. */
	.row:hover button.no .num,
	button.no:focus-visible .num {
		visibility: hidden;
	}
	.row:hover button.no .icon,
	button.no:focus-visible .icon {
		display: grid;
	}
	.tracklist li.selected {
		background: var(--bg-lift);
	}
	/* Picked while selecting: lifted ink and a paper-white edge, never violet. */
	.tracklist li.chosen {
		background: var(--bg-elev);
		box-shadow: inset 2px 0 0 var(--fg);
	}
	.row.picking {
		cursor: pointer;
	}
	.tick input {
		width: 18px;
		height: 18px;
		margin: 0;
	}
	.title {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 550;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.len {
		text-align: right;
	}
	.more {
		display: grid;
		place-items: center;
		width: 2rem;
		height: 2rem;
		border: 0;
		border-radius: 50%;
		background: none;
		color: var(--fg-muted);
		cursor: pointer;
		transition: transform 0.15s;
	}
	.more:hover {
		background: var(--bg-hover);
	}
	.more[aria-expanded='true'] {
		transform: rotate(180deg);
	}
	.more:focus-visible {
		outline: 2px solid var(--focus);
	}
	.more-space {
		width: 2rem;
	}
	/* A track's credits: the liner note's lines, indented to the title. */
	.tc {
		padding: 0 0.5rem 0.4rem calc(2.5rem + 1.25rem);
		max-width: 52rem;
	}
	@media (max-width: 1100px) {
		.cols,
		.row {
			grid-template-columns: 2.5rem minmax(0, 1fr) 2.5rem 3rem 3.5rem 2rem var(--menu-col);
		}
		.cols.nomix,
		.row.nomix {
			grid-template-columns: 2.5rem minmax(0, 1fr) 3.5rem 2rem var(--menu-col);
		}
		.fmt {
			display: none;
		}
	}
	@media (pointer: coarse) {
		.row {
			min-height: 52px;
			padding-block: 0.25rem;
		}
		.row.can-play {
			cursor: pointer;
		}
	}
	/* Phones: number, title, time, menu. Credits open from the menu. */
	@media (max-width: 760px) {
		.cols,
		.row,
		.cols.nomix,
		.row.nomix,
		.cols.nofmt,
		.row.nofmt,
		.cols.nomix.nofmt,
		.row.nomix.nofmt {
			grid-template-columns: 2rem minmax(0, 1fr) 3rem var(--menu-col);
			gap: 0.5rem;
		}
		.mix,
		.more,
		.more-space {
			display: none;
		}
		.tc {
			padding-left: 2.5rem;
		}
	}

	/* The ⋯ column is as wide as the ⋯ button on every row, also where a missing track has
	   none, so the times stay in one column. */
	.cols,
	.row {
		--menu-col: 2rem;
	}
	@media (pointer: coarse) {
		.cols,
		.row {
			--menu-col: 44px;
		}
	}
</style>
