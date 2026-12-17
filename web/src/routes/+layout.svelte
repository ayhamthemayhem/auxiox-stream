<script lang="ts">
	import '../app.css';
	import { onMount, untrack } from 'svelte';
	import { slide } from 'svelte/transition';
	import { ms } from '#lib/motion.js';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, setUnauthorizedHandler } from '#lib/api/client.js';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import JobProgress from '#lib/components/JobProgress.svelte';
	import NewPlaylist from '#lib/components/NewPlaylist.svelte';
	import NowPlaying from '#lib/components/NowPlaying.svelte';
	import PlaylistPicker from '#lib/components/PlaylistPicker.svelte';
	import SearchBox from '#lib/components/SearchBox.svelte';
	import Toast from '#lib/components/Toast.svelte';
	import ConfirmSheet from '#lib/components/ConfirmSheet.svelte';
	import Sheet from '#lib/components/Sheet.svelte';
	import ShortcutList from '#lib/components/ShortcutList.svelte';
	import UpdateBanner from '#lib/components/UpdateBanner.svelte';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { playlists } from '#lib/stores/playlists.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { title } from '#lib/stores/title.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import { panels } from '#lib/stores/panels.svelte.js';
	import { theme } from '#lib/stores/theme.svelte.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	let loadError = $state<string | null>(null);

	const PUBLIC = ['/login', '/setup'];
	const isPublic = $derived(PUBLIC.includes(page.url.pathname));

	type NavItem = { href: string; label: string; icon: IconName };

	/** Listening, in the sidebar. Settings and the admin pages live in the listener's block. */
	const LIBRARY: NavItem[] = [
		{ href: '/albums', label: 'Albums', icon: 'album' },
		{ href: '/artists', label: 'Artists', icon: 'artist' },
		{ href: '/tracks', label: 'Tracks', icon: 'tracks' },
		{ href: '/playlists', label: 'Playlists', icon: 'playlist' }
	];
	const nav: NavItem[] = [{ href: '/', label: 'Home', icon: 'home' }, ...LIBRARY];

	let makingPlaylist = $state(false);

	function active(href: string) {
		const p = page.url.pathname;
		return href === '/' ? p === '/' : p === href || p.startsWith(href + '/');
	}

	/** "page" on the section's own page; "true" on a page inside it (an album under Albums). */
	function current(href: string): 'page' | 'true' | undefined {
		if (page.url.pathname === href) return 'page';
		return active(href) ? 'true' : undefined;
	}

	// The phone's Library tab returns to the section last open there.
	let lastLibrary = $state('/albums');
	const inLibrary = $derived(LIBRARY.some((n) => active(n.href)));
	$effect(() => {
		const hit = LIBRARY.find((n) => active(n.href));
		if (hit) lastLibrary = hit.href;
	});
	/** Library index pages carry the section tabs on phones; detail pages have their back link. */
	const libraryIndex = $derived(LIBRARY.some((n) => page.url.pathname === n.href));
	const inYou = $derived(active('/settings') || active('/admin') || active('/review'));

	/** The bottom tabs on phones: four thumb-sized destinations. */
	const tabs = $derived<(NavItem & { on: boolean })[]>([
		{ href: '/', label: 'Home', icon: 'home', on: active('/') },
		{ href: '/search', label: 'Search', icon: 'search', on: active('/search') },
		{ href: lastLibrary, label: 'Library', icon: 'album', on: inLibrary },
		{ href: '/settings', label: 'You', icon: 'settings', on: inYou }
	]);

	const playingFrom = $derived(player.context?.href ?? null);

	// Admins see how many albums wait for review on the Review button.
	let toReview = $state(0);
	$effect(() => {
		void live.libraryVersion;
		if (!session.isAdmin) return;
		call(api.GET('/api/v1/review/progress'))
			.then((p) => (toReview = p.review))
			.catch(() => {});
	});

	// Lost the server: say so in words after a few seconds (a reload's reconnect is quicker).
	let offline = $state(false);
	$effect(() => {
		if (live.connected || !session.me) {
			offline = false;
			return;
		}
		const t = setTimeout(() => (offline = true), 4000);
		return () => clearTimeout(t);
	});

	/** The tab names what plays while it plays, else the page. */
	const docTitle = $derived.by(() => {
		const t = player.current;
		if (t && player.playing) return `▶ ${t.title}${t.artist_credit ? ` · ${t.artist_credit}` : ''}`;
		return title.page ? `${title.page} · Auxiox` : 'Auxiox';
	});

	onMount(() => {
		theme.init();
		setUnauthorizedHandler(() => {
			player.stop();
			playlists.clear();
			session.setMe(null);
			live.stop();
			void goto('/login');
		});
		session.load().catch((e: unknown) => (loadError = e instanceof Error ? e.message : String(e)));
		return () => live.stop();
	});

	/** Moves focus to a landmark (skip links); SvelteKit's hash navigation only scrolls. */
	function skipTo(e: MouseEvent, id: string) {
		const target = document.getElementById(id);
		if (!target) return;
		e.preventDefault();
		target.focus();
	}

	/** Focuses search: the sidebar box on wide screens, the search page on phones. */
	async function focusSearch() {
		const box = document.querySelector<HTMLInputElement>('.sidebar input[type="search"]');
		if (box && box.offsetParent !== null && page.url.pathname !== '/search') return box.focus();
		if (page.url.pathname !== '/search') await goto('/search');
		document.getElementById('search-page-input')?.focus();
	}

	let showKeys = $state(false);

	/**
	 * Keyboard control everywhere except while typing: Space plays and pauses, ← and → seek
	 * ten seconds, Shift+← and Shift+→ change track, + and − change the volume, M mutes,
	 * S shuffles, R repeats, Q and C open the queue and the credits, Z undoes, / searches,
	 * ? lists them all (lib/shortcuts.ts; also in Settings).
	 */
	function onKey(e: KeyboardEvent) {
		if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || !session.me) return;
		const el = e.target instanceof HTMLElement ? e.target : null;
		if (el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName))) return;
		// Controls that use these keys themselves keep them.
		const own = el?.closest(
			'button, a, [role="tablist"], [role="radiogroup"], [role="menu"], dialog'
		);
		if (e.key === '/') {
			e.preventDefault();
			void focusSearch();
			return;
		}
		if (e.key === '?') {
			e.preventDefault();
			showKeys = true;
			return;
		}
		// Z takes back what the message along the bottom offers to undo.
		if ((e.key === 'z' || e.key === 'Z') && toast.current?.action) {
			e.preventDefault();
			toast.run();
			return;
		}
		if (!player.current) return;
		if (e.key === ' ' && !own) {
			e.preventDefault();
			player.toggle();
		} else if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && !el?.closest('[role]')) {
			e.preventDefault();
			const forward = e.key === 'ArrowRight';
			if (e.shiftKey) {
				if (forward) player.next();
				else player.prev();
			} else player.seek(player.position + (forward ? 10 : -10));
		} else if (e.key === 'm' || e.key === 'M') {
			player.toggleMute();
		} else if (e.key === '+' || e.key === '=' || e.key === '-' || e.key === '_') {
			e.preventDefault();
			const step = e.key === '-' || e.key === '_' ? -0.1 : 0.1;
			player.setVolume(Math.round(((player.muted ? 0 : player.volume) + step) * 10) / 10);
		} else if (e.key === 's' || e.key === 'S') {
			player.toggleShuffle();
			toast.show(player.shuffleOn ? 'Shuffle on.' : 'Shuffle off.');
		} else if (e.key === 'r' || e.key === 'R') {
			player.cycleRepeat();
			toast.show(
				player.repeat === 'one'
					? 'Repeating this track.'
					: player.repeat === 'all'
						? 'Repeating the queue.'
						: 'Repeat off.'
			);
		} else if (e.key === 'q' || e.key === 'Q') {
			panels.credits = false;
			panels.queue = !panels.queue;
		} else if (e.key === 'c' || e.key === 'C') {
			panels.queue = false;
			panels.credits = !panels.credits;
		}
	}

	// Route guard: setup first, then sign-in, then the app. The stores it starts and stops
	// read their own state, so they run untracked: only the session and the path re-run it.
	$effect(() => {
		if (!session.loaded) return;
		const path = page.url.pathname;
		if (session.status?.setup_required) {
			if (path !== '/setup') void goto('/setup', { replace: true });
		} else if (!session.me) {
			untrack(() => {
				live.stop();
				player.stop();
				playlists.clear();
			});
			if (path !== '/login') void goto('/login', { replace: true });
		} else {
			untrack(() => {
				live.start();
				void playlists.ensure();
			});
			if (isPublic) void goto('/', { replace: true });
		}
	});
