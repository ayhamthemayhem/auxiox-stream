<script lang="ts">
	// Album page (§6.7): header, then tracklist, about, release facts, credits, genres and
	// tags, listener data, other editions, links and the admin actions.
	import Missing from '#lib/components/Missing.svelte';
	import PageLoading from '#lib/components/PageLoading.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import PlayButton from '#lib/components/PlayButton.svelte';
	import BackLink from '#lib/components/BackLink.svelte';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { tick, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import About from '#lib/components/About.svelte';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import AlbumCredits from '#lib/components/AlbumCredits.svelte';
	import Credits from '#lib/components/Credits.svelte';
	import EditFields from '#lib/components/EditFields.svelte';
	import ExternalLinks from '#lib/components/ExternalLinks.svelte';
	import Gallery from '#lib/components/Gallery.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import ListenerStats from '#lib/components/ListenerStats.svelte';
	import TrackMenu from '#lib/components/TrackMenu.svelte';
	import Sheet from '#lib/components/Sheet.svelte';
	import Tracklist from '#lib/components/Tracklist.svelte';
	import SelectionBar from '#lib/components/SelectionBar.svelte';
	import { Selection } from '#lib/selection.svelte.js';
	import WeightedTags from '#lib/components/WeightedTags.svelte';
	import {
		capitalize,
		count,
		creditText,
		formatLine,
		longDuration,
		partialDate,
		percent,
		qualityWords,
		relativeTime,
		sourceName,
		typeLabel,
		yearLine
	} from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { releaseQueue } from '#lib/albums.js';
	import { canPlayTrack, notPlayableReason } from '#lib/playable.js';
	import { player, type PlayContext } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';

	let album = $state<Schemas['AlbumDetail'] | null>(null);
	let release = $state<Schemas['ReleaseDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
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

	// Arriving from a search hit or the player title (#track-…): bring the row into view
	// and put the focus on its play button, once per arrival.
	let landed = '';
	$effect(() => {
		const hash = page.url.hash;
		if (!release || !hash.startsWith('#track-') || landed === hash + release.id) return;
		landed = hash + release.id;
		void tick().then(() => {
			const row = document.getElementById(decodeURIComponent(hash.slice(1)));
			if (!row) return;
			row.scrollIntoView({ block: 'center' });
			row.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
		});
	});

	async function loadAlbum(albumId: string) {
		error = null;
		try {
			album = await call(
				api.GET('/api/v1/library/release-groups/{id}', { params: { path: { id: albumId } } })
			);
		} catch (e) {
			album = null;
			error = loadError(e);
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
	/** The "Default edition" sheet, from the hero's ⋯ (ED-003). */
	let defaultsOpen = $state(false);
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

	/** An edition in a picker: its name, then what tells it apart. */
	function editionOption(id: string) {
		const e = album?.editions.find((x) => x.id === id);
		if (!e) return 'another edition';
		return [editionName(e), e.date?.slice(0, 4), e.country, e.format].filter(Boolean).join(' · ');
	}

	function editionFacts(e: Schemas['Edition']) {
		const labels = e.labels
			.map((l) => [l.name, l.catalog_number].filter(Boolean).join(' '))
			.filter(Boolean)
			.join(', ');
		return [partialDate(e.date), e.country, labels, e.format].filter(Boolean).join(' · ');
	}

	// ED-003: "play the album" plays the preferred edition: the listener's, else the one an
	// admin chose for everyone, else the best copy in the library.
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

	/** The edition's files as the player names them ("FLAC · 16 bit · 44.1 kHz"), when they
	 *  all agree; otherwise the server's summary ("Mixed"). */
	const formatSummary = $derived.by(() => {
		const lines = new Set(
			(release?.media ?? []).flatMap((m) =>
				m.tracks.flatMap((t) => (t.files[0] ? [formatLine(t.files[0])] : []))
			)
		);
		if (lines.size === 1) return [...lines][0];
		return qualityWords(release?.quality ?? album?.quality);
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

	const queue = $derived<Schemas['PlayableTrack'][]>(release ? releaseQueue(release, album) : []);

	// Select: tracks of this edition to play or add together; another edition starts afresh.
	const sel = new Selection();
	const chosen = $derived(queue.filter((t) => sel.has(t.track_id)));
	$effect(() => {
		void release?.id;
		untrack(() => sel.stop());
	});
	const canPlay = $derived(queue.some((t) => canPlayTrack(t)));
	/** Files are here, but none in a format this browser plays (DSD, WavPack, APE…). */
	const cantPlay = $derived(
		!canPlay && queue.some((t) => t.file_id)
			? notPlayableReason(
					queue.filter((t) => t.file).map((t) => formatLine(t.file).split(' · ')[0])
				)
			: ''
	);
	const context = $derived<PlayContext | null>(
		release && album
			? { label: release.title, href: `/albums/${album.id}?edition=${release.id}` }
			: null
	);

	function playFrom(trackId: string) {
		player.playOrToggle(
			queue,
			queue.findIndex((t) => t.track_id === trackId),
			context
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
	/** © and ℗ holders, each under its own name: "Copyright", "Phonographic copyright". */
	const rights = (role: string, sign: string) =>
		(release?.credits ?? [])
			.filter((c) => !c.hidden && c.role === role)
			.map((c) => `${sign} ${c.name}`);
	const facts = $derived.by(() => {
		if (!release) return [] as [string, string][];
		const released = [partialDate(release.date), release.country].filter(Boolean).join(' · ');
		const format = [release.format, release.packaging].filter(Boolean).join(' · ');
		// The script only when it is not the Latin one most releases are in.
		const script = release.script && release.script !== 'Latn' ? release.script : null;
		return (
			[
				['Released', released],
				['Format', format],
				['Barcode', release.barcode],
				['Status', release.status ? capitalize(release.status) : null],
				['Language', displayName(release.language, 'language')],
				['Script', script ? displayName(script, 'script') : null],
				['Copyright', [release.copyright, ...rights('copyright', '©')].filter(Boolean).join(' · ')],
				['Phonographic copyright', rights('phonographic_copyright', '℗').join(' · ')]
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

<PageTitle value={album?.title} />

<div class="page">
	<BackLink href="/albums" label="Albums" />

	{#if error}
		<Missing
			{error}
			what="album"
			list={{ href: '/albums', label: 'Albums' }}
			onretry={() => void loadAlbum(id)}
		/>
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
				<div class="titles">
					<h1>{album.title}</h1>
					{#if disambiguation}<p class="dis muted">{disambiguation}</p>{/if}
					<div class="artist"><Credits credit={album.artist_credit} /></div>
				</div>
				<div class="meta">
					<span class="spec">
						{[
							...types,
							years,
							release
								? release.local_track_count < release.track_count
									? `${release.local_track_count} of ${count(release.track_count, 'track')}`
									: count(release.local_track_count, 'track')
								: '',
							release ? longDuration(release.duration_ms) : '',
							release?.source === 'tags' && !admin ? 'From file tags' : ''
						]
							.filter(Boolean)
							.join(' · ')}
					</span>
					{#if formatSummary}<span class="badge accent">{formatSummary}</span>{/if}
				</div>
				<div class="actions">
					<PlayButton
						href={context?.href}
						onplay={() => player.play(queue, 0, context)}
						disabled={!canPlay}
					/>
					<button class="btn" onclick={() => player.shuffle(queue, context)} disabled={!canPlay}>
						<Icon name="shuffle" size={18} /> Shuffle
					</button>
					<button
						class="btn hero-extra"
						onclick={() =>
							picker.open(
								queue.filter((t) => t.file_id),
								release?.title ?? album?.title ?? ''
							)}
						disabled={!queue.some((t) => t.file_id)}
					>
						<Icon name="playlistAdd" size={18} /> Add to playlist
					</button>
					{#if queue.some((t) => t.file_id)}
						<TrackMenu
							tracks={queue.filter((t) => t.file_id)}
							label={release?.title ?? album?.title ?? ''}
							name="More for the album {release?.title ?? album?.title ?? ''}"
							album={false}
							extra={inLibrary.length > 1
								? [{ label: 'Default edition…', icon: 'disc', run: () => (defaultsOpen = true) }]
								: []}
						/>
					{/if}
				</div>
				{#if cantPlay}<p class="small muted cant">{cantPlay}</p>{/if}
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
							{#if e.id === album.preferred_edition_id}<span class="badge">
									Plays by default
								</span>{/if}
						</span>
						<span class="small muted">{editionFacts(e)}</span>
						<span class="small muted">
							{count(e.local_track_count, 'track')}{e.local_track_count < e.track_count
								? ` of ${e.track_count}`
								: ''}{e.quality ? ' · ' + qualityWords(e.quality) : ''}
						</span>
					</button>
				{/each}
			</div>
		{/if}

		{#if message}<p class="note small" role="status">{message}</p>{/if}

		{#if release?.source === 'tags' && admin}
			<p class="card small muted notice">
				This album is not matched to MusicBrainz yet, so its details come from the file tags.
				{#if release.matches[0]}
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
				<div class="tracks-head">
					<h2 id="h-tracks">Tracks</h2>
					{#if queue.length > 1}
						<button class="btn ghost" aria-pressed={sel.on} onclick={() => sel.toggle()}>
							{sel.on ? 'Done' : 'Select'}
						</button>
					{/if}
				</div>
				<Tracklist
					{release}
					credits={visibleCredits}
					playables={queue}
					onplay={playFrom}
					selection={sel}
				/>
				<SelectionBar selection={sel} tracks={chosen} />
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

		<!-- 2. About, with the listener numbers (global; personal statistics come with playback) -->
		{#if album.about.descriptions.length || listeners.length}
			<section class="section" aria-labelledby="h-about">
				<h2 id="h-about">About</h2>
				{#if album.about.descriptions.length}<About descriptions={album.about.descriptions} />{/if}
				{#if listeners.length}
					<section class="listeners" aria-labelledby="h-listeners">
						<h3 id="h-listeners" class="small muted">Listeners</h3>
						<ListenerStats stats={listeners} />
					</section>
				{/if}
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
											{#if l.catalog_number}<span class="muted">
													·
													<span class="cat tabular">{l.catalog_number}</span>
												</span>{/if}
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
													? ` · ${f.descriptions.join(', ')}`
													: ''}{f.text ? ` (${f.text})` : ''}
											</div>
										{/each}
									</dd>
								{/if}
								{#each d.identifiers as x, i (i)}
									<dt>{x.type}</dt>
									<dd>
										<span class="tabular">{x.value}</span><span class="muted">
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

		<!-- 6. Other editions and more by this artist -->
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
									<div class="t">
										{editionName(e)}<span class="badge">Not in your library</span>
									</div>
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

		<!-- 7. Links -->
		{#if links.length}
			<section class="section" aria-labelledby="h-links">
				<h2 id="h-links">Links</h2>
				<ExternalLinks {links} />
			</section>
		{/if}

		<!-- 8. Admin actions: folded away, so the album ends with the album. -->
		{#if admin && release}
			<section class="section" aria-labelledby="h-admin">
				<details class="admin-box">
					<summary>
						<h2 id="h-admin">Admin</h2>
						<span class="small muted">Match, refresh and edit fields</span>
					</summary>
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
								<!-- One per local folder; with several, each says which folder it fixes. -->
								{#each release.matches as m (m.local_album_id)}
									<a class="btn fix" href="/review/{m.local_album_id}">
										<Icon name="review" size={16} />
										{#if release.matches.length > 1}
											<span class="folder">Fix match: {folderName(m.folder)}</span>
										{:else}
											Fix match
										{/if}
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
								Edited fields are kept when the metadata is refreshed. To hide a credit, tick
								<strong>Edit which credits show</strong> under Credits, then use the eye beside it.
							</p>
							<EditFields {album} {release} onchange={reload} />
						</div>
					</div>
				</details>
			</section>
		{/if}
	{:else}
		<PageLoading label="Loading the album" />
	{/if}
</div>

{#if album && inLibrary.length > 1}
	<Sheet bind:open={defaultsOpen} label="Default edition">
		<div class="defaults">
			<p class="small muted">
				The edition this album opens on, and the one that plays from album cards, search and artist
				pages. Picking a tab on the page only changes what it shows.
			</p>
			<label class="def">
				<span>For you</span>
				<select
					class="input"
					value={album.preferred_edition_choice ?? ''}
					disabled={!!busy}
					onchange={(e) => setPreferred(false, e.currentTarget.value || null)}
				>
					<option value="">
						{album.preferred_edition_global
							? `Everyone’s default (${editionOption(album.preferred_edition_global)})`
							: 'The best copy in the library'}
					</option>
					{#each inLibrary as e (e.id)}<option value={e.id}>{editionOption(e.id)}</option>{/each}
				</select>
			</label>
			{#if admin}
				<label class="def">
					<span>For everyone</span>
					<select
						class="input"
						value={album.preferred_edition_global ?? ''}
						disabled={!!busy}
						onchange={(e) => setPreferred(true, e.currentTarget.value || null)}
					>
						<option value="">The best copy in the library</option>
						{#each inLibrary as e (e.id)}<option value={e.id}>{editionOption(e.id)}</option>{/each}
					</select>
					<span class="small muted">Anyone who hasn’t picked their own gets this one.</span>
				</label>
			{/if}
			{#if message}<p class="small" role="status">{message}</p>{/if}
		</div>
	</Sheet>
{/if}

<style>
	.head {
		display: grid;
		grid-template-columns: minmax(180px, 260px) 1fr;
		gap: 2rem;
		align-items: end;
	}
	h1 {
		font-size: clamp(2.25rem, 5vw, 5rem);
		line-height: 1.02;
		letter-spacing: -0.015em;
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
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
		margin-top: 1rem;
	}
	.cant {
		margin: 0.6rem 0 0;
		max-width: 36rem;
	}
	/* Phones: Play, Shuffle and ⋯ on one row; Add to playlist is in ⋯, never a bare icon. */
	@media (max-width: 760px) {
		.actions {
			flex-wrap: nowrap;
		}
		.actions .hero-extra {
			display: none;
		}
		.actions .btn {
			min-height: 44px;
		}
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
	/* A chosen card: lifted ground, as the sharing choices and the theme switch. */
	.edition.selected {
		border-color: var(--fg-muted);
		background: var(--bg-lift);
	}
	.edition:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.defaults {
		display: grid;
		gap: 1rem;
	}
	.defaults p {
		margin: 0;
	}
	.def {
		display: grid;
		gap: 0.35rem;
		font-weight: 600;
	}
	.def select {
		min-height: 44px;
	}
	.listeners h3 {
		margin: 0 0 0.5rem;
		font-weight: 600;
	}
	.listeners {
		margin-top: 1.25rem;
	}
	h2 + .listeners {
		margin-top: 0;
	}
	.note {
		margin: 1rem 0 0;
	}
	.notice {
		margin: 1.5rem 0 0;
	}
	/* The section's heading with Select at its right; .section > h2 no longer reaches it. */
	.tracks-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.9rem;
	}
	.tracks-head h2 {
		margin: 0;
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
		font-size: 1rem;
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
		max-width: 52rem;
	}
	/* Editions elsewhere: a plain rule between them and a badge, like any other list. */
	.other {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		padding: 0.6rem 0;
		border-bottom: 1px solid var(--border);
		color: var(--fg-muted);
	}
	.other .t {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.3rem 0.6rem;
		font-weight: 650;
		color: var(--fg);
	}
	.admin-box summary {
		display: flex;
		align-items: baseline;
		gap: 0.75rem;
		min-height: 44px;
		padding: 0.5rem 0;
		cursor: pointer;
		list-style: none;
	}
	.admin-box summary::-webkit-details-marker {
		display: none;
	}
	/* A chevron that turns when the section opens. */
	.admin-box summary::before {
		content: '';
		align-self: center;
		width: 0.45rem;
		height: 0.45rem;
		border-right: 1.5px solid var(--fg-muted);
		border-bottom: 1.5px solid var(--fg-muted);
		transform: rotate(-45deg);
		transition: transform 0.15s;
	}
	.admin-box[open] summary::before {
		transform: rotate(45deg);
	}
	.admin-box summary h2 {
		margin: 0;
	}
	.admin {
		display: grid;
		gap: 1.25rem;
		margin-top: 0.75rem;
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
	/* A catalogue number is one token: it never breaks at its hyphen. */
	.cat {
		white-space: nowrap;
	}
	.fix .folder {
		max-width: 18rem;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.sub p {
		margin: 0.2rem 0 0.75rem;
	}

	@media (max-width: 760px) {
		/* A sleeve row: the cover at about 40% beside the title, the spec line and the buttons
		   under both, so Tracks starts on the first screen. */
		.head {
			grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
			gap: 0 1rem;
			align-items: end;
		}
		.info {
			display: contents;
		}
		.art {
			width: 100%;
		}
		.titles {
			min-width: 0;
		}
		h1 {
			font-size: 1.75rem;
			line-height: 1.1;
			letter-spacing: -0.02em;
			overflow-wrap: anywhere;
		}
		.artist {
			font-size: 1rem;
		}
		.meta,
		.actions,
		.cant {
			grid-column: 1 / -1;
		}
	}
</style>
