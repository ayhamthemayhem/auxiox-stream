<script lang="ts">
	// Every track with a file, as a crate to dig through: sort by title, tempo or key, narrow
	// to a tempo range and a key (with the keys that mix into it), match what is playing,
	// and play the list from any row (SCAN-009). Filters live in the URL.
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Playing from '#lib/components/Playing.svelte';
	import { count, duration, formatBpm, keyTitle, longDuration } from '#lib/format.js';
	import { WHEEL, wheelKey } from '#lib/keys.js';
	import { Paged } from '#lib/paged.svelte.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { stats } from '#lib/stores/stats.svelte.js';

	type Sort = Schemas['TrackSort'];
	type Item = Schemas['TrackItem'];
	const SORTS: { value: Sort; label: string; spec: string }[] = [
		{ value: 'title', label: 'Title', spec: 'title' },
		{ value: 'bpm', label: 'Tempo', spec: 'tempo' },
		{ value: 'key', label: 'Key', spec: 'key, then tempo' }
	];
	/** "Match what's playing" takes in tracks within this share of its tempo (a pitch fader's range). */
	const PITCH_RANGE = 0.06;

	const params = $derived(page.url.searchParams);
	const sort = $derived((params.get('sort') as Sort) || 'title');
	const bpmMin = $derived(number(params.get('bpm_min')));
	const bpmMax = $derived(number(params.get('bpm_max')));
	const key = $derived(wheelKey(params.get('key')));
	const mix = $derived(params.get('mix') === '1');
	const filtered = $derived(bpmMin != null || bpmMax != null || !!key);

	function number(v: string | null): number | undefined {
		const n = v ? Number(v) : NaN;
		return Number.isFinite(n) && n > 0 ? n : undefined;
	}

	const list = new Paged<Item>((cursor) =>
		call(
			api.GET('/api/v1/library/tracks', {
				params: {
					query: {
						limit: 100,
						sort,
						...(bpmMin != null ? { bpm_min: bpmMin } : {}),
						...(bpmMax != null ? { bpm_max: bpmMax } : {}),
						...(key ? { key: key.camelot, mix } : {}),
						...(cursor ? { cursor } : {})
					}
				}
			})
		)
	);

	$effect(() => {
		void [sort, bpmMin, bpmMax, key, mix];
		void live.libraryVersion;
		// untrack: reset() reads the list state it writes; the effect must not depend on it.
		untrack(() => void list.reset());
	});

	$effect(() => {
		void stats.refresh(live.libraryVersion);
	});

	/** Rewrites the URL's filters; `null` removes one. */
	function update(changes: Record<string, string | null>) {
		const kept = [...params.entries()].filter(([k]) => !(k in changes));
		const set = Object.entries(changes).filter((e): e is [string, string] => !!e[1]);
		const q = new URLSearchParams([...kept, ...set]).toString();
		void goto(`/tracks${q ? `?${q}` : ''}`, { replace: true, reset: false });
	}

	function setBpm(which: 'bpm_min' | 'bpm_max', e: Event) {
		const v = number((e.currentTarget as HTMLInputElement).value);
		update({ [which]: v != null ? String(v) : null });
	}

	const current = $derived(player.current?.file);
	const canMatch = $derived(!!current?.key || !!current?.tempo);

	/** Tracks that mix with what is playing: its key and its neighbours, within the pitch range. */
	function matchPlaying() {
		const bpm = current?.tempo?.bpm;
		update({
			key: current?.key?.camelot ?? null,
			mix: current?.key ? '1' : null,
			bpm_min: bpm ? String(Math.floor(bpm * (1 - PITCH_RANGE))) : null,
			bpm_max: bpm ? String(Math.ceil(bpm * (1 + PITCH_RANGE))) : null,
			sort: bpm ? 'bpm' : 'key'
		});
	}

	function clear() {
		update({ key: null, mix: null, bpm_min: null, bpm_max: null });
	}

	function playable(t: Item): Schemas['PlayableTrack'] {
		return {
			track_id: t.id,
			release_id: t.release_id,
			album_id: t.album_id,
			release_title: t.release_title,
			cover_image_id: t.cover_image_id,
			title: t.title,
			artist_credit: t.artist_credit,
			disc: t.disc,
			position: t.position,
			length_ms: t.length_ms,
			file_id: t.file.id,
			file: t.file
		};
	}

	function play(start = 0) {
		player.play(list.items.map(playable), start);
	}

	const spec = $derived.by(() => {
		const parts: string[] = [];
		if (key)
			parts.push(mix ? `${key.camelot} and the keys that mix with it` : `${key.camelot} only`);
		if (bpmMin != null && bpmMax != null)
			parts.push(`${formatBpm(bpmMin)}–${formatBpm(bpmMax)} BPM`);
		else if (bpmMin != null) parts.push(`from ${formatBpm(bpmMin)} BPM`);
		else if (bpmMax != null) parts.push(`up to ${formatBpm(bpmMax)} BPM`);
		if (!parts.length && stats.value) {
			parts.push(count(stats.value.tracks, 'track'), longDuration(stats.value.total_duration_ms));
		}
		parts.push(`by ${SORTS.find((s) => s.value === sort)?.spec ?? 'title'}`);
		return parts.join(' · ');
	});
	const pending = $derived(stats.value?.pending_analysis ?? 0);
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Tracks</h1>
			<p class="spec">{spec}</p>
		</div>
		<div class="actions">
			<button class="btn play" onclick={() => play()} disabled={!list.items.length}>
				<Icon name="playSolid" size={16} /> Play
			</button>
		</div>
	</div>

	<div class="filters" role="group" aria-label="Sort and filter">
		<label class="field">
			<span>Sort by</span>
			<select class="input" value={sort} onchange={(e) => update({ sort: e.currentTarget.value })}>
				{#each SORTS as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
			</select>
		</label>
		<fieldset class="field">
			<legend>Tempo (BPM)</legend>
			<div class="range">
				<input
					class="input"
					type="number"
					inputmode="decimal"
					min="30"
					max="300"
					placeholder="From"
					aria-label="Slowest tempo"
					value={bpmMin ?? ''}
					onchange={(e) => setBpm('bpm_min', e)}
				/>
				<span class="faint" aria-hidden="true">–</span>
				<input
					class="input"
					type="number"
					inputmode="decimal"
					min="30"
					max="300"
					placeholder="To"
					aria-label="Fastest tempo"
					value={bpmMax ?? ''}
					onchange={(e) => setBpm('bpm_max', e)}
				/>
			</div>
		</fieldset>
		<label class="field">
			<span>Key</span>
			<select
				class="input"
				value={key?.camelot ?? ''}
				onchange={(e) => update({ key: e.currentTarget.value || null })}
			>
				<option value="">Any key</option>
				{#each WHEEL as k (k.camelot)}<option value={k.camelot}>
						{k.camelot} · {k.name}
					</option>{/each}
			</select>
		</label>
		<label class="check" class:off={!key}>
			<input
				type="checkbox"
				checked={mix}
				disabled={!key}
				onchange={(e) => update({ mix: e.currentTarget.checked ? '1' : null })}
			/>
			<span>Include keys that mix</span>
		</label>
		<div class="buttons">
			<button
				class="btn"
				onclick={matchPlaying}
				disabled={!canMatch}
				title={canMatch
					? 'Tracks in a key that mixes with the playing track, within 6% of its tempo'
					: 'Play a track with a known key or tempo first'}
			>
				Match what’s playing
			</button>
			{#if filtered}<button class="btn ghost" onclick={clear}>Clear filters</button>{/if}
		</div>
	</div>

	{#if pending}
		<p class="small muted note" role="status">
			Working out tempo and key: {count(pending, 'track')} to go. Tracks without them are left out of
			these filters until then.
		</p>
	{/if}

	{#if list.error}<p class="error">{list.error}</p>{/if}
	{#if list.done && !list.items.length && !list.error}
		<p class="muted">
			{#if filtered}No tracks match these filters.{:else}No tracks yet.{/if}
		</p>
	{/if}

	{#if list.items.length}
		<div class="cols small" aria-hidden="true">
			<span></span><span>Title</span><span>Key</span><span class="num">BPM</span><span class="num">
				Time
			</span>
		</div>
	{/if}
	<ol class="tracks">
		{#each list.items as t, i (t.id)}
			{@const playing = player.current?.track_id === t.id}
			<li class:playing>
				<button class="art" onclick={() => play(i)} aria-label="Play {t.title}">
					<Cover id={t.cover_image_id} title={t.release_title} size={64} />
					<span class="glyph" aria-hidden="true">
						{#if playing}<Playing />{:else}<Icon name="playSolid" size={16} />{/if}
					</span>
				</button>
				<div class="main">
					<div class="title">{t.title}</div>
					<div class="small muted sub">
						{#if t.artist_credit}<span>{t.artist_credit}</span><span>·</span>{/if}
						<a class="link" href="/albums/{t.album_id}?edition={t.release_id}#track-{t.id}">
							{t.release_title}
						</a>
					</div>
				</div>
				<span class="key tabular" title={keyTitle(t.file)}>{t.file.key?.camelot ?? ''}</span>
				<span class="num tabular muted">{formatBpm(t.file.tempo?.bpm)}</span>
				<span class="num small muted tabular">{duration(t.length_ms)}</span>
			</li>
		{/each}
	</ol>
	<LoadMore more={() => list.more()} done={list.done} loading={list.loading} />
</div>

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem 1.25rem;
		max-width: 1000px;
		margin-bottom: 1rem;
	}
	.field {
		display: grid;
		gap: 0.35rem;
		margin: 0;
		padding: 0;
		border: 0;
		min-width: 0;
	}
	.field > span,
	.field > legend {
		padding: 0;
		font-size: 0.85rem;
		font-weight: 600;
		color: var(--fg-muted);
	}
	.field select {
		width: auto;
		max-width: 14rem;
	}
	.range {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}
	.range input {
		width: 5.5rem;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 40px;
		font-size: 0.9rem;
		cursor: pointer;
	}
	.check.off {
		color: var(--fg-faint);
		cursor: default;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-left: auto;
	}
	.note {
		max-width: 1000px;
		margin: 0 0 0.75rem;
	}
	.cols,
	li {
		display: grid;
		grid-template-columns: 44px minmax(0, 1fr) 2.5rem 3rem 3rem;
		gap: 0.85rem;
		align-items: center;
	}
	.cols {
		max-width: 1000px;
		padding: 0 0.5rem 0.45rem;
		border-bottom: 1px solid var(--border);
		color: var(--fg-muted);
		font-weight: 600;
		font-size: 0.78rem;
	}
	.num {
		text-align: right;
	}
	.tracks {
		list-style: none;
		margin: 0;
		padding: 0;
		max-width: 1000px;
	}
	li {
		padding: 0.4rem 0.5rem;
		border-bottom: 1px solid var(--border);
	}
	li:hover {
		background: var(--bg-hover);
	}
	li.playing {
		background: var(--bg-elev);
	}
	li.playing .title {
		color: var(--accent-ink);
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
	.art:hover .glyph,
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
	.sub {
		display: flex;
		gap: 0.35rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.key {
		font-weight: 600;
		font-size: 0.85rem;
	}
	@media (max-width: 760px) {
		.cols,
		li {
			grid-template-columns: 44px minmax(0, 1fr) 2.25rem 2.5rem;
			gap: 0.6rem;
		}
		.cols > :last-child,
		li > :last-child {
			display: none;
		}
		.buttons {
			margin-left: 0;
		}
	}
</style>