</script>

<svelte:head>
	<title>{docTitle}</title>
</svelte:head>

<svelte:window onkeydown={onKey} />

{#if loadError}
	<main class="center">
		<div class="card">
			<h2>Cannot reach the Auxiox server</h2>
			<p class="muted">{loadError}</p>
			<button class="btn" onclick={() => location.reload()}>Try again</button>
		</div>
	</main>
{:else if !session.loaded}
	<main class="center"><span class="muted">Loading…</span></main>
{:else if isPublic}
	{@render children()}
{:else if !session.me}
	<!-- Signed out on a protected page: the guard is redirecting. -->
	<main class="center"><span class="muted">Loading…</span></main>
{:else}
	<!-- The house duotone for people's photos: luminance mapped onto ink, a dark violet ink, a
	     violet-tinged grey and a pale highlight (paper on the light theme). Never the spot
	     violet itself, which marks only what is playing; the middle stays grey enough that a
	     portrait never reads as a violet field beside the violet Play. -->
	<svg class="filters" aria-hidden="true" focusable="false">
		<filter id="duotone" color-interpolation-filters="sRGB">
			<feColorMatrix
				type="matrix"
				values="0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0 0 0 1 0"
			/>
			<feComponentTransfer>
				<feFuncR type="table" tableValues="0.051 0.14 0.5 0.937" />
				<feFuncG type="table" tableValues="0.047 0.1 0.455 0.902" />
				<feFuncB type="table" tableValues="0.055 0.18 0.55 0.969" />
			</feComponentTransfer>
		</filter>
		<filter id="duotone-paper" color-interpolation-filters="sRGB">
			<feColorMatrix
				type="matrix"
				values="0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0 0 0 1 0"
			/>
			<feComponentTransfer>
				<feFuncR type="table" tableValues="0.102 0.18 0.6 0.965" />
				<feFuncG type="table" tableValues="0.102 0.125 0.565 0.957" />
				<feFuncB type="table" tableValues="0.102 0.23 0.65 0.969" />
			</feComponentTransfer>
		</filter>
	</svg>
	<a class="skip" href="#main" onclick={(e) => skipTo(e, 'main')}>Skip to content</a>
	{#if player.current}
		<a class="skip" href="#player" onclick={(e) => skipTo(e, 'player')}>Skip to the player</a>
	{/if}
	<div class="shell" class:with-player={!!player.current}>
		<!-- Under the phone's status bar: the page scrolls beneath frosted ink, never under
		     the clock. No height where there is no notch. -->
		<div class="notch" aria-hidden="true"></div>
		<aside class="sidebar">
			<a class="brand" href="/" aria-label="Auxiox home">
				<span class="mark" aria-hidden="true"></span>
				<span>Auxiox</span>
			</a>
			<!-- The search page has its own box: the rail keeps the slot and marks where you are,
			     so the nav below never moves. -->
			<div class="find">
				{#if page.url.pathname === '/search'}
					<a class="here" href="/search" aria-current="page">
						<Icon name="search" size={16} /> Search
					</a>
				{:else}<SearchBox />{/if}
			</div>
			<nav aria-label="Library">
				{#each nav as n (n.href)}
					<a href={n.href} class:active={active(n.href)} aria-current={current(n.href)}>
						<Icon name={n.icon} />
						<span>{n.label}</span>
					</a>
				{/each}
			</nav>
			<!-- A labelled list, not a heading: it would come before every page's h1. -->
			<nav class="lists" aria-labelledby="lists-head">
				<div class="lists-head">
					<span id="lists-head" class="small">Your playlists</span>
					<button
						class="add"
						onclick={() => (makingPlaylist = true)}
						aria-label="New playlist"
						title="New playlist"
					>
						<Icon name="plus" size={16} />
					</button>
				</div>
				{#if playlists.list.length}
					<ul>
						{#each playlists.list as pl (pl.id)}
							{@const href = `/playlists/${pl.id}`}
							<li>
								<a
									{href}
									class:active={page.url.pathname === href}
									aria-current={page.url.pathname === href ? 'page' : undefined}
									class:playing={playingFrom === href}
								>
									<span class="pl-name">{pl.name}</span>
									{#if playingFrom === href}
										<span class="sr-only">(playing)</span>
										<span class="on" aria-hidden="true"></span>
									{:else if !pl.is_owner}
										<span class="by faint" title="Shared by {pl.owner.display_name}">
											<Icon name="users" size={13} />
										</span>
									{/if}
								</a>
							</li>
						{/each}
					</ul>
				{:else if playlists.loaded}
					<p class="small faint none">Make one with + or from any track’s ⋯ menu.</p>
				{/if}
			</nav>
			<div class="jobs"><JobProgress /></div>
			{#if session.isAdmin}
				<nav class="tools" aria-label="Server">
					<a
						href="/review"
						class:active={active('/review')}
						aria-current={current('/review')}
						aria-label={toReview ? `Review matches: ${toReview} waiting` : undefined}
					>
						<Icon name="review" size={18} />
						<span>Review matches</span>
						{#if toReview}<span class="count tabular" aria-hidden="true">{toReview}</span>{/if}
					</a>
					<a href="/admin" class:active={active('/admin')} aria-current={current('/admin')}>
						<Icon name="admin" size={18} />
						<span>Administration</span>
					</a>
				</nav>
			{/if}
			<div class="who">
				<a
					class="me"
					href="/settings"
					class:active={active('/settings')}
					aria-current={current('/settings')}
					aria-label="Settings, signed in as {session.me.display_name}"
					title="Settings for {session.me.username}"
				>
					<Icon name="settings" size={18} />
					<span class="me-name">{session.me.display_name}</span>
				</a>
				<!-- Only a lost connection is news: a square while it reconnects, then the banner in
				     words above the page after a few seconds. -->
				<span class="link-state" role="status">
					{#if !live.connected}
						<span class="dot off" title="Reconnecting to the server…"></span>
						<span class="sr-only">Reconnecting to the server…</span>
					{/if}
				</span>
			</div>
		</aside>

		<main class="content" id="main" tabindex="-1">
			{#if offline}
				<p class="offline small" role="status" transition:slide={{ duration: ms(220) }}>
					Can’t reach the server. Trying again… What is playing keeps playing.
				</p>
			{/if}
			{#if libraryIndex}
				<nav class="libtabs" aria-label="Library sections">
					{#each LIBRARY as n (n.href)}
						<a href={n.href} class:active={active(n.href)} aria-current={current(n.href)}>
							{n.label}
						</a>
					{/each}
				</nav>
			{/if}
			{@render children()}
		</main>
		<NowPlaying />
		<Toast />
		<PlaylistPicker />
		<ConfirmSheet />
		<Sheet bind:open={showKeys} label="Keyboard shortcuts">
			<p class="small muted keys-note">They work anywhere except while you’re typing in a field.</p>
			<ShortcutList />
		</Sheet>
		<NewPlaylist bind:open={makingPlaylist} />

		<nav class="tabbar" aria-label="Sections">
			{#each tabs as n (n.label)}
				<a
					href={n.href}
					class:active={n.on}
					aria-current={n.on ? (page.url.pathname === n.href ? 'page' : 'true') : undefined}
				>
					<span class="pill"><Icon name={n.icon} size={22} /></span>
					<span>{n.label}</span>
				</a>
			{/each}
		</nav>
	</div>
	<UpdateBanner />
{/if}

<style>
	.center {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 1rem;
	}
	.filters {
		position: absolute;
		width: 0;
		height: 0;
		overflow: hidden;
	}
	.shell {
		min-height: 100vh;
	}
	/* Skip links: hidden until a keyboard reaches them, then printed in paper stock. */
	.skip {
		position: fixed;
		top: 0.5rem;
		left: 0.5rem;
		z-index: 50;
		padding: 0.6rem 1rem;
		border-radius: var(--r-md);
		background: var(--primary-bg);
		color: var(--primary-fg);
		font-weight: 700;
		transform: translateY(-200%);
	}
	.skip:focus {
		transform: translateY(var(--safe-top));
	}
	.notch {
		position: fixed;
		inset: 0 0 auto;
		z-index: 25;
		height: var(--safe-top);
		background: var(--glass-bar);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		pointer-events: none;
	}
	.content:focus {
		outline: none;
	}
	.offline {
		margin: 0;
		padding: 0.5rem 2.5rem;
		background: var(--bg-lift);
		border-bottom: 1px solid var(--border);
		color: var(--fg);
	}
	.offline::before {
		content: '';
		display: inline-block;
		width: 8px;
		height: 8px;
		margin-right: 0.6rem;
		border-radius: 50%;
		background: var(--warn);
	}
	.sidebar {
		position: fixed;
		inset: 0 auto 0 0;
		width: calc(var(--sidebar) + var(--safe-left));
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: calc(1.25rem + var(--safe-top)) 0.75rem 0.75rem calc(0.75rem + var(--safe-left));
		background: var(--rail);
		border-right: 1px solid var(--rule);
		z-index: 10;
	}
	/* The player floats over the rail's foot: the rail's own things end above it. */
	.with-player .sidebar {
		padding-bottom: calc(var(--player) + var(--float-gap) * 2 + 0.5rem);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.65rem;
		font-weight: 700;
		font-size: 1.2rem;
		letter-spacing: -0.02em;
		padding: 0.1rem 0.6rem 1rem;
	}
	/* The Auxiox mark: the light that is on. */
	.mark {
		width: 14px;
		height: 14px;
		border-radius: 4px;
		background: var(--accent);
		box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.25);
	}
	.sidebar nav {
		display: grid;
		gap: 2px;
	}
	.sidebar nav a {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-height: 38px;
		padding: 0 0.7rem;
		border-radius: var(--r-sm);
		font-weight: 500;
		color: var(--fg-muted);
		transition:
			background-color 0.15s,
			color 0.15s;
	}
	.sidebar nav a:hover {
		background: var(--bg-hover);
		color: var(--fg);
	}
	.sidebar nav a.active {
		background: var(--bg-lift);
		box-shadow: var(--sheen);
		color: var(--fg);
		font-weight: 700;
	}
	.jobs {
		margin-top: auto;
		padding: 0 0.6rem;
	}
	/* The listener's playlists: a quiet list that scrolls on its own. */
	.lists {
		display: flex;
		flex-direction: column;
		min-height: 0;
		flex: 0 1 auto;
		margin-top: 0.9rem;
		padding-top: 0.75rem;
		border-top: 1px solid var(--rule);
	}
	.lists-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0 0.2rem 0.35rem 0.7rem;
	}
	.lists-head span {
		font-size: 0.78rem;
		font-weight: 600;
		letter-spacing: 0.01em;
		color: var(--fg-muted);
	}
	.add {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
	}
	/* Review and Administration: the nav's rows, a step smaller, above who is signed in. */
	.sidebar .tools {
		padding-top: 0.4rem;
	}
	.sidebar .tools a {
		min-height: 34px;
		font-size: 0.9rem;
	}
	/* Albums waiting for review: a neutral count, not an alarm. */
	.count {
		margin-left: auto;
		min-width: 18px;
		padding: 0 5px;
		border-radius: var(--r-full);
		background: var(--fg);
		color: var(--bg);
		font-size: 0.75rem;
		font-weight: 700;
		line-height: 16px;
		text-align: center;
	}
	.add:hover {
		background: var(--bg-hover);
		color: var(--fg);
	}
	.lists ul {
		list-style: none;
		margin: 0;
		padding: 0;
		overflow-y: auto;
		min-height: 0;
		scrollbar-width: thin;
	}
	.lists li a {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 32px;
		padding: 0 0.7rem;
		border-radius: var(--r-sm);
		color: var(--fg-muted);
		font-size: 0.9rem;
	}
	.lists li a:hover {
		background: var(--bg-hover);
		color: var(--fg);
	}
	.lists li a.active {
		background: var(--bg-lift);
		color: var(--fg);
		font-weight: 600;
	}
	.lists li a.playing {
		color: var(--accent-ink);
	}
	.pl-name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by {
		display: grid;
	}
	/* What is playing comes from here: the light that is on. */
	.on {
		flex: none;
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--accent);
	}
	.none {
		margin: 0;
		padding: 0 0.7rem;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		padding: 0.6rem 0.2rem 0.1rem;
		border-top: 1px solid var(--rule);
	}
	.me {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-height: 34px;
		padding: 0 0.5rem;
		border-radius: var(--r-sm);
		color: var(--fg-muted);
		font-size: 0.9rem;
	}
	.me:hover {
		background: var(--bg-hover);
		color: var(--fg);
	}
	/* Where you are: the nav's one treatment, lifted and bold. */
	.me.active {
		background: var(--bg-lift);
		color: var(--fg);
		font-weight: 700;
	}
	.me-name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.link-state {
		display: inline-flex;
		align-items: center;
	}
	.dot {
		margin: 0 0.4rem;
		flex: none;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--warn);
	}
	.find {
		padding: 0 0.1rem 0.75rem;
	}
	.keys-note {
		margin: 0 0 1rem;
	}
	/* Same footprint as the box (40px, 1px border), lit like the current nav item. */
	.here {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 40px;
		padding: 0 0.6rem;
		border: 1px solid var(--bg-lift);
		border-radius: var(--r-md);
		background: var(--bg-lift);
		color: var(--fg);
		font-weight: 700;
	}
	.content {
		margin-left: calc(var(--sidebar) + var(--safe-left));
		min-height: 100vh;
		padding-top: var(--safe-top);
		padding-right: var(--safe-right);
	}
	.with-player .content {
		padding-bottom: calc(var(--player) + var(--float-gap) * 2);
	}
	/* What covers the bottom of the page (player, phone tab bar): sticky bars sit above it. */
	.shell {
		--chrome-bottom: 0px;
	}
	.shell.with-player {
		--chrome-bottom: calc(var(--player) + var(--float-gap) * 2);
	}
	.tabbar,
	.libtabs {
		display: none;
	}

	@media (max-width: 760px) {
		.sidebar {
			display: none;
		}
		.content {
			margin-left: 0;
			padding-right: 0;
			padding-bottom: calc(var(--tabbar) + var(--safe-bottom));
		}
		.with-player .content {
			padding-bottom: calc(
				var(--tabbar) + var(--player) + var(--float-gap) * 2 + var(--safe-bottom)
			);
		}
		.shell {
			--chrome-bottom: calc(var(--tabbar) + var(--safe-bottom));
		}
		.shell.with-player {
			--chrome-bottom: calc(
				var(--tabbar) + var(--player) + var(--float-gap) * 2 + var(--safe-bottom)
			);
		}
		/* The tabs: frosted ink along the bottom, the page scrolling on beneath them. */
		.tabbar {
			position: fixed;
			inset: auto 0 0 0;
			display: flex;
			justify-content: space-around;
			height: calc(var(--tabbar) + var(--safe-bottom));
			padding: 0 var(--safe-right) var(--safe-bottom) var(--safe-left);
			background: var(--glass-bar);
			-webkit-backdrop-filter: var(--frost);
			backdrop-filter: var(--frost);
			border-top: 1px solid var(--edge);
			z-index: 20;
		}
		.tabbar a {
			flex: 1;
			display: grid;
			place-items: center;
			align-content: center;
			gap: 2px;
			font-size: 0.75rem;
			font-weight: 500;
			color: var(--fg-muted);
		}
		/* The tab you are on: its icon sits in a soft lit pill. */
		.pill {
			display: grid;
			place-items: center;
			width: 52px;
			height: 28px;
			border-radius: var(--r-full);
			transition:
				background-color var(--t-quick),
				transform var(--t-open) var(--ease-out);
		}
		.tabbar a.active {
			color: var(--fg);
			font-weight: 700;
		}
		.tabbar a.active .pill {
			background: var(--bg-hover);
			box-shadow: var(--sheen);
		}
		.tabbar a:active .pill {
			transform: scale(0.92);
		}
		/* Library sections on phones: a row of tabs above the page. */
		/* Tabs, as on the artist page: a 2px paper-white underline over the hairline. */
		.libtabs {
			display: flex;
			gap: 0.25rem;
			overflow-x: auto;
			margin: 0.5rem 1rem 0;
			border-bottom: 1px solid var(--border);
			scrollbar-width: none;
		}
		.libtabs a {
			flex: none;
			display: grid;
			place-items: center;
			min-height: 44px;
			padding: 0 0.9rem;
			font-weight: 600;
			color: var(--fg-muted);
			border-bottom: 2px solid transparent;
			margin-bottom: -1px;
		}
		.libtabs a.active {
			color: var(--fg);
			border-bottom-color: var(--fg);
		}
	}
</style>
