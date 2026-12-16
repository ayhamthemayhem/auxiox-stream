<script lang="ts">
	// Tracklist by medium (§6.7 section 1): disc format and title, per-track artist when it
	// differs from the album's, key and tempo (SCAN-009), local quality, missing tracks
	// greyed; a track expands to show its credits.
	import type { Schemas } from '#lib/api/client.js';
	import { creditDetails, creditHref, fullTrackCredits, groupByRole } from '#lib/credits.js';
	import { duration, formatBpm, formatLine, keyTitle } from '#lib/format.js';
	import { player } from '#lib/stores/player.svelte.js';
	import Credits from './Credits.svelte';
	import Icon from './Icon.svelte';
	import Playing from './Playing.svelte';

	let {
		release,
		credits,
		onplay
	}: {
		release: Schemas['ReleaseDetail'];
		credits: Schemas['CreditEntry'][];
		/** Plays the release from this track. */
		onplay: (trackId: string) => void;
	} = $props();

	let open = $state<Record<string, boolean>>({});
	const multiDisc = $derived(release.media.length > 1);

	function fileSummary(t: Schemas['Track']) {
		return t.files[0] ? formatLine(t.files[0]) : 'Not in library';
	}
</script>

<div class="cols small" aria-hidden="true">
	<span class="c-no">#</span><span>Title</span><span class="mix">Key</span><span class="mix bpm">
		BPM
	</span><span class="fmt">Format</span><span class="len">Time</span><span></span>
</div>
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
			{@const playing = player.current?.track_id === t.id}
			{@const tc = fullTrackCredits(credits, t.id)}
			<li id="track-{t.id}" class:missing={!t.files.length} class:playing>
				<div class="row">
					{#if t.files.length}
						<button class="no tabular" onclick={() => onplay(t.id)} aria-label="Play {t.title}">
							<span class="num">
								{#if playing}<Playing />{:else}{t.number}{/if}
							</span>
							<span class="icon"><Icon name="playSolid" size={14} /></span>
						</button>
					{:else}
						<span class="no tabular muted"><span class="num">{t.number}</span></span>
					{/if}
					<span class="title">
						<span class="name">{t.title}</span>
						{#if t.artist_credit.length}
							<span class="small muted"><Credits credit={t.artist_credit} /></span>
						{/if}
					</span>
					<span class="mix key tabular muted" title={keyTitle(t.files[0])}>
						{t.files[0]?.key?.camelot ?? ''}
					</span>
					<span class="mix bpm tabular muted">{formatBpm(t.files[0]?.tempo?.bpm)}</span>
					<span class="fmt small faint">{fileSummary(t)}</span>
					<span class="len tabular muted">{duration(t.length_ms)}</span>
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
						<span></span>
					{/if}
				</div>
				{#if open[t.id]}
					<div class="tc small" id="tc-{t.id}">
						{#each groupByRole(tc) as g (g.category)}
							{#each g.roles as r (r.key)}
								<div>
									<span class="role">{r.name}</span>
									<span class="faint">—</span>
									{#each r.credits as c, i (c.id)}
										{@const href = creditHref(c)}
										{@const d = creditDetails({ ...c, track_numbers: [] })}
										{#if href}<a class="link" {href}>
												{c.name}
											</a>{:else}{c.name}{/if}{#if d.length}<span class="muted extra">
												({d.join(', ')})
											</span>{/if}{#if !c.track_ids.length}<span class="faint extra">
												(all tracks)
											</span>{/if}{#if i < r.credits.length - 1},
										{/if}
									{/each}
								</div>
							{/each}
						{/each}
					</div>
				{/if}
			</li>
		{/each}
	</ol>
{/each}

<style>
	.disc {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.95rem;
		margin: 1.25rem 0 0.4rem;
		color: var(--fg-muted);
	}
	.disc:first-child {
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
		grid-template-columns: 2.5rem minmax(0, 1fr) 2.5rem 3rem 11.5rem 3.5rem 2rem;
		gap: 0.75rem;
		align-items: center;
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
	.tracklist li:hover,
	.tracklist li:target {
		background: var(--bg-hover);
	}
	.tracklist li.missing {
		opacity: 0.45;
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
		border-radius: 0;
	}
	.no > * {
		grid-area: 1 / 1;
	}
	.no .icon {
		display: none;
		color: var(--accent-ink);
	}
	button.no:hover .num,
	button.no:focus-visible .num {
		visibility: hidden;
	}
	button.no:hover .icon,
	button.no:focus-visible .icon {
		display: grid;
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
		border-radius: 0;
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
	.extra {
		margin-left: 0.25em;
	}
	.tc {
		display: grid;
		gap: 0.2rem;
		padding: 0.1rem 0.5rem 0.7rem calc(2.5rem + 1.25rem);
		line-height: 1.55;
	}
	.role {
		font-weight: 650;
	}
	@media (max-width: 1100px) {
		.cols,
		.row {
			grid-template-columns: 2.5rem minmax(0, 1fr) 2.5rem 3rem 3.5rem 2rem;
		}
		.fmt {
			display: none;
		}
	}
	@media (max-width: 760px) {
		.cols,
		.row {
			grid-template-columns: 2rem minmax(0, 1fr) 3rem 2rem;
			gap: 0.5rem;
		}
		.mix {
			display: none;
		}
		.tc {
			padding-left: 2.5rem;
		}
	}
</style>
