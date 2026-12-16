<script lang="ts">
	// Album page (§6.7): header, then tracklist, about, release facts, credits, genres and
	// tags, listener data, other editions, links and the admin actions.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import About from '#lib/components/About.svelte';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import AlbumCredits from '#lib/components/AlbumCredits.svelte';
	import Credits from '#lib/components/Credits.svelte';
	import EditFields from '#lib/components/EditFields.svelte';
	import ExternalLinks from '#lib/components/ExternalLinks.svelte';
	import Gallery from '#lib/components/Gallery.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import ListenerStats from '#lib/components/ListenerStats.svelte';
	import Tracklist from '#lib/components/Tracklist.svelte';
	import WeightedTags from '#lib/components/WeightedTags.svelte';
	import {
		capitalize,
		count,
		creditText,
		longDuration,
		partialDate,
		percent,
		relativeTime,
		sourceName,
		typeLabel,
		yearLine
	} from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';

	let album = $state<Schemas['AlbumDetail'] | null>(null);
	let release = $state<Schemas['ReleaseDetail'] | null>(null);
	let error = $state<string | null>(null);
	let message = $state<string | null>(null);
	let busy = $state<string | null>(null);
	let allEditions = $state(false);

	const id = $derived(page.params.id ?? '');
	const editionParam = $derived(page.url.searchParams.get('edition'));
	const editionId = $derived(
		editionParam ?? album?.preferred_edition_id ?? album?.editions[0]?.id ?? null
	);
	const admin = $derived(session.isAdmin);

	$effect(() => {
		void live.libraryVersion;
		void loadAlbum(id);
	});

	$effect(() => {
		void live.libraryVersion;
		if (editionId) void loadRelease(editionId);
	});

	async function loadAlbum(albumId: string) {
		error = null;
		try {
			album = await call(
				api.GET('/api/v1/library/release-groups/{id}', { params: { path: { id: albumId } } })
			);
		} catch (e) {
			album = null;
			error =
				e instanceof ApiError && e.status === 404
					? 'This album is no longer in the library.'
					: String(e);
		}
	}

	async function loadRelease(releaseId: string) {
		try {
			release = await call(
				api.GET('/api/v1/library/releases/{id}', { params: { path: { id: releaseId } } })
			);
		} catch {
			release = null;
		}
	}

	function reload() {
		void loadAlbum(id);
		if (editionId) void loadRelease(editionId);
	}

	async function run(label: string, f: () => Promise<string | void>) {
		busy = label;
		message = null;
		try {
			message = (await f()) || null;
		} catch (e) {
			message = String((e as Error).message ?? e);
		} finally {
			busy = null;
		}
	}

	// Editions (ED-002): the ones in the library are tabs; the others are listed below.
	const inLibrary = $derived(album?.editions.filter((e) => e.in_library) ?? []);
	const elsewhere = $derived(album?.editions.filter((e) => !e.in_library) ?? []);

	function pick(edition: string) {
		void goto(`?edition=${edition}`, { replace: true, reset: false });
	}

	function onTabKey(e: KeyboardEvent, i: number) {
		const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
		if (!d) return;
		e.preventDefault();
		const next = inLibrary[(i + d + inLibrary.length) % inLibrary.length];
		pick(next.id);
		document.getElementById(`tab-${next.id}`)?.focus();
	}

	function editionName(e: Schemas['Edition']) {
		return e.disambiguation || (e.title !== album?.title ? e.title : null) || 'Standard edition';
	}

	function editionFacts(e: Schemas['Edition']) {
		const labels = e.labels
			.map((l) => [l.name, l.catalog_number].filter(Boolean).join(' '))
			.filter(Boolean)
			.join(', ');
		return [partialDate(e.date), e.country, labels, e.format].filter(Boolean).join(' · ');
	}

	// ED-003: "play the album" plays the preferred edition.
	const preferredHow = $derived(
		!album
			? ''
			: album.preferred_edition_choice === album.preferred_edition_id
				? 'your choice'
				: album.preferred_edition_global === album.preferred_edition_id
					? 'chosen for everyone'
					: 'best quality in the library'
	);

	const setPreferred = (global: boolean, releaseId: string | null) =>
		run('preferred', async () => {
			if (!album) return;
			await call(
				api.PUT('/api/v1/library/release-groups/{id}/preferred-edition', {
					params: { path: { id: album.id } },
					body: { global, release_id: releaseId }
				})
			);
			await loadAlbum(album.id);
		});

	// Header
	const albumCredit = $derived(creditText(album?.artist_credit));
	const types = $derived(
		[album?.primary_type, ...(album?.secondary_types ?? [])]
			.filter((t): t is string => !!t)
			.map(typeLabel)
	);
	const years = $derived(yearLine(album?.year, release?.date));
	const disambiguation = $derived(release?.disambiguation || album?.disambiguation);

	const queue = $derived<Schemas['PlayableTrack'][]>(
		release
			? release.media.flatMap((m) =>
					m.tracks.map((t) => ({
						track_id: t.id,
						release_id: release!.id,
						album_id: release!.album.id,
						release_title: release!.title,
						cover_image_id: release!.cover_image_id ?? album?.cover_image_id,
						title: t.title,
						artist_credit: creditText(t.artist_credit) || albumCredit,
						disc: m.position,
						position: t.position,
						length_ms: t.length_ms,
						file_id: t.files[0]?.id ?? null
					}))
				)
			: []
	);
	const canPlay = $derived(queue.some((t) => t.file_id));

	function playFrom(trackId: string) {
		player.play(
			queue,
			queue.findIndex((t) => t.track_id === trackId)
		);
	}

	// Release facts (§6.7 section 3)
	function displayName(code: string | null | undefined, type: 'language' | 'script') {
		if (!code) return null;
		try {
			const name = new Intl.DisplayNames(['en'], { type }).of(code);
			return name && name !== code ? name : code;
		} catch {
			return code;
		}
	}
	const copyrights = $derived(
		(release?.credits ?? [])
			.filter((c) => !c.hidden && (c.role === 'copyright' || c.role === 'phonographic_copyright'))
			.map((c) => `${c.role === 'copyright' ? '©' : '℗'} ${c.name}`)
	);
	const facts = $derived.by(() => {
		if (!release) return [] as [string, string][];
		const released = [partialDate(release.date), release.country].filter(Boolean).join(' · ');
		const format = [release.format, release.packaging].filter(Boolean).join(' · ');
		const lang = [displayName(release.language, 'language'), displayName(release.script, 'script')]
			.filter(Boolean)
			.join(' · ');
		return (
			[
				['Released', released],
				['Format', format],
				['Barcode', release.barcode],
				['Status', release.status ? capitalize(release.status) : null],
				['Language', lang],
				['Copyright', [release.copyright, ...copyrights].filter(Boolean).join(' · ')]
			] as [string, string | null | undefined][]
		).filter((f): f is [string, string] => !!f[1]);
	});

	const visibleCredits = $derived(release?.credits ?? []);
	const links = $derived([...(release?.links ?? []), ...(album?.about.links ?? [])]);
	const listeners = $derived(
		(album?.about.listeners ?? []).filter((s) => s.listeners != null || s.plays != null)
	);
	const firstArtist = $derived(album?.artist_credit[0]);

	const refresh = () =>
		run('refresh', async () => {
			if (!release) return;
			const r = await call(
				api.POST('/api/v1/library/releases/{id}/refresh', {
					params: { path: { id: release.id } }
				})
			);
			reload();
			return `Metadata refreshed (${r.status.replace(/_/g, ' ')}).`;
		});

	const folderName = (p: string) => p.split(/[/\\]/).filter(Boolean).pop() ?? p;
