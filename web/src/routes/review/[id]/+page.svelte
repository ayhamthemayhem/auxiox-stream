<script lang="ts">
	// One album in the review queue (REV-002 … REV-006): local files on the left, candidate
	// releases on the right with the score explained, the track alignment of the selected
	// candidate (drag a track onto a file, or pick it from the list), manual search and
	// the other decisions.
	import BackLink from '#lib/components/BackLink.svelte';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import type { Action } from 'svelte/action';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, api, call, reviewDetail, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Missing from '#lib/components/Missing.svelte';
	import PageLoading from '#lib/components/PageLoading.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import { duration, percent, sourceName } from '#lib/format.js';
	import {
		assignTrack,
		diffLevel,
		diffSeconds,
		initialAssignments,
		sameAssignments,
		titleDiff,
		toFileAssignments,
		unassignedTracks,
		candidateFacts,
		differs
	} from '#lib/review.js';
	import { session } from '#lib/stores/session.svelte.js';

	let detail = $state<Schemas['ReviewDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
	let forbidden = $state(false);
	let message = $state<string | null>(null);
	let busy = $state<string | null>(null);
	let selectedId = $state<string | null>(null);
	let assign = $state<(number | null)[]>([]);
	let manual = $state({ title: '', artist: '', barcode: '' });
	let url = $state('');
	/** What went wrong with a manual search or lookup, shown under that form. */
	let searchError = $state<{ form: 'search' | 'url'; text: string } | null>(null);
	/** Offline mode: the sources can't be searched, so the forms say so and stay off. */
	let offline = $state(false);
	let showNotOnMb = $state(false);
	let discogsId = $state('');

	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void load(id);
	});
	$effect(() => {
		void call(api.GET('/api/v1/admin/metadata')).then(
			(m) => (offline = m.offline),
			() => {}
		);
	});

	async function load(itemId: string) {
		error = null;
		try {
			detail = await reviewDetail(itemId);
			forbidden = false;
			const keep = detail.candidates.find((c) => c.id === selectedId);
			select(keep ?? detail.candidates[0] ?? null);
		} catch (e) {
			detail = null;
			forbidden = e instanceof ApiError && e.status === 403;
			error = forbidden ? null : loadError(e);
		}
	}

	const candidate = $derived(detail?.candidates.find((c) => c.id === selectedId) ?? null);
	const original = $derived(
		candidate && detail ? initialAssignments(detail.files.length, candidate.alignment) : []
	);
	const changed = $derived(!sameAssignments(assign, original));
	const missing = $derived(candidate ? unassignedTracks(assign, candidate.tracks.length) : []);

	function select(c: Schemas['Candidate'] | null) {
		selectedId = c?.id ?? null;
		assign = c && detail ? initialAssignments(detail.files.length, c.alignment) : [];
	}

	function setTrack(file: number, track: number | null) {
		assign = assignTrack(assign, file, track);
	}

	async function act(label: string, f: () => Promise<void>) {
		busy = label;
		message = null;
		try {
			await f();
		} catch (e) {
			message = String((e as Error).message ?? e);
		} finally {
			busy = null;
		}
	}

	const title = $derived(detail?.item.title ?? folderName(detail?.item.folder ?? ''));

	const accept = () =>
		act('accept', async () => {
			if (!detail || !candidate) return;
			const r = await call(
				api.POST('/api/v1/review/{id}/accept', {
					params: { path: { id } },
					body: {
						candidate_id: candidate.id,
						assignments: changed ? toFileAssignments(detail.files, assign) : null
					}
				})
			);
			await goto('/review', {
				state: {
					flash:
						r.status === 'matched'
							? `“${title}” is now matched to ${candidate.title}.`
							: `“${title}”: ${r.status.replace(/_/g, ' ')}.`
				}
			});
		});

	const notOnMusicBrainz = (e: SubmitEvent) => {
		e.preventDefault();
		return act('notmb', async () => {
			const n = discogsId.trim() ? Number(discogsId.trim()) : null;
			if (n !== null && !Number.isInteger(n)) throw new Error('A Discogs release ID is a number.');
			await call(
				api.POST('/api/v1/review/{id}/not-on-musicbrainz', {
					params: { path: { id } },
					body: { discogs_id: n }
				})
			);
			await goto('/review', {
				state: { flash: `“${title}” keeps its tag data${n ? ' with Discogs credits' : ''}.` }
			});
		});
	};

	const rematch = () =>
		act('rematch', async () => {
			await call(api.POST('/api/v1/review/{id}/rematch', { params: { path: { id } } }));
			await goto('/review', { state: { flash: `“${title}” went back to automatic matching.` } });
		});

	async function search(body: Schemas['ReviewSearch']) {
		if (!detail) return;
		const before = new Set(detail.candidates.map((c) => c.id));
		detail = await call(api.POST('/api/v1/review/{id}/search', { params: { path: { id } }, body }));
		const added = detail.candidates.filter((c) => !before.has(c.id));
		message = added.length
			? `Found ${added.length} new ${added.length === 1 ? 'candidate' : 'candidates'}.`
			: 'No new candidates found.';
		select(added[0] ?? candidate ?? detail.candidates[0] ?? null);
	}

	/** The search's failure in words a person can act on, not the server's. */
	function searchFailure(e: unknown) {
		const raw = String((e as Error).message ?? e);
		if (/offline/i.test(raw))
			return 'The server is in offline mode, so the sources can’t be searched.';
		if (/rate|limit|timed? ?out|network|connect|unreachable/i.test(raw))
			return 'Couldn’t reach MusicBrainz or Discogs. Try again in a minute.';
		return `The search didn’t work: ${raw}`;
	}

	async function runSearch(form: 'search' | 'url', body: Schemas['ReviewSearch']) {
		busy = form;
		message = null;
		searchError = null;
		try {
			await search(body);
		} catch (e) {
			searchError = { form, text: searchFailure(e) };
		} finally {
			busy = null;
		}
	}

	const searchText = (e: SubmitEvent) => {
		e.preventDefault();
		return runSearch('search', {
			title: manual.title.trim() || null,
			artist: manual.artist.trim() || null,
			barcode: manual.barcode.trim() || null
		});
	};

	/** A release page on MusicBrainz or Discogs; anything else is caught here, in words. */
	const LOOKUP = /^https?:\/\/(www\.)?(musicbrainz\.org|discogs\.com)\/.+/i;

	const searchUrl = (e: SubmitEvent) => {
		e.preventDefault();
		const link = url.trim();
		if (!LOOKUP.test(link)) {
			searchError = {
				form: 'url',
				text: 'Paste the address of a release page on musicbrainz.org or discogs.com.'
			};
			return;
		}
		return runSearch('url', { url: link });
	};

	function folderName(p: string) {
		return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
	}

	function trackLabel(t: Schemas['CandidateTrack'], multiDisc: boolean) {
		return `${multiDisc ? `${t.disc}-` : ''}${t.number}. ${t.title}`;
	}
	const multiDisc = $derived(new Set(candidate?.tracks.map((t) => t.disc)).size > 1);
	const totalWeight = $derived(candidate?.parts.reduce((n, p) => n + p.weight, 0) || 1);

	// Drag a candidate track onto a file row (pointer users; the selects do the same).
	const dragTrack: Action<HTMLElement, number> = (node, track) => {
		let current = track;
		node.draggable = true;
		const start = (e: DragEvent) => {
			e.dataTransfer?.setData('application/x-auxiox-track', String(current));
			e.dataTransfer?.setData('text/plain', String(current));
			if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
		};
		node.addEventListener('dragstart', start);
		return {
			update(t: number) {
				current = t;
			},
			destroy() {
				node.removeEventListener('dragstart', start);
			}
		};
	};
	let dropOn = $state<number | null>(null);
	const dropFile: Action<HTMLElement, number> = (node, file) => {
		let current = file;
		const over = (e: DragEvent) => {
			e.preventDefault();
			dropOn = current;
		};
		const leave = () => {
			if (dropOn === current) dropOn = null;
		};
		const drop = (e: DragEvent) => {
			e.preventDefault();
			dropOn = null;
			// Only drops of a track chip count (not text dragged in from elsewhere).
			const data = e.dataTransfer?.getData('application/x-auxiox-track');
			if (data) setTrack(current, Number(data));
		};
		node.addEventListener('dragover', over);
		node.addEventListener('dragleave', leave);
		node.addEventListener('drop', drop);
		return {
			update(f: number) {
				current = f;
			},
			destroy() {
				node.removeEventListener('dragover', over);
				node.removeEventListener('dragleave', leave);
				node.removeEventListener('drop', drop);
			}
		};
	};
