<script lang="ts">
	// Review queue (REV-001): albums the matcher was unsure about, with the matching
	// progress (SRC-002), sorting and "accept all above 0.85".
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import { percent, relativeTime, shortPath } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { ask } from '#lib/stores/confirm.svelte.js';

	const SORTS = [
		{ value: 'score', label: 'Score' },
		{ value: 'artist', label: 'Artist' },
		{ value: 'added', label: 'Date added' }
	];
	const STATUSES = [
		{ value: 'review', label: 'Needs review' },
		{ value: 'unmatched', label: 'Unmatched' },
		{ value: 'not_on_musicbrainz', label: 'Not on MusicBrainz' },
		{ value: 'matched', label: 'Matched' }
	];
	const BULK = 0.85;
	/** The matcher accepts on its own from this score (auxiox-enrich `auto_accept`). */
	const AUTO = 0.9;

	/** Why an album waits for a person, in words. */
	function reviewReason(it: Schemas['ReviewItem']) {
		if (it.score != null && it.score >= AUTO)
			return it.candidate_count > 1
				? 'Another edition fits as well: pick the one you have.'
				: 'The tags point at more than one release: check it.';
		if (it.score != null) return 'The best guess isn’t sure enough to accept on its own.';
		return 'No candidate found yet: search for it by hand.';
	}

	let data = $state<Schemas['ReviewPage'] | null>(null);
	let error = $state<LoadError | null>(null);
	let forbidden = $state(false);
	let busy = $state(false);
	/** Offline mode: the albums queued for matching wait until it is off. */
	let offline = $state(false);
	$effect(() => {
		void call(api.GET('/api/v1/admin/metadata')).then(
			(m) => (offline = m.offline),
			() => {}
		);
	});
	let message = $state<string | null>(null);
	$effect(() => {
		if (page.state.flash) message = page.state.flash;
	});

	const sort = $derived(page.url.searchParams.get('sort') || 'score');
	const status = $derived(page.url.searchParams.get('status') || 'review');

	$effect(() => {
		void live.libraryVersion;
		void load(status, sort);
	});

	async function load(st: string, so: string) {
		error = null;
		try {
			data = await call(api.GET('/api/v1/review', { params: { query: { status: st, sort: so } } }));
			forbidden = false;
		} catch (e) {
			data = null;
			forbidden = e instanceof ApiError && e.status === 403;
			error = forbidden ? null : loadError(e);
		}
	}

	function setParam(key: string, value: string) {
		const url = new URL(page.url.href);
		url.searchParams.set(key, value);
		void goto(url, { replace: true, reset: false });
	}

	const above = $derived(
		status === 'review' ? (data?.items.filter((i) => (i.score ?? 0) >= BULK).length ?? 0) : 0
	);

	async function bulkAccept() {
		const go = await ask({
			title: `Accept ${above} ${above === 1 ? 'match' : 'matches'}?`,
			body: `Each album that scores ${percent(BULK)} or more takes its best candidate, and its metadata is fetched from it. You can fix any of them later from the album.`,
			confirm: `Accept ${above}`
		});
		if (!go) return;
		busy = true;
		message = null;
		try {
			const r = await call(api.POST('/api/v1/review/bulk-accept', { body: { min_score: BULK } }));
			message = `Accepted ${r.count} ${r.count === 1 ? 'album' : 'albums'}.`;
			await load(status, sort);
		} catch (e) {
			message = String((e as Error).message ?? e);
		} finally {
			busy = false;
		}
	}

	const folderName = (p: string) => p.split(/[/\\]/).filter(Boolean).pop() ?? p;
	const progressPct = $derived(
		data?.progress.total ? Math.round((data.progress.matched / data.progress.total) * 100) : 0
	);
</script>

<PageTitle value="Review matches" />