</script>

<svelte:head>
	{#if album}<title>{album.title} · Auxiox</title>{/if}
</svelte:head>

<div class="page">
	<a class="back small muted" href="/albums"><Icon name="back" size={16} /> Albums</a>

	{#if error}
		<p class="muted">{error}</p>
	{:else if album}
		<header class="head">
			<div class="art">
				<Gallery
					cover={release?.cover_image_id ?? album.cover_image_id}
					images={release?.images ?? []}
					title={album.title}
				/>
			</div>
			<div class="info">
				{#if types.length}
					<div class="types">
						{#each types as t (t)}<span class="badge accent">{t}</span>{/each}
					</div>
				{/if}
				<h1>{album.title}</h1>
				{#if disambiguation}<p class="dis muted">{disambiguation}</p>{/if}
				<div class="artist"><Credits credit={album.artist_credit} /></div>
				<div class="meta muted small">
					{#if years}<span>{years}</span>{/if}
					{#if release}
						<span>{count(release.local_track_count, 'track')}</span>
						<span>{longDuration(release.duration_ms)}</span>
					{/if}
					{#if release?.quality ?? album.quality}<span class="badge accent">
							{release?.quality ?? album.quality}
						</span>{/if}
				</div>
				<div class="actions">
					<button class="btn primary" onclick={() => player.play(queue)} disabled={!canPlay}>
						<Icon name="play" size={18} /> Play
					</button>
					<button class="btn" onclick={() => player.shuffle(queue)} disabled={!canPlay}>
						<Icon name="shuffle" size={18} /> Shuffle
					</button>
				</div>
			</div>
		</header>

		{#if inLibrary.length > 1}
			<div class="editions" role="tablist" aria-label="Editions">
				{#each inLibrary as e, i (e.id)}
					<button
						id="tab-{e.id}"
						class="edition"
						class:selected={e.id === editionId}
						role="tab"
						aria-selected={e.id === editionId}
						aria-controls="tracks"
						tabindex={e.id === editionId ? 0 : -1}
						onclick={() => pick(e.id)}
						onkeydown={(ev) => onTabKey(ev, i)}
					>
						<span class="t">
							{editionName(e)}
							{#if e.id === album.preferred_edition_id}<span class="badge">Preferred</span>{/if}
						</span>
						<span class="small muted">{editionFacts(e)}</span>
						<span class="small muted">
							{count(e.local_track_count, 'track')}{e.local_track_count < e.track_count
								? ` of ${e.track_count}`
								: ''}{e.quality ? ' · ' + e.quality : ''}
						</span>
					</button>
				{/each}
			</div>
			<div class="pref small muted">
				<span>Plays by default: {preferredHow}.</span>
				{#if editionId && album.preferred_edition_choice !== editionId}
					<button
						class="btn ghost small"
						disabled={!!busy}
						onclick={() => setPreferred(false, editionId)}
					>
						Prefer this edition
					</button>
				{/if}
				{#if album.preferred_edition_choice}
					<button
						class="btn ghost small"
						disabled={!!busy}
						onclick={() => setPreferred(false, null)}
					>
						Clear my choice
					</button>
				{/if}
				{#if admin && editionId && album.preferred_edition_global !== editionId}
					<button
						class="btn ghost small"
						disabled={!!busy}
						onclick={() => setPreferred(true, editionId)}
					>
						Make this the default for everyone
					</button>
				{/if}
				{#if admin && album.preferred_edition_global}
					<button
						class="btn ghost small"
						disabled={!!busy}
						onclick={() => setPreferred(true, null)}
					>
						Clear the default for everyone
					</button>
				{/if}
			</div>
		{/if}

		{#if message}<p class="note small" role="status">{message}</p>{/if}

		{#if release?.source === 'tags'}
			<p class="card small muted notice">
				This album is not matched to MusicBrainz yet, so its details come from the file tags.
				{#if admin && release.matches[0]}
					<a class="link" href="/review/{release.matches[0].local_album_id}">Fix match</a>
				{/if}
			</p>
		{/if}

		{#if release}
			<!-- 1. Tracklist -->
			<section
				class="section"
				id="tracks"
				aria-labelledby="h-tracks"
				role={inLibrary.length > 1 ? 'tabpanel' : undefined}
			>
				<h2 id="h-tracks">Tracks</h2>
				<Tracklist {release} credits={visibleCredits} onplay={playFrom} />
				{#if release.local_track_count < release.track_count}
					<p class="small muted">
						{release.local_track_count} of {release.track_count} tracks are in your library.
					</p>
				{/if}
				{#if release.extra_files.length}
					<div class="extra">
						<h3 class="small muted">Files that fit no track of this edition</h3>
						<ul class="small">
							{#each release.extra_files as f (f.id)}
								<li>{f.title ?? f.file_name} <span class="faint">{f.file_name}</span></li>
							{/each}
						</ul>
					</div>
				{/if}
			</section>
		{/if}

		<!-- 2. About -->
		{#if album.about.descriptions.length}
			<section class="section" aria-labelledby="h-about">
				<h2 id="h-about">About</h2>
				<About descriptions={album.about.descriptions} />
			</section>
		{/if}

		{#if release}
			<!-- 3. Release facts -->
			<section class="section" aria-labelledby="h-release">
				<h2 id="h-release">Release</h2>
				<div class="facts-grid">
					<div class="card facts">
						<dl>
							{#if release.labels.length}
								<dt>Label</dt>
								<dd>
									{#each release.labels as l, i (i)}
										<div>
											{#if l.id}<a class="link" href="/labels/{l.id}">{l.name}</a>{:else}{l.name ??
													''}{/if}
											{#if l.catalog_number}<span class="muted"> · {l.catalog_number}</span>{/if}
										</div>
									{/each}
								</dd>
							{/if}
							{#each facts as [k, v] (k)}
								<dt>{k}</dt>
								<dd>{v}</dd>
							{/each}
							<dt>Data</dt>
							<dd>
								{sourceName(release.source)}{release.fetched_at
									? ` · fetched ${relativeTime(release.fetched_at)}`
									: ''}
							</dd>
						</dl>
					</div>
					{#if release.discogs}
						{@const d = release.discogs}
						<div class="card facts">
							<h3>From Discogs</h3>
							<dl>
								{#if d.formats.length}
									<dt>Format</dt>
									<dd>
										{#each d.formats as f, i (i)}
											<div>
												{f.qty && f.qty !== '1' ? `${f.qty} × ` : ''}{f.name}{f.descriptions.length
													? ` — ${f.descriptions.join(', ')}`
													: ''}{f.text ? ` (${f.text})` : ''}
											</div>
										{/each}
									</dd>
								{/if}
								{#each d.identifiers as x, i (i)}
									<dt>{x.type}</dt>
									<dd>
										<code>{x.value}</code><span class="muted">
											{x.description ? ` · ${x.description}` : ''}
										</span>
									</dd>
								{/each}
								{#if d.styles.length}
									<dt>Styles</dt>
									<dd>{d.styles.join(', ')}</dd>
								{/if}
							</dl>
							{#if d.notes}<p class="notes small">{d.notes}</p>{/if}
							<p class="small muted src">
								Data provided by
								{#if d.url}<a class="link" href={d.url} target="_blank" rel="noopener noreferrer">
										Discogs
									</a>{:else}Discogs{/if}{d.fetched_at
									? ` · fetched ${relativeTime(d.fetched_at)}`
									: ''}
							</p>
						</div>
					{/if}
				</div>
			</section>

			<!-- 4. Credits -->
			{#if visibleCredits.length}
				<section class="section" id="credits" aria-labelledby="h-credits">
					<h2 id="h-credits">Credits</h2>
					<AlbumCredits credits={visibleCredits} {admin} onchange={reload} />
				</section>
			{/if}
		{/if}

		<!-- 5. Genres & tags -->
		{#if album.about.genres.length || album.about.tags.length}
			<section class="section" aria-labelledby="h-genres">
				<h2 id="h-genres">Genres &amp; tags</h2>
				<WeightedTags genres={album.about.genres} tags={album.about.tags} />
			</section>
		{/if}

		<!-- 6. Listener data (global numbers; personal statistics come with playback) -->
		{#if listeners.length}
			<section class="section" aria-labelledby="h-listeners">
				<h2 id="h-listeners">Listener data</h2>
				<ListenerStats stats={listeners} />
			</section>
		{/if}

		<!-- 7. Other editions and more by this artist -->
		{#if elsewhere.length}
			<section class="section" aria-labelledby="h-editions">
				<h2 id="h-editions">Other editions</h2>
				<button
					class="btn"
					aria-expanded={allEditions}
					aria-controls="all-editions"
					onclick={() => (allEditions = !allEditions)}
				>
					{allEditions ? 'Hide editions not in your library' : 'Show all editions'}
					<span class="badge">{elsewhere.length} not in your library</span>
				</button>
				{#if allEditions}
					<ul class="others" id="all-editions">
						{#each elsewhere as e (e.id)}
							<li class="other">
								<div>
									<div class="t">{editionName(e)}</div>
									<div class="small">
										{editionFacts(e)}{e.track_count ? ` · ${count(e.track_count, 'track')}` : ''}
									</div>
								</div>
								{#if e.mbid}
									<a
										class="btn ghost small"
										href="https://musicbrainz.org/release/{e.mbid}"
										target="_blank"
										rel="noopener noreferrer"
									>
										MusicBrainz <Icon name="external" size={14} />
									</a>
								{/if}
							</li>
						{/each}
					</ul>
				{/if}
			</section>
		{/if}
		{#if album.about.more_by_artist.length}
			<section class="section" aria-labelledby="h-more">
				<h2 id="h-more">More by {firstArtist?.name ?? albumCredit}</h2>
				<div class="grid">
					{#each album.about.more_by_artist as a (a.id)}<AlbumCard album={a} />{/each}
				</div>
			</section>
		{/if}

		<!-- 8. Links -->
		{#if links.length}
			<section class="section" aria-labelledby="h-links">
				<h2 id="h-links">Links</h2>
				<ExternalLinks {links} />
			</section>
		{/if}

		<!-- 9. Admin actions -->
		{#if admin && release}
			<section class="section" aria-labelledby="h-admin">
				<h2 id="h-admin">Admin</h2>
				<div class="card admin">
					<div class="row">
						<div>
							<div class="strong">Match</div>
							{#each release.matches as m (m.local_album_id)}
								<div class="small muted">
									<code>{folderName(m.folder)}</code> · {m.status.replace(/_/g, ' ')}
									{#if m.source}· {m.source.replace(/_/g, ' ')}{/if}
									{#if m.score != null}· score {percent(m.score)}{/if}
									{#if m.by_user}· decided by a user{/if}
								</div>
							{:else}
								<div class="small muted">No local folder is linked to this edition.</div>
							{/each}
						</div>
						<div class="buttons">
							{#each release.matches as m, i (m.local_album_id)}
								<a class="btn" href="/review/{m.local_album_id}">
									<Icon name="review" size={16} /> Fix match{release.matches.length > 1
										? ` (${i + 1})`
										: ''}
								</a>
							{/each}
							<button class="btn" onclick={refresh} disabled={!!busy || !release.matches.length}>
								<Icon name="refresh" size={16} />
								{busy === 'refresh' ? 'Refreshing…' : 'Refresh metadata'}
							</button>
						</div>
					</div>
					<div class="sub">
						<div class="strong">Edit fields</div>
						<p class="small muted">
							Edited fields are kept when the metadata is refreshed. To hide a credit, use the eye
							button next to it in Credits.
						</p>
						<EditFields {album} {release} onchange={reload} />
					</div>
				</div>
			</section>
		{/if}
	{:else}
		<p class="muted">Loading…</p>
	{/if}
</div>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		margin-bottom: 1.25rem;
		font-weight: 600;
	}
	.head {
		display: grid;
		grid-template-columns: minmax(180px, 260px) 1fr;
		gap: 2rem;
		align-items: end;
	}
	.types {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin-bottom: 0.5rem;
	}
	h1 {
		font-size: clamp(1.6rem, 3.2vw, 2.6rem);
	}
	.dis {
		margin: 0.2rem 0 0;
	}
	.artist {
		font-size: 1.1rem;
		font-weight: 600;
		margin-top: 0.4rem;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.9rem;
		align-items: center;
		margin-top: 0.8rem;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		margin-top: 1rem;
	}
	.editions {
		display: flex;
		gap: 0.6rem;
		overflow-x: auto;
		margin: 1.75rem 0 0.25rem;
		padding: 3px 3px 0.25rem;
	}
	.edition {
		display: grid;
		gap: 0.1rem;
		text-align: left;
		padding: 0.55rem 0.9rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		background: var(--bg-elev);
		cursor: pointer;
		flex-shrink: 0;
	}
	.edition .t {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		font-weight: 650;
		font-size: 0.9rem;
	}
	.edition.selected {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.edition:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.pref {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.25rem 0.5rem;
		margin-top: 0.4rem;
	}
	.note {
		margin: 1rem 0 0;
	}
	.notice {
		margin: 1.5rem 0 0;
	}
	.extra {
		margin-top: 1rem;
	}
	.extra h3 {
		font-size: 0.85rem;
	}
	.facts-grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
		gap: 1rem;
		align-items: start;
	}
	.facts h3 {
		font-size: 0.95rem;
		margin-bottom: 0.6rem;
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.45rem 1rem;
		margin: 0;
		font-size: 0.9rem;
	}
	dt {
		color: var(--fg-muted);
	}
	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	code {
		font-family: var(--mono);
		font-size: 0.85em;
	}
	.notes {
		white-space: pre-line;
		margin: 0.75rem 0 0;
	}
	.src {
		margin: 0.6rem 0 0;
	}
	.others {
		list-style: none;
		margin: 0.75rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}
	.other {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		padding: 0.55rem 0.8rem;
		border: 1px dashed var(--border);
		border-radius: var(--radius-sm);
		color: var(--fg-faint);
	}
	.other .t {
		font-weight: 650;
	}
	.admin {
		display: grid;
		gap: 1.25rem;
	}
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.buttons {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.strong {
		font-weight: 650;
	}
	.sub p {
		margin: 0.2rem 0 0.75rem;
	}

	@media (max-width: 760px) {
		.head {
			grid-template-columns: 1fr;
			gap: 1.25rem;
		}
		.art {
			max-width: 280px;
		}
	}
</style>
