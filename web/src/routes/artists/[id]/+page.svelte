<script lang="ts">
	// Person page (§6.8): header, members, then Discography, Credits and Writing tabs,
	// and collaborators.
	import Missing from '#lib/components/Missing.svelte';
	import PageLoading from '#lib/components/PageLoading.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import PlayButton from '#lib/components/PlayButton.svelte';
	import BackLink from '#lib/components/BackLink.svelte';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, imageUrl, searchLibrary, type Schemas } from '#lib/api/client.js';
	import About from '#lib/components/About.svelte';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import Cover from '#lib/components/Cover.svelte';
	import ExternalLinks from '#lib/components/ExternalLinks.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import ListenerStats from '#lib/components/ListenerStats.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import Sheet from '#lib/components/Sheet.svelte';
	import type { MenuItem } from '#lib/menu.js';
	import { MediaQuery } from 'svelte/reactivity';
	import WeightedTags from '#lib/components/WeightedTags.svelte';
	import { roleName } from '#lib/credits.js';
	import { groupDiscography } from '#lib/discography.js';
	import {
		capitalize,
		count,
		decadeLabel,
		decadeOf,
		duration,
		lifeSpan,
		partialDate,
		plural,
		sourceName
	} from '#lib/format.js';
	import { artistQueue } from '#lib/play.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';

	type Tab = 'discography' | 'credits' | 'writing';
	const TABS: { id: Tab; label: string }[] = [
		{ id: 'discography', label: 'Discography' },
		{ id: 'credits', label: 'Credits' },
		{ id: 'writing', label: 'Writing' }
	];

	let artist = $state<Schemas['ArtistDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
	let credits = $state<Schemas['PersonCredit'][] | null>(null);
	let works = $state<Schemas['WrittenWork'][] | null>(null);
	let tabError = $state<string | null>(null);
	let libraryOnly = $state(true);
	let roleFilter = $state('');
	let decadeFilter = $state('');
	// By release first: one row per record, the roles on it in one line (not the same
	// release repeated under each role).
	let groupBy = $state<'role' | 'release'>('release');
	let playing = $state<string | null>(null);
	let openWorks = $state<Record<string, Schemas['WorkDetail'] | 'loading'>>({});
	// The photo id whose download failed, so the placeholder shows instead of a broken image.
	let brokenPhoto = $state<string | null>(null);

	const id = $derived(page.params.id ?? '');
	// Someone only credited on tracks (a session player, an engineer) has no discography of
	// their own: their page opens on Credits.
	const defaultTab = $derived<Tab>(
		artist && !artist.albums.length && !artist.appears_on.length ? 'credits' : 'discography'
	);
	const tab = $derived<Tab>(
		(TABS.find((t) => t.id === page.url.searchParams.get('tab'))?.id as Tab) ?? defaultTab
	);

	$effect(() => {
		void live.libraryVersion;
		void load(id);
	});

	// Tabs load their data when first shown (and again when the library changes).
	$effect(() => {
		void live.libraryVersion;
		const artistId = id;
		credits = null;
		works = null;
		openWorks = {};
		void artistId;
	});
	$effect(() => {
		if (tab === 'credits' && credits === null) void loadCredits(id);
		if (tab === 'writing' && works === null) void loadWorks(id);
	});

	async function load(artistId: string) {
		error = null;
		try {
			artist = await call(
				api.GET('/api/v1/library/artists/{id}', { params: { path: { id: artistId } } })
			);
		} catch (e) {
			artist = null;
			error = loadError(e);
		}
	}

	async function loadCredits(artistId: string) {
		try {
			credits = await call(
				api.GET('/api/v1/library/artists/{id}/credits', { params: { path: { id: artistId } } })
			);
		} catch (e) {
			credits = [];
			tabError = String((e as Error).message ?? e);
		}
	}

	async function loadWorks(artistId: string) {
		try {
			works = await call(
				api.GET('/api/v1/library/artists/{id}/works', { params: { path: { id: artistId } } })
			);
		} catch (e) {
			works = [];
			tabError = String((e as Error).message ?? e);
		}
	}

	function setTab(t: Tab) {
		const url = new URL(page.url.href);
		if (t === defaultTab) url.searchParams.delete('tab');
		else url.searchParams.set('tab', t);
		void goto(url, { replace: true, reset: false });
	}

	function onTabKey(e: KeyboardEvent, i: number) {
		const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
		if (!d) return;
		e.preventDefault();
		const next = TABS[(i + d + TABS.length) % TABS.length];
		setTab(next.id);
		document.getElementById(`tab-${next.id}`)?.focus();
	}

	// Header (PER-001)
	const about = $derived(artist?.about);
	const isGroup = $derived(artist?.type?.toLowerCase() === 'group');
	const span = $derived.by(() => {
		if (!artist) return '';
		if (isGroup || artist.type?.toLowerCase() !== 'person') {
			const s = lifeSpan(artist.begin_date, artist.end_date, about?.ended);
			return s ? `Active ${s}` : '';
		}
		return [
			artist.begin_date ? `Born ${partialDate(artist.begin_date)}` : null,
			artist.end_date ? `died ${partialDate(artist.end_date)}` : null
		]
			.filter(Boolean)
			.join(', ');
	});
	const photo = $derived(about?.image_id && about.image_id !== brokenPhoto ? about.image_id : null);
	const aliases = $derived(
		(about?.aliases ?? []).filter(
			(a, i, all) => a.name !== artist?.name && all.findIndex((x) => x.name === a.name) === i
		)
	);
	const facts = $derived(
		[about?.gender ? capitalize(about.gender) : null, span, about?.area ?? artist?.country].filter(
			Boolean
		)
	);
	// What the artist did on the records in the library, besides being the main artist.
	const roles = $derived(
		(about?.roles ?? [])
			.filter((r) => r.category !== 'main_artists')
			.map((r) => `${roleName(r)} (${count(r.tracks, 'track')})`)
	);
	const listeners = $derived(
		(about?.listeners ?? []).filter((s) => s.listeners != null || s.plays != null)
	);

	function years(m: Schemas['Membership']) {
		return lifeSpan(m.begin_date, m.end_date, m.ended);
	}

	/** "Former member · 2008–2015", "Original member · since 2008": said in words, not faded. */
	function memberLine(m: Schemas['Membership']) {
		const status = m.ended
			? m.original
				? 'Former original member'
				: 'Former member'
			: m.original
				? 'Original member'
				: null;
		return [status, years(m)].filter(Boolean).join(' · ');
	}

	// Discography (PER-003)
	type DiscItem = {
		key: string;
		title: string;
		primary_type?: string | null;
		secondary_types: string[];
		card?: Schemas['AlbumCard'];
		elsewhere?: Schemas['DiscographyEntry'];
	};
	const discography = $derived.by(() => {
		if (!artist) return [];
		const items: DiscItem[] = artist.albums.map((a) => ({
			key: a.id,
			title: a.title,
			primary_type: a.primary_type,
			secondary_types: a.secondary_types,
			card: a
		}));
		if (!libraryOnly)
			for (const d of artist.about.discography_elsewhere)
				items.push({
					key: d.id,
					title: d.title,
					primary_type: d.primary_type,
					secondary_types: d.secondary_types,
					elsewhere: d
				});
		return groupDiscography(items);
	});

	// Credits (PER-003): grouped by role, filterable by role and decade, playable.
	const roleKey = (c: { role: string; instrument?: string | null }) =>
		`${c.role}|${c.instrument ?? ''}`;
	const roleOptions = $derived.by(() => {
		const options: { key: string; label: string }[] = [];
		for (const c of credits ?? [])
			if (!options.some((o) => o.key === roleKey(c)))
				options.push({ key: roleKey(c), label: roleName(c) });
		return options;
	});
	const decades = $derived(
		[...new Set((credits ?? []).filter((c) => c.year).map((c) => decadeOf(c.year!)))].sort()
	);
	const filtered = $derived(
		(credits ?? []).filter(
			(c) =>
				(!roleFilter || roleKey(c) === roleFilter) &&
				(!decadeFilter || (c.year != null && decadeOf(c.year) === Number(decadeFilter)))
		)
	);
	const creditGroups = $derived.by(() => {
		const groups: { key: string; name: string; items: Schemas['PersonCredit'][] }[] = [];
		for (const c of filtered) {
			let g = groups.find((x) => x.key === roleKey(c));
			if (!g) groups.push((g = { key: roleKey(c), name: roleName(c), items: [] }));
			g.items.push(c);
		}
		return groups;
	});

	// The same credits by release: one row per album, its roles listed under it.
	const releaseGroups = $derived.by(() => {
		const groups: {
			key: string;
			first: Schemas['PersonCredit'];
			items: Schemas['PersonCredit'][];
		}[] = [];
		for (const c of filtered) {
			let g = groups.find((x) => x.key === c.release_id);
			if (!g) groups.push((g = { key: c.release_id, first: c, items: [] }));
			g.items.push(c);
		}
		return groups.sort(
			(a, b) =>
				(a.first.year ?? 9999) - (b.first.year ?? 9999) ||
				a.first.release_title.localeCompare(b.first.release_title)
		);
	});

	function groupCounts(items: Schemas['PersonCredit'][]) {
		const releases = new Set(items.map((c) => c.release_id)).size;
		const tracks = items.reduce(
			(n, c) => n + (c.whole_release ? c.track_count : c.credited_tracks),
			0
		);
		return `${count(releases, 'release')} · ${count(tracks, 'track')}`;
	}

	function shortTracks(c: Schemas['PersonCredit']) {
		return c.whole_release ? 'all tracks' : `${c.credited_tracks} of ${c.track_count}`;
	}
	function creditTracks(c: Schemas['PersonCredit']) {
		if (c.whole_release) return `all ${count(c.track_count, 'track')}`;
		return `${c.credited_tracks} of ${count(c.track_count, 'track')}`;
	}

	// Play, Shuffle and Add to playlist for the artist's own albums (oldest first, each on
	// its preferred edition). Fetched once per visit.
	let own = $state<{ id: string; tracks: Schemas['PlayableTrack'][] } | null>(null);
	let ownBusy = $state(false);

	async function withOwn(run: (tracks: Schemas['PlayableTrack'][]) => void) {
		if (!artist) return;
		const a = artist;
		ownBusy = true;
		try {
			if (own?.id !== a.id) own = { id: a.id, tracks: (await artistQueue(a.id, a.name)).tracks };
			run(own.tracks);
		} catch (e) {
			toast.show(`Couldn't load ${a.name}'s tracks: ${(e as Error).message ?? e}`);
		} finally {
			ownBusy = false;
		}
	}
	const ownContext = $derived(
		artist ? { label: artist.name, href: `/artists/${artist.id}` } : null
	);
	const saveOwn = () =>
		withOwn((t) =>
			picker.open(
				t.filter((x) => x.file_id),
				artist?.name ?? ''
			)
		);
	const saveCredits = () => playCredits('', 'hero', 'save', true);

	/** Plays every track behind the credits of `key` (or all roles), within the decade filter
	 *  unless `all`; `shuffle` shuffles them, `save` offers them to a playlist instead
	 *  ("Mae Lund: bass, 1990s"). Hero buttons (`all`) report through a toast, the Credits
	 *  tab through its own error line. */
	async function playCredits(
		key: string,
		label: string,
		mode: 'play' | 'shuffle' | 'save' = 'play',
		all = false
	) {
		if (!artist) return;
		const a = artist;
		const [role, instrument] = key ? key.split('|') : ['', ''];
		const decade = !all && decadeFilter ? Number(decadeFilter) : null;
		const fail = (message: string) => (all ? toast.show(message) : (tabError = message));
		playing = label;
		tabError = null;
		try {
			const tracks = await call(
				api.GET('/api/v1/library/artists/{id}/credits/tracks', {
					params: {
						path: { id: a.id },
						query: {
							...(role ? { role } : {}),
							...(instrument ? { instrument } : {}),
							...(decade != null ? { year_from: decade, year_to: decade + 9 } : {})
						}
					}
				})
			);
			const context = { label: a.name, href: `/artists/${a.id}` };
			if (!tracks.some((t) => t.file_id)) fail('None of these tracks has a file in the library.');
			else if (mode === 'save') {
				const what = [
					roleOptions.find((o) => o.key === key)?.label.toLowerCase(),
					decade != null ? decadeLabel(decade) : ''
				]
					.filter(Boolean)
					.join(', ');
				const name = what ? `${a.name}: ${what}` : `${a.name}: credits`;
				picker.open(
					tracks.filter((t) => t.file_id),
					name,
					name
				);
			} else if (mode === 'shuffle') player.shuffle(tracks, context);
			else player.play(tracks, 0, context);
		} catch (e) {
			fail(`Couldn't load ${a.name}'s credits: ${(e as Error).message ?? e}`);
		} finally {
			playing = null;
		}
	}
	// People known only from the credits get their page-level Play from those credits.
	const creditsOnly = $derived(
		!artist?.album_count && (about?.roles ?? []).some((r) => r.category !== 'main_artists')
	);
	const narrowed = $derived(!!roleFilter || !!decadeFilter);

	// The hero's ⋯: on phones it holds Add to playlist; for admins, an artist known only from
	// file tags also gets "Same person as…", which folds it into the artist it really is.
	const phone = new MediaQuery('max-width: 760px');
	const canMerge = $derived(session.isAdmin && !!artist && !artist.mbid);
	function heroMenu(add?: () => unknown): MenuItem[] {
		return [
			...(phone.current && add
				? [{ label: 'Add to playlist…', icon: 'playlistAdd' as const, run: () => void add() }]
				: []),
			...(canMerge
				? [{ label: 'Same person as…', icon: 'users' as const, run: () => openMerge() }]
				: [])
		];
	}

	let mergeOpen = $state(false);
	let mergeQuery = $state('');
	let mergeHits = $state<Schemas['SearchHit'][]>([]);
	let mergeInto = $state<Schemas['SearchHit'] | null>(null);
	let mergeBusy = $state(false);
	let mergeError = $state<string | null>(null);
	let mergeSearch: AbortController | null = null;

	function openMerge() {
		mergeQuery = artist?.name ?? '';
		mergeInto = null;
		mergeError = null;
		mergeOpen = true;
		void findMerge();
	}

	/** Artists by name, this one left out: the same name first, as search ranks it. */
	async function findMerge() {
		mergeSearch?.abort();
		const q = mergeQuery.trim();
		if (!q) {
			mergeHits = [];
			return;
		}
		const ctl = (mergeSearch = new AbortController());
		try {
			const r = await searchLibrary(q, 12, ctl.signal);
			mergeHits = (r.groups.find((g) => g.type === 'artist')?.hits ?? []).filter(
				(h) => h.id !== artist?.id
			);
			mergeError = null;
		} catch (e) {
			if (!ctl.signal.aborted) mergeError = `Couldn’t search: ${(e as Error).message ?? e}`;
		}
	}

	async function merge() {
		if (!artist || !mergeInto) return;
		const into = mergeInto;
		mergeBusy = true;
		mergeError = null;
		try {
			await call(
				api.POST('/api/v1/library/artists/{id}/merge', {
					params: { path: { id: artist.id } },
					body: { into: into.id }
				})
			);
			mergeOpen = false;
			toast.show(`Merged “${artist.name}” from file tags into ${into.name}.`);
			void goto(`/artists/${into.id}`);
		} catch (e) {
			mergeError = `Couldn’t merge: ${(e as Error).message ?? e}`;
		} finally {
			mergeBusy = false;
		}
	}

	// Writing (PER-003): works with their recordings in the library.
	async function toggleWork(w: Schemas['WrittenWork']) {
		if (openWorks[w.work_id]) {
			delete openWorks[w.work_id];
			return;
		}
		openWorks[w.work_id] = 'loading';
		try {
			openWorks[w.work_id] = await call(
				api.GET('/api/v1/library/works/{id}', { params: { path: { id: w.work_id } } })
			);
		} catch (e) {
			delete openWorks[w.work_id];
			tabError = String((e as Error).message ?? e);
		}
	}
</script>

<PageTitle value={artist?.name} />

<div class="page">
	<BackLink href="/artists" label="Artists" />
	{#if error}
		<Missing
			{error}
			what="artist"
			list={{ href: '/artists', label: 'Artists' }}
			onretry={() => void load(id)}
		/>
	{:else if artist && about}
		<header class="head">
			<figure class="pic">
				{#if photo}
					<span class="screen">
						<img
							class="photo"
							src={imageUrl(photo, 512)}
							alt="Photo of {artist.name}"
							width="180"
							height="180"
							onerror={() => (brokenPhoto = photo)}
						/>
					</span>
				{:else}
					<Cover title={artist.name} size={256} person />
				{/if}
				{#if photo && about.image && (about.image.attribution || about.image.license)}
					<figcaption class="attr small faint">
						{#if about.image.comment?.startsWith('http')}
							<a class="link" href={about.image.comment} target="_blank" rel="noopener noreferrer">
								{about.image.attribution ?? sourceName(about.image.source)}
							</a>
						{:else}
							{about.image.attribution ?? sourceName(about.image.source)}
						{/if}
						{#if about.image.license && !about.image.attribution?.includes(about.image.license)}
							· {about.image.license}
						{/if}
					</figcaption>
				{/if}
			</figure>
			<div class="info">
				<h1>{artist.name}</h1>
				{#if artist.disambiguation}<p class="dis muted">{artist.disambiguation}</p>{/if}
				<p class="facts spec">{[artist.type ?? 'Artist', ...facts].join(' · ')}</p>
				{#if aliases.length}
					<p class="small muted">
						Also known as {aliases.map((a) => a.name).join(', ')}
					</p>
				{/if}
				{#if artist.album_count || artist.track_count}
					<p class="small muted">
						{count(artist.album_count, 'album')} · {count(artist.track_count, 'track')} in the library
					</p>
				{/if}
				{#if roles.length}
					<p class="small muted">Credited for {roles.join(' · ')}</p>
				{/if}
				{#if artist.album_count}
					<div class="actions">
						<PlayButton
							href={ownContext?.href}
							disabled={ownBusy}
							onplay={() => withOwn((t) => player.play(t, 0, ownContext))}
						/>
						<button
							class="btn"
							disabled={ownBusy}
							onclick={() => withOwn((t) => player.shuffle(t, ownContext))}
						>
							<Icon name="shuffle" size={18} /> Shuffle
						</button>
						<button class="btn hero-extra" disabled={ownBusy} onclick={saveOwn}>
							<Icon name="playlistAdd" size={18} /> Add to playlist
						</button>
						{#if heroMenu(saveOwn).length}
							<Menu
								items={heroMenu(saveOwn)}
								label="More for {artist?.name ?? 'this artist'}"
								title={artist?.name ?? ''}
							/>
						{/if}
					</div>
				{:else if creditsOnly}
					<div class="actions">
						<PlayButton
							href={ownContext?.href}
							label="Play all credits"
							disabled={!!playing}
							onplay={() => playCredits('', 'hero', 'play', true)}
						/>
						<button
							class="btn"
							disabled={!!playing}
							onclick={() => playCredits('', 'hero', 'shuffle', true)}
						>
							<Icon name="shuffle" size={18} /> Shuffle
						</button>
						<button class="btn hero-extra" disabled={!!playing} onclick={saveCredits}>
							<Icon name="playlistAdd" size={18} /> Add to playlist
						</button>
						{#if heroMenu(saveCredits).length}
							<Menu
								items={heroMenu(saveCredits)}
								label="More for {artist?.name ?? 'this person'}"
								title={artist?.name ?? ''}
							/>
						{/if}
					</div>
				{:else if canMerge}
					<div class="actions">
						<Menu
							items={heroMenu()}
							label="More for {artist?.name ?? 'this artist'}"
							title={artist?.name ?? ''}
						/>
					</div>
				{/if}
			</div>
		</header>

		{#if about.descriptions.length}
			<section class="section bio" aria-label="Biography">
				<About descriptions={about.descriptions} />
			</section>
		{/if}

		{#if about.members.length || about.member_of.length}
			<section class="section" aria-labelledby="h-members">
				<h2 id="h-members">{about.members.length ? 'Members' : 'Member of'}</h2>
				<ul class="members">
					{#each about.members.length ? about.members : about.member_of as m (m.artist_id + (m.begin_date ?? ''))}
						<li class="card member">
							<a class="link strong" href="/artists/{m.artist_id}">{m.name}</a>
							{#if m.roles.filter((r) => r !== 'original').length}
								<span class="small">{m.roles.filter((r) => r !== 'original').join(', ')}</span>
							{/if}
							<span class="small muted">{memberLine(m)}</span>
						</li>
					{/each}
				</ul>
				{#if about.members.length && about.member_of.length}
					<h3 class="sub">Member of</h3>
					<ul class="members">
						{#each about.member_of as m (m.artist_id + (m.begin_date ?? ''))}
							<li class="card member">
								<a class="link strong" href="/artists/{m.artist_id}">{m.name}</a>
								<span class="small muted">{memberLine(m)}</span>
							</li>
						{/each}
					</ul>
				{/if}
			</section>
		{/if}

		<div class="tabs" role="tablist" aria-label="{artist.name}: sections">
			{#each TABS as t, i (t.id)}
				<button
					id="tab-{t.id}"
					class="tab"
					role="tab"
					aria-selected={tab === t.id}
					aria-controls="panel"
					tabindex={tab === t.id ? 0 : -1}
					onclick={() => setTab(t.id)}
					onkeydown={(e) => onTabKey(e, i)}
				>
					{t.label}
				</button>
			{/each}
		</div>

		<div id="panel" class="panel" role="tabpanel" aria-labelledby="tab-{tab}" tabindex="-1">
			{#if tabError}<p class="error" role="alert">{tabError}</p>{/if}

			{#if tab === 'discography'}
				<label class="toggle small">
					<input type="checkbox" bind:checked={libraryOnly} />
					In my library only
					{#if !libraryOnly && about.discography_elsewhere.length}
						<span class="muted">
							· {count(about.discography_elsewhere.length, 'release group')} not in your library
						</span>
					{/if}
				</label>
				{#each discography as g (g.group)}
					<section class="group">
						<h2>{g.group}</h2>
						<div class="grid">
							{#each g.items as item (item.key)}
								{#if item.card}
									<AlbumCard album={item.card} />
								{:else if item.elsewhere}
									<a
										class="elsewhere"
										href={item.elsewhere.mbid
											? `https://musicbrainz.org/release-group/${item.elsewhere.mbid}`
											: undefined}
										target="_blank"
										rel="noopener noreferrer"
									>
										<Cover title={item.title} />
										<span class="t">{item.title}</span>
										<span class="small">
											{item.elsewhere.first_release_date?.slice(0, 4) ?? ''} · not in your library
											<Icon name="external" size={12} />
										</span>
									</a>
								{/if}
							{/each}
						</div>
					</section>
				{:else}
					<p class="muted">No releases as main artist{libraryOnly ? ' in your library' : ''}.</p>
				{/each}
				{#if artist.appears_on.length}
					<section class="group">
						<h2>Appears on</h2>
						<div class="grid">
							{#each artist.appears_on as album (album.id)}<AlbumCard {album} />{/each}
						</div>
					</section>
				{/if}
			{:else if tab === 'credits'}
				{#if credits === null}
					<p class="muted">Loading…</p>
				{:else if !credits.length}
					<p class="muted">No credits in the library.</p>
				{:else}
					<div class="filters">
						<label class="field">
							Role
							<select class="input" bind:value={roleFilter}>
								<option value="">All roles</option>
								{#each roleOptions as o (o.key)}<option value={o.key}>{o.label}</option>{/each}
							</select>
						</label>
						<label class="field">
							Decade
							<select class="input" bind:value={decadeFilter}>
								<option value="">All years</option>
								{#each decades as d (d)}<option value={String(d)}>{decadeLabel(d)}</option>{/each}
							</select>
						</label>
						<label class="field">
							Group by
							<select class="input" bind:value={groupBy}>
								<option value="role">Role</option>
								<option value="release">Release</option>
							</select>
						</label>
						<!-- The hero already plays every credit; here Play keeps to the filters. -->
						{#if narrowed || !creditsOnly}
							<button
								class="btn"
								disabled={!!playing || !filtered.length}
								onclick={() => playCredits(roleFilter, 'all')}
							>
								<Icon name="playSolid" size={16} />
								{playing === 'all' ? 'Loading…' : narrowed ? 'Play these' : 'Play all credits'}
							</button>
						{/if}
						<button
							class="btn"
							disabled={!!playing || !filtered.length}
							onclick={() => playCredits(roleFilter, 'save', 'save')}
						>
							<Icon name="playlistAdd" size={18} />
							{playing === 'save' ? 'Loading…' : 'Save as playlist'}
						</button>
					</div>
					<p class="small muted hint">
						Play and Save as playlist take the tracks behind the credits shown here, from every
						release.
					</p>
					{#if groupBy === 'release'}
						<ul class="credit-list by-release" aria-label="Credits by release">
							{#each releaseGroups as g (g.key)}
								{@const c = g.first}
								<li>
									<a class="rel" href="/albums/{c.album_id}?edition={c.release_id}">
										<span class="thumb">
											<Cover id={c.cover_image_id} title={c.release_title} size={64} />
										</span>
										<span class="txt">
											<span class="t">{c.release_title}</span>
											<span class="small muted">
												{c.artist_credit ?? ''}{c.year ? ` · ${c.year}` : ''}
											</span>
										</span>
									</a>
									<span class="small what">
										{g.items.map((x) => `${roleName(x)} (${shortTracks(x)})`).join(' · ')}
									</span>
								</li>
							{:else}
								<li class="muted">No credits match these filters.</li>
							{/each}
						</ul>
					{:else}
						{#each creditGroups as g, gi (g.key)}
							<section class="role-group" aria-labelledby="role-{gi}">
								<div class="role-head">
									<h2 id="role-{gi}">
										{g.name} <span class="muted count">— {groupCounts(g.items)}</span>
									</h2>
									<button
										class="btn small"
										disabled={!!playing}
										onclick={() => playCredits(g.key, g.key)}
										aria-label="Play all {g.name} credits"
									>
										<Icon name="playSolid" size={13} /> Play
									</button>
								</div>
								<ul class="credit-list">
									{#each g.items as c (c.credit_id)}
										<li>
											<a class="rel" href="/albums/{c.album_id}?edition={c.release_id}">
												<span class="thumb">
													<Cover id={c.cover_image_id} title={c.release_title} size={64} />
												</span>
												<span class="txt">
													<span class="t">{c.release_title}</span>
													<span class="small muted">
														{c.artist_credit ?? ''}{c.year ? ` · ${c.year}` : ''}
													</span>
												</span>
											</a>
											<span class="small muted what">
												{creditTracks(c)}{c.credited_as ? ` · as ${c.credited_as}` : ''}{c
													.attributes.length
													? ` · ${c.attributes.join(', ')}`
													: ''}
											</span>
										</li>
									{/each}
								</ul>
							</section>
						{:else}
							<p class="muted">No credits match these filters.</p>
						{/each}
					{/if}
				{/if}
			{:else if tab === 'writing'}
				{#if works === null}
					<p class="muted">Loading…</p>
				{:else if !works.length}
					<p class="muted">No written works in the library.</p>
				{:else}
					<ul class="works">
						{#each works as w (w.work_id)}
							{@const detail = openWorks[w.work_id]}
							<li class="work">
								<div class="work-row">
									<div>
										<a class="link strong" href="/works/{w.work_id}">{w.title}</a>
										<div class="small muted">
											{w.roles.join(', ')} · {w.recordings_in_library}
											{plural(w.recordings_in_library, 'recording')} in the library
										</div>
									</div>
									{#if w.recordings_in_library}
										<button
											class="btn ghost small"
											aria-expanded={!!detail}
											aria-controls="work-{w.work_id}"
											onclick={() => toggleWork(w)}
										>
											{detail ? 'Hide recordings' : 'Show recordings'}
										</button>
									{/if}
								</div>
								{#if detail === 'loading'}
									<p class="small muted">Loading…</p>
								{:else if detail}
									<ol class="recs" id="work-{w.work_id}">
										{#each detail.tracks as t, i (t.track_id)}
											<li>
												<button
													class="btn ghost small"
													disabled={!t.file_id}
													onclick={() =>
														player.playOrToggle(detail.tracks, i, {
															label: w.title,
															href: `/works/${w.work_id}`
														})}
													aria-label="Play {t.title}"
												>
													<Icon name="playSolid" size={13} />
												</button>
												<a class="link" href="/releases/{t.release_id}#track-{t.track_id}">
													{t.title}
												</a>
												<span class="small muted">{t.artist_credit ?? ''}</span>
												<span class="small faint tabular">{duration(t.length_ms)}</span>
											</li>
										{/each}
									</ol>
								{/if}
							</li>
						{/each}
					</ul>
				{/if}
			{/if}
		</div>

		{#if about.collaborators.length}
			<section class="section" aria-labelledby="h-collab">
				<h2 id="h-collab">Collaborators</h2>
				<ul class="collab">
					{#each about.collaborators as c (c.artist_id)}
						<li>
							<a class="link strong" href="/artists/{c.artist_id}">{c.name}</a>
							<span class="small muted">{count(c.shared, 'shared release')}</span>
						</li>
					{/each}
				</ul>
			</section>
		{/if}

		{#if listeners.length}
			<section class="section" aria-labelledby="h-listeners">
				<h2 id="h-listeners">Listener data</h2>
				<ListenerStats stats={listeners} />
			</section>
		{/if}

		{#if about.genres.length || about.tags.length}
			<section class="section" aria-labelledby="h-genres">
				<h2 id="h-genres">Genres &amp; tags</h2>
				<WeightedTags genres={about.genres} tags={about.tags} />
			</section>
		{/if}

		{#if about.links.length}
			<section class="section" aria-labelledby="h-links">
				<h2 id="h-links">Links</h2>
				<ExternalLinks links={about.links} />
			</section>
		{/if}
		{#if !about.fetched_at && artist.mbid}
			<p class="small faint">Details from MusicBrainz and Wikipedia are on their way.</p>
		{/if}
	{:else}
		<PageLoading label="Loading the artist" person />
	{/if}
</div>

{#if artist}
	<Sheet bind:open={mergeOpen} label="Same person as…">
		<div class="merge">
			<p class="small muted">
				“{artist.name}” is known only from file tags. Pick the artist it really is: its albums and
				credits move there, and later scans of this name land there too. There’s no undo.
			</p>
			<label class="field">
				<span class="small">Find the artist</span>
				<input
					class="input"
					type="search"
					bind:value={mergeQuery}
					oninput={() => void findMerge()}
					autocomplete="off"
				/>
			</label>
			{#if mergeHits.length}
				<ul class="picks" aria-label="Artists">
					{#each mergeHits as h (h.id)}
						<li>
							<button
								class="pick"
								aria-pressed={mergeInto?.id === h.id}
								onclick={() => (mergeInto = h)}
							>
								<span class="pick-name">{h.name}</span>
								{#if h.subtitle}<span class="small muted">{h.subtitle}</span>{/if}
							</button>
						</li>
					{/each}
				</ul>
			{:else if mergeQuery.trim()}
				<p class="small muted">No other artist by that name.</p>
			{/if}
			{#if mergeError}<p class="error" role="alert">{mergeError}</p>{/if}
			<div class="merge-actions">
				<button class="btn ghost" onclick={() => (mergeOpen = false)}>Cancel</button>
				<button class="btn primary" disabled={!mergeInto || mergeBusy} onclick={() => void merge()}>
					{mergeInto ? `Make it part of ${mergeInto.name}` : 'Pick an artist'}
				</button>
			</div>
		</div>
	</Sheet>
{/if}

<style>
	.head {
		display: flex;
		align-items: flex-end;
		gap: 2rem;
	}
	.pic {
		width: 220px;
		flex-shrink: 0;
		margin: 0;
	}
	/* The house duotone, printed through a fine halftone screen. */
	/* People are round: the portrait is a disc, the halftone screen with it. */
	.screen {
		position: relative;
		display: block;
		overflow: hidden;
		border-radius: 50%;
		box-shadow: var(--shadow-sleeve);
	}
	.screen::after {
		content: '';
		position: absolute;
		inset: 0;
		background: radial-gradient(circle, rgba(13, 12, 14, 0.45) 0.8px, transparent 1.15px) 0 0 / 4px
			4px;
		pointer-events: none;
	}
	.photo {
		display: block;
		width: 100%;
		height: auto;
		aspect-ratio: 1;
		object-fit: cover;
		border-radius: 50%;
		background: var(--bg-sunken);
		filter: var(--duotone);
	}
	.attr {
		margin-top: 0.4rem;
		font-size: 0.75rem;
		line-height: 1.35;
		overflow-wrap: anywhere;
	}
	h1 {
		font-size: clamp(2.25rem, 5vw, 4.75rem);
		line-height: 1.02;
		letter-spacing: -0.015em;
	}
	.info p {
		margin: 0.4rem 0 0;
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-top: 1rem;
	}
	/* Phones: Play, Shuffle and ⋯; Add to playlist is in ⋯, never a bare icon. */
	@media (max-width: 760px) {
		.actions .hero-extra {
			display: none;
		}
		.actions .btn {
			min-height: 44px;
		}
	}
	.bio {
		margin-top: 1.5rem;
	}
	.members {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
	}
	.member {
		display: grid;
		gap: 0.15rem;
		padding: 0.7rem 1rem;
		min-width: 180px;
	}
	.sub {
		font-size: 1rem;
		margin: 1.25rem 0 0.75rem;
	}
	.strong {
		font-weight: 650;
	}
	.tabs {
		display: flex;
		gap: 0.25rem;
		margin-top: 2.25rem;
		border-bottom: 1px solid var(--border);
		overflow-x: auto;
	}
	.tab {
		border: 0;
		background: none;
		padding: 0.6rem 1rem;
		font-weight: 650;
		color: var(--fg-muted);
		border-bottom: 2px solid transparent;
		margin-bottom: -1px;
		cursor: pointer;
	}
	.tab[aria-selected='true'] {
		color: var(--fg);
		border-bottom-color: var(--fg);
	}
	.tab:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.panel {
		padding-top: 1.25rem;
	}
	.panel:focus {
		outline: none;
	}
	.toggle {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		font-weight: 600;
		margin-bottom: 0.5rem;
		cursor: pointer;
	}
	.toggle input {
		accent-color: var(--fg);
		width: 1rem;
		height: 1rem;
	}
	.group {
		margin-top: 1.5rem;
	}
	.group h2 {
		margin-bottom: 0.9rem;
	}
	.elsewhere {
		display: grid;
		gap: 0.4rem;
		color: var(--fg-faint);
		opacity: 0.75;
	}
	.elsewhere .t {
		font-weight: 650;
	}
	.elsewhere:hover .t {
		text-decoration: underline;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
		align-items: end;
		margin-bottom: 1rem;
	}
	.filters select {
		width: auto;
		min-width: 10rem;
	}
	.role-group {
		margin-top: 1.5rem;
	}
	.role-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.6rem;
	}
	.role-head h2 {
		font-size: 1.1rem;
	}
	.count {
		font-weight: 500;
		font-size: 0.9rem;
	}
	.credit-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}
	.credit-list li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.35rem 0.5rem;
		border-radius: var(--radius-sm);
	}
	.credit-list li:hover {
		background: var(--bg-hover);
	}
	.rel {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-width: 0;
	}
	.thumb {
		width: 44px;
		flex-shrink: 0;
	}
	.txt {
		display: grid;
		min-width: 0;
	}
	.t {
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.rel:hover .t {
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
	}
	.what {
		max-width: 50%;
		text-align: right;
		color: var(--fg-muted);
	}
	.by-release {
		margin-top: 1.5rem;
	}
	.hint {
		max-width: 40rem;
		margin: 0.25rem 0 0;
	}
	.works {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
	.work {
		padding: 0.6rem 0.25rem;
		border-bottom: 1px solid var(--border);
	}
	.work-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
	}
	.recs {
		list-style: none;
		margin: 0.5rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
	}
	.recs li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.collab {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.5rem;
	}
	.collab li {
		display: grid;
	}
	@media (max-width: 760px) {
		.pic {
			width: 168px;
		}
		/* The photo credit may run past the photo rather than break the licence. */
		.attr {
			width: max-content;
			max-width: calc(100vw - 2rem);
		}
		.head {
			flex-direction: column;
			gap: 1rem;
			align-items: start;
		}
		.credit-list li {
			flex-direction: column;
			align-items: start;
			gap: 0.2rem;
		}
		.what {
			text-align: left;
			padding-left: calc(44px + 0.75rem);
		}
	}
	.merge {
		display: grid;
		gap: 0.9rem;
	}
	.merge p {
		margin: 0;
	}
	.field {
		display: grid;
		gap: 0.35rem;
	}
	.picks {
		list-style: none;
		margin: 0;
		padding: 0;
		border-top: 1px solid var(--border);
		max-height: 18rem;
		overflow-y: auto;
	}
	.picks li {
		border-bottom: 1px solid var(--border);
	}
	/* The chosen artist: lifted ink and a paper-white edge, as a selected row. */
	.pick {
		display: grid;
		gap: 0.1rem;
		width: 100%;
		padding: 0.55rem 0.6rem;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}
	.pick:hover {
		background: var(--bg-hover);
	}
	.pick[aria-pressed='true'] {
		background: var(--bg-elev);
		box-shadow: inset 2px 0 0 var(--fg);
	}
	.pick:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.pick-name {
		font-weight: 600;
	}
	.merge-actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
	}
</style>
