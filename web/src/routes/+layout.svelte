<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { setUnauthorizedHandler } from '#lib/api/client.js';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import JobProgress from '#lib/components/JobProgress.svelte';
	import NowPlaying from '#lib/components/NowPlaying.svelte';
	import SearchBox from '#lib/components/SearchBox.svelte';
	import UpdateBanner from '#lib/components/UpdateBanner.svelte';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { theme } from '#lib/stores/theme.svelte.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	let loadError = $state<string | null>(null);

	const PUBLIC = ['/login', '/setup'];
	const isPublic = $derived(PUBLIC.includes(page.url.pathname));

	// `mobile`: only in the bottom tab bar (the sidebar has the search box instead).
	const nav: { href: string; label: string; icon: IconName; admin?: boolean; mobile?: boolean }[] =
		[
			{ href: '/', label: 'Home', icon: 'home' },
			{ href: '/search', label: 'Search', icon: 'search', mobile: true },
			{ href: '/albums', label: 'Albums', icon: 'album' },
			{ href: '/artists', label: 'Artists', icon: 'artist' },
			{ href: '/tracks', label: 'Tracks', icon: 'tracks' },
			{ href: '/settings', label: 'Settings', icon: 'settings' },
			{ href: '/review', label: 'Review', icon: 'review', admin: true },
			{ href: '/admin', label: 'Admin', icon: 'admin', admin: true }
		];
	const visibleNav = $derived(nav.filter((n) => (!n.admin || session.isAdmin) && !n.mobile));

	function active(href: string) {
		const p = page.url.pathname;
		return href === '/' ? p === '/' : p === href || p.startsWith(href + '/');
	}

	onMount(() => {
		theme.init();
		setUnauthorizedHandler(() => {
			player.stop();
			session.setMe(null);
			live.stop();
			void goto('/login');
		});
		session.load().catch((e: unknown) => (loadError = e instanceof Error ? e.message : String(e)));
		return () => live.stop();
	});

	// Route guard: setup first, then sign-in, then the app.
	$effect(() => {
		if (!session.loaded) return;
		const path = page.url.pathname;
		if (session.status?.setup_required) {
			if (path !== '/setup') void goto('/setup', { replace: true });
		} else if (!session.me) {
			live.stop();
			player.stop();
			if (path !== '/login') void goto('/login', { replace: true });
		} else {
			live.start();
			if (isPublic) void goto('/', { replace: true });
		}
	});
</script>

<svelte:head>
	<title>Auxiox</title>
</svelte:head>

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
	     muted violet grey and a pale highlight (paper on the light theme). Never the spot
	     violet itself, which marks only what is playing. -->
	<svg class="filters" aria-hidden="true" focusable="false">
		<filter id="duotone" color-interpolation-filters="sRGB">
			<feColorMatrix
				type="matrix"
				values="0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0 0 0 1 0"
			/>
			<feComponentTransfer>
				<feFuncR type="table" tableValues="0.051 0.18 0.561 0.937" />
				<feFuncG type="table" tableValues="0.047 0.075 0.416 0.902" />
				<feFuncB type="table" tableValues="0.055 0.259 0.659 0.969" />
			</feComponentTransfer>
		</filter>
		<filter id="duotone-paper" color-interpolation-filters="sRGB">
			<feColorMatrix
				type="matrix"
				values="0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0.2126 0.7152 0.0722 0 0  0 0 0 1 0"
			/>
			<feComponentTransfer>
				<feFuncR type="table" tableValues="0.102 0.231 0.659 0.965" />
				<feFuncG type="table" tableValues="0.102 0.094 0.549 0.957" />
				<feFuncB type="table" tableValues="0.102 0.337 0.753 0.969" />
			</feComponentTransfer>
		</filter>
	</svg>
	<div class="shell" class:with-player={!!player.current}>
		<aside class="sidebar">
			<a class="brand" href="/" aria-label="Auxiox home">
				<span class="mark" aria-hidden="true"></span>
				<span>Auxiox</span>
			</a>
			<div class="find"><SearchBox /></div>
			<nav>
				{#each visibleNav as n (n.href)}
					<a
						href={n.href}
						class:active={active(n.href)}
						aria-current={active(n.href) ? 'page' : undefined}
					>
						<Icon name={n.icon} />
						<span>{n.label}</span>
					</a>
				{/each}
			</nav>
			<div class="jobs"><JobProgress /></div>
			<div class="who">
				<span class="small muted" title={session.me.username}>{session.me.display_name}</span>
				<span
					class="dot"
					class:off={!live.connected}
					role="status"
					title={live.connected ? 'Connected to the server' : 'Reconnecting to the server…'}
				>
					<span class="sr-only">
						{live.connected ? 'Connected to the server' : 'Reconnecting to the server…'}
					</span>
				</span>
			</div>
		</aside>

		<main class="content">
			{@render children()}
		</main>
		<NowPlaying />

		<nav class="tabbar">
			{#each nav.filter((n) => !n.admin) as n (n.href)}
				<a
					href={n.href}
					class:active={active(n.href) ||
						(n.href === '/settings' && (active('/admin') || active('/review')))}
					aria-current={active(n.href) ? 'page' : undefined}
				>
					<Icon name={n.icon} size={22} />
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
	.sidebar {
		position: fixed;
		inset: 0 auto 0 0;
		width: var(--sidebar);
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: 1.25rem 0.75rem 0.75rem;
		background: var(--rail);
		border-right: 1px solid var(--rule);
		z-index: 10;
	}
	.with-player .sidebar {
		bottom: var(--player);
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
		background: var(--accent);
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
		color: var(--fg);
		font-weight: 700;
	}
	.jobs {
		margin-top: auto;
		padding: 0 0.6rem;
	}
	.who {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.75rem 0.6rem 0.25rem;
		border-top: 1px solid var(--rule);
	}
	.who span:first-child {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.dot {
		flex: none;
		width: 8px;
		height: 8px;
		background: var(--fg-faint);
	}
	.dot.off {
		background: var(--warn);
	}
	.find {
		padding: 0 0.1rem 0.75rem;
	}
	.content {
		margin-left: var(--sidebar);
		min-height: 100vh;
	}
	.with-player .content {
		padding-bottom: var(--player);
	}
	.tabbar {
		display: none;
	}

	@media (max-width: 760px) {
		.sidebar {
			display: none;
		}
		.content {
			margin-left: 0;
			padding-bottom: calc(var(--tabbar) + env(safe-area-inset-bottom));
		}
		.with-player .content {
			padding-bottom: calc(var(--tabbar) + var(--player) + env(safe-area-inset-bottom));
		}
		.tabbar {
			position: fixed;
			inset: auto 0 0 0;
			display: flex;
			justify-content: space-around;
			height: calc(var(--tabbar) + env(safe-area-inset-bottom));
			padding-bottom: env(safe-area-inset-bottom);
			background: var(--rail);
			border-top: 1px solid var(--rule);
			z-index: 20;
		}
		.tabbar a {
			flex: 1;
			display: grid;
			place-items: center;
			align-content: center;
			gap: 3px;
			font-size: 0.68rem;
			font-weight: 500;
			color: var(--fg-faint);
		}
		.tabbar a.active {
			color: var(--fg);
			font-weight: 700;
		}
	}
</style>