<div class="page narrow">
	<div class="page-head">
		<div>
			<h1>Review matches</h1>
			<p class="spec">Albums the matcher wasn’t sure about, and those it couldn’t match</p>
		</div>
		{#if session.isAdmin}
			<a class="btn ghost" href="/admin/metadata"><Icon name="sources" size={18} /> Sources</a>
		{/if}
	</div>

	{#if forbidden || (session.loaded && !session.isAdmin)}
		<div class="card">
			<h2>Only admins can review matches</h2>
			<p class="muted">Ask an admin of this server to check albums the matcher was unsure about.</p>
			<a class="btn" href="/">Go to Home</a>
		</div>
	{:else if error}
		<LoadFailed what="the albums to review" {error} onretry={() => load(status, sort)} />
	{:else if data}
		{@const p = data.progress}
		<div class="card progress">
			<div class="row">
				<strong>{p.text}</strong>
				<span class="small muted">
					{p.review} to review · {p.unmatched} unmatched · {p.not_on_musicbrainz} not on MusicBrainz
					{#if p.pending}
						· {p.pending} queued for matching{offline ? ', on hold in offline mode' : ''}
					{/if}
					{#if p.enrich_pending}· {p.enrich_pending} being enriched{/if}
				</span>
			</div>
			<div
				class="bar"
				role="progressbar"
				aria-label="Editions matched"
				aria-valuemin="0"
				aria-valuemax={p.total}
				aria-valuenow={p.matched}
			>
				<div class="fill" style:width="{progressPct}%"></div>
			</div>
		</div>

		<div class="tools">
			<label class="field">
				Show
				<select
					class="input"
					value={status}
					onchange={(e) => setParam('status', e.currentTarget.value)}
				>
					{#each STATUSES as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
				</select>
			</label>
			<label class="field">
				Sort by
				<select
					class="input"
					value={sort}
					onchange={(e) => setParam('sort', e.currentTarget.value)}
				>
					{#each SORTS as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
				</select>
			</label>
			{#if status === 'review'}
				<button class="btn primary" disabled={busy || !above} onclick={bulkAccept}>
					<Icon name="check" size={16} /> Accept all scoring {percent(BULK)} or more
					{#if above}<span class="badge">{above}</span>{/if}
				</button>
			{/if}
		</div>
		{#if status === 'review'}
			<p class="small muted why">
				The matcher accepts from {percent(AUTO)} on its own and holds back the close calls below that;
				the button accepts those scoring {percent(BULK)} or more in one go.
			</p>
		{/if}
		{#if message}<p class="note" role="status">{message}</p>{/if}

		<ul class="items">
			{#each data.items as it (it.id)}
				<li>
					<a class="item" href="/review/{it.id}">
						<span class="pic">
							<Cover id={it.cover_image_id} title={it.title ?? folderName(it.folder)} size={64} />
						</span>
						<span class="txt">
							<span class="t">{it.title ?? folderName(it.folder)}</span>
							<span class="small muted">
								{it.artist ?? 'Unknown artist'}{it.year ? ` · ${it.year}` : ''} · {it.file_count}
								files · added {relativeTime(it.added_at)}
							</span>
							<span class="small faint folder" title={it.folder}>{shortPath(it.folder)}</span>
							{#if it.error}<span class="small error">{it.error}</span>
							{:else if it.status === 'review'}<span class="small muted">
									{reviewReason(it)}
								</span>{/if}
						</span>
						<span class="score">
							{#if it.score != null}<span class="badge accent">{percent(it.score)}</span>{/if}
							<span class="small muted">
								{it.candidate_count}
								{it.candidate_count === 1 ? 'candidate' : 'candidates'}
							</span>
						</span>
					</a>
				</li>
			{:else}
				<li class="muted empty">
					{#if status === 'review'}
						{#if data.progress.pending && offline}
							Nothing to decide. The {data.progress.pending} queued for matching wait until offline mode
							is off.
						{:else if data.progress.pending}
							Nothing to decide yet. {data.progress.pending} queued for matching may add some.
						{:else}
							Nothing waiting for a decision.
						{/if}
						{#if data.progress.unmatched}
							{data.progress.unmatched}
							{data.progress.unmatched === 1 ? 'album' : 'albums'} couldn’t be matched:
							<a class="link" href="?status=unmatched">look them up by hand</a>.
						{/if}
					{:else}
						No albums here.
					{/if}
				</li>
			{/each}
		</ul>
	{:else}
		<p class="muted">Loading…</p>
	{/if}
</div>

<style>
	.narrow {
		max-width: 1000px;
	}
	.why {
		max-width: 40rem;
		margin: -0.25rem 0 1rem;
	}
	.progress {
		display: grid;
		gap: 0.6rem;
	}
	.row {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem 1rem;
		flex-wrap: wrap;
	}
	.bar {
		height: 6px;
		border-radius: 3px;
		background: var(--bg-sunken);
		overflow: hidden;
	}
	.fill {
		height: 100%;
		background: var(--fg-muted);
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem;
		margin: 1.25rem 0 1rem;
	}
	.tools select {
		width: auto;
	}
	.note {
		margin: 0 0 1rem;
	}
	.items {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
	.item {
		display: flex;
		align-items: center;
		gap: 1rem;
		padding: 0.6rem 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
		background: var(--bg-elev);
	}
	.item:hover {
		border-color: var(--fg-faint);
	}
	.item:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.pic {
		width: 52px;
		flex-shrink: 0;
	}
	.txt {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.t {
		font-weight: 650;
	}
	.folder {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.score {
		display: grid;
		justify-items: end;
		gap: 0.2rem;
		flex-shrink: 0;
	}
	.empty {
		padding: 1rem 0;
	}
</style>
