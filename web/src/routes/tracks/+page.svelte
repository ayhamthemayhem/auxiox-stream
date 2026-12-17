<script lang="ts">
	// Every track with a file, as a crate to dig through: sort by title, tempo or key, narrow
	// to a tempo range and a key (with the keys that mix into it), match what is playing,
	// and play the list from any row (SCAN-009). Filters live in the URL. The list saves as a
	// playlist, and Select picks rows to play or add together.
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import KeyCell from '#lib/components/KeyCell.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import Playing from '#lib/components/Playing.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import TrackMenu from '#lib/components/TrackMenu.svelte';
	import { count, duration, formatBpm, listBpm, longDuration } from '#lib/format.js';
	import { WHEEL, wheelKey } from '#lib/keys.js';
	import { Paged } from '#lib/paged.svelte.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import { stats } from '#lib/stores/stats.svelte.js';
	import { listedTrack } from '#lib/play.js';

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
	/** Sorted or filtered by tempo or key: phones then show Key and BPM in place of Time. */
	const tuned = $derived(filtered || sort !== 'title');

	function number(v: string | null): number | undefined {
		const n = v ? Number(v) : NaN;
		return Number.isFinite(n) && n > 0 ? n : undefined;
	}

	/** One page of the filtered list. */
	function fetchPage(cursor: string | null, limit = 100) {
		return call(
			api.GET('/api/v1/library/tracks', {
				params: {
					query: {
						limit,
						sort,
						...(bpmMin != null ? { bpm_min: bpmMin } : {}),
						...(bpmMax != null ? { bpm_max: bpmMax } : {}),
						...(key ? { key: key.camelot, mix } : {}),
						...(cursor ? { cursor } : {})
					}
				}
			})
		);
	}

	const list = new Paged<Item>((cursor) => fetchPage(cursor));

	/** Play takes in the whole filtered list, not just the rows loaded so far (up to 5,000). */
	const PLAY_MAX = 5000;
	async function everything(): Promise<Item[]> {
		if (list.done) return list.items;
		const out: Item[] = [];
		let cursor: string | null = null;
		do {
			const page = await fetchPage(cursor, 500);
			out.push(...page.items);
			cursor = page.next_cursor ?? null;
		} while (cursor && out.length < PLAY_MAX);
		return out.slice(0, PLAY_MAX);
	}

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
		clearTimeout(bpmTimer);
		const v = number((e.currentTarget as HTMLInputElement).value);
		update({ [which]: v != null ? String(v) : null });
	}

	// A tempo applies while it is typed (once it is a whole tempo), so the list and its spec
	// line never disagree with what the field shows.
	let bpmTimer: ReturnType<typeof setTimeout> | undefined;
	function typeBpm(which: 'bpm_min' | 'bpm_max', e: Event) {
		clearTimeout(bpmTimer);
		const el = e.currentTarget as HTMLInputElement;
		bpmTimer = setTimeout(() => {
			const v = number(el.value);
			if (v != null && v < 30) return;
			if (v === (which === 'bpm_min' ? bpmMin : bpmMax)) return;
			update({ [which]: v != null ? String(v) : null });
		}, 450);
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

	const playable = listedTrack;

	let starting = $state(false);
	/** Plays the list from a row (a second click on the playing row pauses), or from the top. */
	async function shuffle() {
		starting = true;
		try {
			const all = await everything();
			player.shuffle(all.map(playable), {
				label: filtered ? `Tracks: ${spec}` : 'Tracks',
				href: `/tracks${page.url.search}`
			});
		} finally {
			starting = false;
		}
	}

	async function play(start?: number) {
		const id = start != null ? list.items[start]?.id : undefined;
		if (id && player.isCurrent(id)) return player.toggle();
		starting = true;
		try {
			const all = await everything();
			const at = id
				? Math.max(
						0,
						all.findIndex((t) => t.id === id)
					)
				: 0;
			player.play(all.map(playable), at, {
				label: filtered ? `Tracks: ${spec}` : 'Tracks',
				href: `/tracks${page.url.search}`
			});
		} finally {
			starting = false;
		}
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

	/** What the filters keep, as a playlist name: "8A and neighbours, 120–128 BPM". */
	const filterName = $derived.by(() => {
		const parts: string[] = [];
		if (key) parts.push(mix ? `${key.camelot} and neighbours` : key.camelot);
		if (bpmMin != null && bpmMax != null)
			parts.push(`${formatBpm(bpmMin)}–${formatBpm(bpmMax)} BPM`);
		else if (bpmMin != null) parts.push(`${formatBpm(bpmMin)} BPM and up`);
		else if (bpmMax != null) parts.push(`up to ${formatBpm(bpmMax)} BPM`);
		return parts.join(', ');
	});

	/** On phones the filters fold away behind a button that says how many are on. */
	let showFilters = $state(false);
	const activeFilters = $derived(
		(key ? 1 : 0) + (bpmMin != null || bpmMax != null ? 1 : 0) + (sort !== 'title' ? 1 : 0)
	);

	let saving = $state(false);
	/** Offers the whole filtered list (not only the loaded rows) to a playlist. */
	async function saveAll() {
		saving = true;
		try {
			const all = (await everything()).map(playable);
			picker.open(all, filtered ? filterName : 'All tracks', filtered ? filterName : '');
		} finally {
			saving = false;
		}
	}

	// Select: rows to play or add together. Shift+click picks a run of rows.
	let selecting = $state(false);
	const selected = new SvelteSet<string>();
	let anchor: number | null = null;
	const chosen = $derived(list.items.filter((t) => selected.has(t.id)).map(playable));

	function pick(i: number, e: MouseEvent) {
		const id = list.items[i].id;
		const on = !selected.has(id);
		if (e.shiftKey && anchor != null) {
			const [a, b] = anchor < i ? [anchor, i] : [i, anchor];
			for (const t of list.items.slice(a, b + 1)) {
				if (on) selected.add(t.id);
				else selected.delete(t.id);
			}
		} else if (on) selected.add(id);
		else selected.delete(id);
		anchor = i;
	}

	function stopSelecting() {
		selecting = false;
		selected.clear();
		anchor = null;
	}

	/** The row last clicked: marked, so a double click is seen to be next. */
	let marked = $state<string | null>(null);

	/** A tap on a touch screen plays the row (or picks it while selecting); a double click
	 *  too, and a single click marks it. */
	function rowTap(e: MouseEvent, i: number) {
		if ((e.target as Element).closest('a, button, input, label, [popover]')) return;
		if (selecting) {
			if (e.type === 'click') pick(i, e);
		} else if (e.type === 'dblclick' || matchMedia('(pointer: coarse)').matches) void play(i);
		else marked = list.items[i]?.id ?? null;
	}
</script>

<PageTitle value="Tracks" />

<div class="page">
	<div class="page-head">
		<div>
			<h1>Tracks</h1>
			<p class="spec">{spec}</p>
		</div>
		<div class="actions">
			{#if !selecting}
				<button class="btn play" onclick={() => play()} disabled={!list.items.length || starting}>
					<Icon name="playSolid" size={16} /> Play
				</button>
			{/if}
			{#if !selecting}
				<!-- Saves the whole filtered list; while selecting, the selection bar adds the chosen ones. -->
				<button class="btn wide" onclick={saveAll} disabled={!list.items.length || saving}>
					<Icon name="playlistAdd" size={18} /> Save as playlist
				</button>
			{/if}
			<button
				class="btn ghost"
				aria-pressed={selecting}
				onclick={() => (selecting ? stopSelecting() : (selecting = true))}
				disabled={!list.items.length}
			>
				{selecting ? 'Done' : 'Select'}
			</button>
			{#if !selecting}
				<!-- Phones: Play and Select stay; the rest is one ⋯ away. -->
				<span class="phone-only">
					<Menu
						label="More for these tracks"
						title={filtered ? `Tracks: ${spec}` : 'Tracks'}
						items={[
							{
								label: 'Shuffle',
								icon: 'shuffle',
								run: () => void shuffle(),
								disabled: !list.items.length || starting
							},
							{
								label: 'Save as playlist…',
								icon: 'playlistAdd',
								run: () => void saveAll(),
								disabled: !list.items.length || saving
							}
						]}
					/>
				</span>
			{/if}
		</div>
	</div>

	<button
		class="btn filters-toggle"
		aria-expanded={showFilters}
		aria-controls="filters"
		onclick={() => (showFilters = !showFilters)}
	>
		<Icon name="sources" size={18} />
		{activeFilters ? `Sort and filter · ${activeFilters}` : 'Sort and filter'}
	</button>
	<div
		id="filters"
		class="filters"
		class:open={showFilters}
		role="group"
		aria-label="Sort and filter"
	>
		<label class="field">
			<span>Sort by</span>
			<select class="input" value={sort} onchange={(e) => update({ sort: e.currentTarget.value })}>
				{#each SORTS as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
			</select>
		</label>
		<div class="field" role="group" aria-labelledby="tempo-label">
			<span id="tempo-label">Tempo (BPM)</span>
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
					oninput={(e) => typeBpm('bpm_min', e)}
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
					oninput={(e) => typeBpm('bpm_max', e)}
					onchange={(e) => setBpm('bpm_max', e)}
				/>
			</div>
		</div>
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
		<p class="hint small muted">
			Key and tempo come from analysing the files. Keys that mix sit next to each other on the
			Camelot wheel; Match what’s playing finds those within 6% of the playing track’s tempo.
		</p>
		<!-- Match first and Clear last, so nothing moves when filters come and go; the reason
		     Match is off sits under it. -->
		<div class="buttons">
			<div class="match">
				<button
					class="btn"
					onclick={matchPlaying}
					disabled={!canMatch}
					aria-describedby={canMatch ? undefined : 'match-why'}
				>
					Match what’s playing
				</button>
				{#if !canMatch}
					<p class="why small muted" id="match-why">
						{player.current ? 'No key or tempo known for it yet' : 'Play a track first'}
					</p>
				{/if}
			</div>
			<!-- Its place is kept while there is nothing to clear (hidden, out of the Tab order). -->
			<button class="btn ghost" class:reserved={!filtered} onclick={clear}>Clear filters</button>
		</div>
	</div>

	{#if pending}
		<p class="small muted note" role="status">
			Working out tempo and key: {count(pending, 'track')} to go. Tracks without them are left out of
			these filters until then.
		</p>
	{/if}

	{#if list.done && !list.items.length && !list.error}
		<div class="empty">
			{#if filtered}
				<p>No tracks match these filters.</p>
				<p class="small muted">
					Try a wider tempo range{key && !mix ? ', or include the keys that mix' : ''}.
					{#if pending}Tracks still being analysed show up once their tempo and key are known.{/if}
				</p>
				<button class="btn" onclick={clear}>Clear filters</button>
			{:else}
				<p class="muted">No tracks yet. They appear here once the library is scanned.</p>
			{/if}
		</div>
	{/if}

	{#if list.items.length}
		<div class="cols small" class:selecting class:tuned aria-hidden="true">
			{#if selecting}<span></span>{/if}<span></span><span>Title</span><span class="key">
				Key
			</span><span class="num bpm"> BPM </span><span class="num len">Time</span><span></span>
		</div>
	{/if}
	<ol class="tracks" class:selecting class:tuned>
		{#each list.items as t, i (t.id)}
			{@const playing = player.isCurrent(t.id)}
			<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
			<li
				class:playing
				class:chosen={selected.has(t.id)}
				class:marked={marked === t.id && !selecting}
				onclick={(e) => rowTap(e, i)}
				ondblclick={(e) => rowTap(e, i)}
			>
				{#if selecting}
					<label class="tick">
						<input type="checkbox" checked={selected.has(t.id)} onclick={(e) => pick(i, e)} />
						<span class="sr-only">Select {t.title}</span>
					</label>
				{/if}
				<button class="art" onclick={() => play(i)} aria-label="Play {t.title}">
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
							href="/albums/{t.album_id}?edition={t.release_id}#track-{t.id}"
						>
							{t.release_title}
						</a>
					</div>
				</div>
				<span class="key"><KeyCell file={t.file} /></span>
				<span class="num tabular muted bpm">{listBpm(t.file.tempo?.bpm)}</span>
				<span class="num small muted tabular len">{duration(t.length_ms)}</span>
				<TrackMenu tracks={[playable(t)]} label={t.title} />
			</li>
		{/each}
	</ol>
	<LoadMore more={() => list.more()} done={list.done} loading={list.loading} />
	{#if list.error}
		<LoadFailed what="the tracks" error={list.error} onretry={() => list.retry()} />
	{/if}

	{#if selecting && selected.size}
		<div class="selbar" role="region" aria-label="Selected tracks">
			<span class="count tabular">{count(selected.size, 'track')} selected</span>
			<button class="btn play" onclick={() => player.play(chosen, 0, null)}>
				<Icon name="playSolid" size={16} /> Play
			</button>
			<button class="btn wide" onclick={() => player.playNext(chosen)}>
				<Icon name="playNext" size={18} /> Play next
			</button>
			<button class="btn wide" onclick={() => player.addToQueue(chosen)}>
				<Icon name="queue" size={18} /> Add to queue
			</button>
			<button class="btn wide" onclick={() => picker.open(chosen, count(chosen.length, 'track'))}>
				<Icon name="playlistAdd" size={18} /> Add to playlist
			</button>
			<!-- Phones: the three as one menu, named in words rather than three look-alike icons. -->
			<span class="phone-only">
				<TrackMenu tracks={chosen} label="{count(chosen.length, 'track')} selected" album={false} />
			</span>
			<button class="btn ghost" onclick={() => selected.clear()}>Clear</button>
		</div>
	{/if}
	<p class="sr-only" role="status">
		{selecting ? `${count(selected.size, 'track')} selected` : ''}
	</p>
</div>

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem 1.25rem;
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
	.field > span {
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
		align-items: flex-start;
		gap: 0.5rem;
		margin-left: auto;
	}
	.match {
		display: grid;
		gap: 0.3rem;
	}
	.reserved {
		visibility: hidden;
	}
	.hint {
		order: 1;
		flex-basis: 100%;
		max-width: 46rem;
		margin: 0;
	}
	.note {
		margin: 0 0 0.75rem;
	}
	.why {
		margin: 0;
	}
	.empty {
		padding: 1rem 0;
	}
	.empty p {
		margin: 0 0 0.5rem;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
	}
	.cols,
	li {
		display: grid;
		grid-template-columns: 44px minmax(0, 1fr) 2.5rem 3rem 3rem 2rem;
		gap: 0.85rem;
		align-items: center;
	}
	.cols.selecting,
	.selecting li {
		grid-template-columns: 1.25rem 44px minmax(0, 1fr) 2.5rem 3rem 3rem 2rem;
	}
	.tick {
		display: grid;
		place-items: center;
		height: 44px;
		cursor: pointer;
	}
	.tick input {
		width: 18px;
		height: 18px;
		margin: 0;
	}
	li.chosen {
		background: var(--bg-elev);
		box-shadow: inset 2px 0 0 var(--fg);
	}
	.selecting li {
		cursor: pointer;
	}
	/* The selection floats above the player: the only thing on the page with a shadow. */
	.selbar {
		position: sticky;
		bottom: calc(var(--chrome-bottom, 0px) + 0.75rem);
		z-index: 5;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-top: 1rem;
		padding: 0.6rem 0.75rem;
		background: var(--bg-lift);
		border: 1px solid var(--border);
		box-shadow: var(--shadow);
	}
	.selbar .count {
		margin-right: auto;
		font-weight: 650;
	}
	.phone-only {
		display: none;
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
	.tracks {
		list-style: none;
		margin: 0;
		padding: 0;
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
	/* Hovering anywhere on a row shows the play glyph on its cover. */
	li:hover .glyph,
	.art:focus-visible .glyph,
	li.playing .glyph {
		display: grid;
	}
	li.marked {
		background: var(--bg-lift);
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
	/* One line of text, so a long credit ends in an ellipsis instead of mid-word. */
	.sub {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.filters-toggle {
		display: none;
	}
	li .key {
		font-weight: 600;
		font-size: 0.85rem;
	}
	@media (pointer: coarse) {
		li {
			cursor: pointer;
		}
		/* A taller hit area for the album link without moving the text. */
		.sub a {
			padding-block: 0.7rem;
		}
		.cols > :last-child {
			width: 44px;
		}
	}
	@media (max-width: 760px) {
		/* Phones: cover, title, time, menu, like an album's tracklist; Key and BPM take the
		   place of Time once the list is sorted or filtered by them. */
		.cols,
		li {
			grid-template-columns: 44px minmax(0, 1fr) 3rem auto;
			gap: 0.6rem;
		}
		.cols.selecting,
		.selecting li {
			grid-template-columns: 1.25rem 44px minmax(0, 1fr) 3rem auto;
		}
		.key,
		.bpm {
			display: none;
		}
		.cols.tuned,
		.tuned li {
			grid-template-columns: 44px minmax(0, 1fr) 2.25rem 2.5rem auto;
		}
		.cols.tuned.selecting,
		.tuned.selecting li {
			grid-template-columns: 1.25rem 44px minmax(0, 1fr) 2.25rem 2.5rem auto;
		}
		.tuned .key,
		.tuned .bpm,
		.cols.tuned .key,
		.cols.tuned .bpm {
			display: revert;
		}
		.tuned .len,
		.cols.tuned .len {
			display: none;
		}
		.buttons {
			margin-left: 0;
		}
		.filters-toggle {
			display: inline-flex;
			min-height: 44px;
			margin-bottom: 0.75rem;
		}
		.filters:not(.open) {
			display: none;
		}
		.wide {
			display: none;
		}
		.phone-only {
			display: contents;
		}
		.actions .btn,
		.selbar .btn {
			min-height: 44px;
		}
		.selbar {
			bottom: calc(var(--chrome-bottom, 0px) + 0.5rem);
			flex-wrap: wrap;
		}
	}
</style>