</script>

<PageTitle value={title ? `Review: ${title}` : 'Review matches'} />

<div class="page">
	<BackLink href="/review" label="Review" />

	{#if forbidden || (session.loaded && !session.isAdmin)}
		<div class="card">
			<h2>Only admins can review matches</h2>
			<p class="muted">Ask an admin of this server to fix the match of this album.</p>
			<a class="btn" href="/">Go to Home</a>
		</div>
	{:else if error}
		<Missing
			{error}
			what="album to review"
			list={{ href: '/review', label: 'Review matches' }}
			gone="It may have been matched since, or its folder may have left the library."
			onretry={() => load(id)}
		/>
	{:else if detail}
		{@const it = detail.item}
		<header class="head">
			<div class="pic"><Cover id={it.cover_image_id} {title} size={128} /></div>
			<div class="info">
				<h1>{title}</h1>
				<p class="muted">
					{it.artist ?? 'Unknown artist'}{it.year ? ` · ${it.year}` : ''} · {it.file_count} files
					{#if it.score != null}· best score {percent(it.score)}{/if}
				</p>
				<p class="small faint folder">{it.folder}</p>
				<div class="badges">
					<span class="badge status">{it.status.replace(/_/g, ' ')}</span>
					{#if detail.by_user}<span class="badge accent">Decided by a user</span>{/if}
					{#if detail.source}<span class="badge">
							matched by {detail.source.replace(/_/g, ' ')}
						</span>{/if}
					{#if it.release_id && it.status === 'matched'}
						<a class="link small" href="/releases/{it.release_id}">Open the matched album</a>
					{/if}
				</div>
			</div>
			<div class="decisions">
				<button
					class="btn"
					onclick={rematch}
					disabled={!!busy || offline}
					aria-describedby={offline ? 'rematch-why' : undefined}
				>
					<Icon name="refresh" size={16} /> Match again automatically
				</button>
				{#if offline}
					<span id="rematch-why" class="small muted">Off in offline mode</span>
				{/if}
				<button
					class="btn"
					aria-expanded={showNotOnMb}
					aria-controls="not-on-mb"
					onclick={() => (showNotOnMb = !showNotOnMb)}
				>
					Not on MusicBrainz…
				</button>
			</div>
		</header>

		{#if showNotOnMb}
			<form class="card notmb" id="not-on-mb" onsubmit={notOnMusicBrainz}>
				<p class="small">
					Keep the data from the file tags. Optionally link a Discogs release for its credits and
					release facts.
				</p>
				<label class="field">
					Discogs release ID (optional)
					<input
						class="input"
						inputmode="numeric"
						bind:value={discogsId}
						placeholder="e.g. 990101"
					/>
				</label>
				<button class="btn primary" type="submit" disabled={!!busy}>Keep tag data</button>
			</form>
		{/if}

		{#if message}<p class="note" role="status">{message}</p>{/if}

		<div class="cols">
			<section class="files" aria-labelledby="h-files">
				<h2 id="h-files">Local files</h2>
				<ol class="flist">
					{#each detail.files as f (f.id)}
						<li>
							<span class="no tabular muted">
								{f.disc && f.disc > 1 ? `${f.disc}-` : ''}{f.track_number ?? ''}
							</span>
							<span class="ft">
								<span class="name">{f.title ?? f.file_name}</span>
								<span class="small faint">{f.file_name} · {f.quality}</span>
							</span>
							<span class="small muted tabular">{duration(f.duration_ms)}</span>
						</li>
					{/each}
				</ol>
			</section>

			<section class="cands" aria-labelledby="h-cands">
				<h2 id="h-cands">Candidates</h2>
				<ul class="clist">
					{#each detail.candidates as c (c.id)}
						{@const sel = c.id === selectedId}
						<li class="cand card" class:sel>
							<div class="ctop">
								<span class="cpic"><Cover url={c.cover_url} title={c.title} size={64} /></span>
								<div class="cinfo">
									<div class="ct" class:differs={differs(detail.candidates, (x) => x.title)}>
										{c.title}{#if c.disambiguation}<span class="muted">
												({c.disambiguation})
											</span>{/if}
									</div>
									<div class="small" class:differs={differs(detail.candidates, (x) => x.artist)}>
										{c.artist ?? ''}
									</div>
									<div class="small muted facts">
										{#each candidateFacts(c, detail.candidates) as fact, fi (fi)}{fi > 0
												? ' · '
												: ''}<span class:differs={fact.differs}>{fact.text}</span>{/each}
									</div>
									<div class="small faint">
										{sourceName(c.source)} · found by {c.found_by.replace(/_/g, ' ')}
										{#if c.url}
											· <a class="link" href={c.url} target="_blank" rel="noopener noreferrer">
												open <Icon name="external" size={12} />
											</a>
										{/if}
									</div>
								</div>
								<div class="cscore">
									<span class="score" class:low={c.score < 0.6}>{percent(c.score)}</span>
								</div>
							</div>
							{#if c.summary}<p class="small summary">{c.summary}</p>{/if}
							{#if c.parts.length}
								<details>
									<summary class="small">Why this score</summary>
									<table class="parts">
										<thead>
											<tr><th>Signal</th><th>Match</th><th>Weight</th><th>Detail</th></tr>
										</thead>
										<tbody>
											{#each c.parts as p (p.key)}
												<tr class:nodata={p.weight === 0}>
													<td>{p.label}</td>
													<td>
														<span class="pbar" aria-hidden="true">
															<span style:width="{Math.round(p.value * 100)}%"></span>
														</span>
														<span class="small tabular">{p.weight ? percent(p.value) : '—'}</span>
													</td>
													<td class="small tabular">
														{percent(p.weight ? p.weight / totalWeight : 0)}
													</td>
													<td class="small muted">{p.detail}</td>
												</tr>
											{/each}
										</tbody>
									</table>
								</details>
							{/if}
							<button class="btn" class:primary={!sel} aria-pressed={sel} onclick={() => select(c)}>
								{sel ? 'Selected' : 'Select'}
							</button>
						</li>
					{:else}
						<li class="muted">No candidates. Search below or paste a link.</li>
					{/each}
				</ul>

				<div class="card search">
					<h3>Find another release</h3>
					{#if offline}
						<p class="small muted off">
							The server is in offline mode, so it can’t search the sources. Candidates already
							found are above.
						</p>
					{/if}
					<form class="sform" onsubmit={searchText}>
						<label class="field">Title <input class="input" bind:value={manual.title} /></label>
						<label class="field">Artist <input class="input" bind:value={manual.artist} /></label>
						<label class="field">
							Barcode <input class="input" inputmode="numeric" bind:value={manual.barcode} />
						</label>
						<button
							class="btn"
							type="submit"
							disabled={offline ||
								!!busy ||
								!(manual.title.trim() || manual.artist.trim() || manual.barcode.trim())}
						>
							<Icon name="search" size={16} />
							{busy === 'search' ? 'Searching…' : 'Search'}
						</button>
					</form>
					{#if searchError?.form === 'search'}
						<p class="error small" role="alert">{searchError.text}</p>
					{/if}
					<form class="uform" novalidate onsubmit={searchUrl}>
						<label class="field">
							Paste a MusicBrainz or Discogs URL
							<input
								class="input"
								type="url"
								bind:value={url}
								placeholder="https://musicbrainz.org/release/…"
								aria-invalid={searchError?.form === 'url'}
								aria-describedby={searchError?.form === 'url' ? 'url-error' : undefined}
								oninput={() => searchError?.form === 'url' && (searchError = null)}
							/>
						</label>
						<button class="btn" type="submit" disabled={offline || !!busy || !url.trim()}>
							{busy === 'url' ? 'Looking up…' : 'Look up'}
						</button>
					</form>
					{#if searchError?.form === 'url'}
						<p class="error small" id="url-error" role="alert">{searchError.text}</p>
					{/if}
				</div>
			</section>
		</div>

		{#if candidate}
			<section class="section align" aria-labelledby="h-align">
				<h2 id="h-align">Track alignment · {candidate.title}</h2>
				<p class="small muted">
					Drag a track onto a file, or choose it from the list. A track given to another file swaps
					places with it.
				</p>
				<ol class="alist">
					{#each detail.files as f, fi (f.id)}
						{@const ti = assign[fi]}
						{@const t = ti != null ? candidate.tracks[ti] : null}
						{@const diff = t?.length_ms != null ? f.duration_ms - t.length_ms : null}
						<li class="arow" class:drop={dropOn === fi} use:dropFile={fi}>
							<div class="local">
								<span class="name">{f.title ?? f.file_name}</span>
								<span class="small faint">{f.file_name} · {duration(f.duration_ms)}</span>
							</div>
							<span class="arrow faint" aria-hidden="true">↔</span>
							<div class="remote">
								{#if t}
									<span class="chip" use:dragTrack={ti!} title="Drag onto another file">
										<Icon name="grip" size={14} stroke={3} />
										<span>
											{multiDisc ? `${t.disc}-` : ''}{t.number}.
											{#each titleDiff(f.title ?? f.file_name, t.title) as seg, si (si)}{#if seg.same}{seg.text}{:else}<mark
														title="Differs from the file's title"
													>
														{seg.text}
													</mark>{/if}{/each}
										</span>
										<span class="small muted tabular">{duration(t.length_ms)}</span>
									</span>
								{:else}
									<span class="chip extra small">Extra file, not on this release</span>
								{/if}
								<label class="sr-only" for="assign-{fi}">Track for {f.file_name}</label>
								<select
									id="assign-{fi}"
									class="input pick"
									value={ti == null ? '' : String(ti)}
									onchange={(e) =>
										setTrack(
											fi,
											e.currentTarget.value === '' ? null : Number(e.currentTarget.value)
										)}
								>
									<option value="">Extra file (no track)</option>
									{#each candidate.tracks as ct, i (i)}
										<option value={String(i)}>{trackLabel(ct, multiDisc)}</option>
									{/each}
								</select>
							</div>
							<span class="diff small tabular {diffLevel(diff)}" title="Length difference">
								{diff == null ? '' : diffSeconds(diff)}
							</span>
						</li>
					{/each}
				</ol>
				{#if missing.length}
					<div class="missing">
						<h3 class="small muted">Tracks without a file</h3>
						<ul>
							{#each missing as ti (ti)}
								<li>
									<span class="chip" use:dragTrack={ti} title="Drag onto a file">
										<Icon name="grip" size={14} stroke={3} />
										{trackLabel(candidate.tracks[ti], multiDisc)}
										<span class="small muted tabular">
											{duration(candidate.tracks[ti].length_ms)}
										</span>
									</span>
								</li>
							{/each}
						</ul>
					</div>
				{/if}
			</section>
			<!-- Accept stays in reach from the moment a candidate is selected: pinned above the
			     bottom edge until the page is scrolled to its place under the alignment. -->
			<div class="acceptbar" role="region" aria-label="Selected release">
				<span class="what">
					<span class="strong">{candidate.title}</span>
					<span class="small muted">
						{[candidate.country, candidate.formats.join(' + '), `${candidate.track_count} tracks`]
							.filter(Boolean)
							.join(' · ')}
					</span>
				</span>
				{#if changed}
					<button class="btn ghost" onclick={() => (assign = [...original])} disabled={!!busy}>
						Undo changes
					</button>
				{/if}
				<button class="btn primary" onclick={accept} disabled={!!busy}>
					<Icon name="check" size={16} />
					{busy === 'accept' ? 'Accepting…' : 'Accept this release'}
				</button>
			</div>
		{/if}
	{:else}
		<PageLoading label="Loading the album to review" />
	{/if}
</div>

<style>
	.head {
		display: flex;
		gap: 1.25rem;
		align-items: start;
		flex-wrap: wrap;
	}
	.pic {
		width: 96px;
		flex-shrink: 0;
	}
	.info {
		flex: 1;
		min-width: 240px;
	}
	.info p {
		margin: 0.3rem 0 0;
	}
	h1 {
		font-size: clamp(1.4rem, 3vw, 2rem);
	}
	.folder {
		overflow-wrap: anywhere;
	}
	.badges {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		align-items: center;
		margin-top: 0.5rem;
	}
	.decisions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		align-items: center;
	}
	.notmb {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem;
		margin-top: 1rem;
	}
	.notmb p {
		flex-basis: 100%;
		margin: 0;
	}
	.note {
		margin: 1rem 0 0;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
		gap: 2rem;
		margin-top: 1.75rem;
		align-items: start;
	}
	h2 {
		margin-bottom: 0.75rem;
	}
	.flist {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.flist li {
		display: grid;
		grid-template-columns: 2rem 1fr auto;
		gap: 0.6rem;
		align-items: center;
		padding: 0.4rem 0.25rem;
		border-bottom: 1px solid var(--border);
	}
	.no {
		text-align: right;
	}
	.ft,
	.local {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.clist {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.75rem;
	}
	.cand {
		display: grid;
		gap: 0.5rem;
		justify-items: start;
	}
	.cand.sel {
		border-color: var(--fg);
	}
	.ctop {
		display: flex;
		gap: 0.9rem;
		width: 100%;
	}
	.cpic {
		width: 64px;
		flex-shrink: 0;
	}
	.cinfo {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 0.1rem;
	}
	.ct {
		font-weight: 650;
	}
	.score {
		font-size: 1.25rem;
		font-weight: 800;
		color: var(--ok);
	}
	.score.low {
		color: var(--danger);
	}
	.summary {
		margin: 0;
	}
	details {
		width: 100%;
	}
	summary {
		cursor: pointer;
		font-weight: 600;
	}
	.parts {
		width: 100%;
		border-collapse: collapse;
		margin-top: 0.5rem;
		font-size: 0.85rem;
	}
	.parts th,
	.parts td {
		text-align: left;
		padding: 0.3rem 0.4rem;
		border-bottom: 1px solid var(--border);
		vertical-align: middle;
	}
	.parts th {
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--fg-muted);
	}
	.parts tr.nodata {
		color: var(--fg-faint);
	}
	.pbar {
		display: inline-block;
		width: 48px;
		height: 6px;
		border-radius: 3px;
		background: var(--bg-sunken);
		overflow: hidden;
		vertical-align: middle;
		margin-right: 0.3rem;
	}
	.pbar span {
		display: block;
		height: 100%;
		background: var(--fg-muted);
	}
	.search {
		margin-top: 1rem;
		display: grid;
		gap: 0.9rem;
	}
	.search h3 {
		font-size: 1rem;
	}
	.search .error,
	.search .off {
		margin: -0.4rem 0 0;
	}
	.sform {
		display: grid;
		grid-template-columns: 1fr 1fr 0.8fr auto;
		gap: 0.5rem;
		align-items: end;
	}
	.uform {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 0.5rem;
		align-items: end;
	}
	.align {
		border-top: 1px solid var(--border);
		padding-top: 1.5rem;
	}
	.acceptbar {
		position: sticky;
		bottom: calc(var(--chrome-bottom, 0px) + 0.75rem);
		z-index: 5;
		display: flex;
		align-items: center;
		gap: 0.5rem 0.75rem;
		flex-wrap: wrap;
		margin-top: 1.5rem;
		padding: 0.6rem 0.75rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-lg);
		background: var(--glass);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		box-shadow: var(--sheen), var(--shadow);
	}
	.acceptbar .what {
		display: grid;
		margin-right: auto;
		min-width: 0;
	}
	.acceptbar .strong {
		font-weight: 650;
	}
	/* What tells candidates apart: the fields they disagree on. */
	.differs {
		color: var(--fg);
		font-weight: 650;
	}
	.alist {
		list-style: none;
		margin: 0.75rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.arow {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto minmax(0, 1.4fr) 4.5rem;
		gap: 0.75rem;
		align-items: center;
		padding: 0.45rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg-elev);
	}
	.arow.drop {
		border-color: var(--fg);
	}
	.remote {
		display: grid;
		gap: 0.35rem;
		min-width: 0;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.3rem 0.6rem 0.3rem 0.35rem;
		border-radius: var(--radius-sm);
		background: var(--bg-sunken);
		cursor: grab;
		min-width: 0;
		justify-self: start;
	}
	.chip.extra {
		cursor: default;
		color: var(--fg-muted);
		padding-left: 0.6rem;
	}
	mark {
		background: color-mix(in srgb, var(--fg) 18%, transparent);
		color: inherit;
		border-radius: var(--r-xs);
		padding: 0 0.1rem;
	}
	.pick {
		padding: 0.3rem 0.5rem;
		font-size: 0.85rem;
	}
	.diff {
		text-align: right;
		font-weight: 650;
	}
	.diff.good {
		color: var(--ok);
	}
	.diff.weak {
		color: var(--warn);
	}
	.diff.bad {
		color: var(--danger);
	}
	.missing {
		margin-top: 1rem;
	}
	.missing h3 {
		font-size: 0.85rem;
		margin-bottom: 0.4rem;
	}
	.missing ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	@media (max-width: 1000px) {
		.cols {
			grid-template-columns: 1fr;
		}
	}
	@media (max-width: 760px) {
		.sform {
			grid-template-columns: 1fr;
		}
		.arow {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.arrow {
			display: none;
		}
		.local {
			grid-column: 1 / -1;
		}
		.parts th:nth-child(3),
		.parts td:nth-child(3) {
			display: none;
		}
	}
</style>
