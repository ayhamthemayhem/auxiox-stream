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
	<div class="shell">
		<aside class="sidebar">
			<a class="brand" href="/">
				<img src="/icon.svg" alt="" width="28" height="28" />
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
					class:on={live.connected}
					title={live.connected ? 'Connected' : 'Reconnecting…'}
				></span>
			</div>
		</aside>

		<main class="content" class:with-player={!!player.current}>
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
		padding: 1.1rem 0.75rem;
		border-right: 1px solid var(--border);
		background: var(--bg);
		z-index: 10;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		font-weight: 800;
		font-size: 1.15rem;
		padding: 0.25rem 0.6rem 1rem;
		letter-spacing: -0.01em;
	}
	.sidebar nav {
		display: grid;
		gap: 2px;
	}
	.sidebar nav a {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius-sm);
		font-weight: 600;
		color: var(--fg-muted);
	}
	.sidebar nav a:hover {
		background: var(--bg-hover);
		color: var(--fg);
	}
	.sidebar nav a.active {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.jobs {
		margin-top: auto;
		padding: 0 0.6rem;
	}
	.who {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0.6rem;
		border-top: 1px solid var(--border);
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--fg-faint);
	}
	.dot.on {
		background: var(--ok);
	}
	.find {
		padding: 0 0.1rem 0.6rem;
	}
	.content {
		margin-left: var(--sidebar);
		min-height: 100vh;
	}
	.content.with-player {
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
		.content.with-player {
			padding-bottom: calc(var(--tabbar) + var(--player) + env(safe-area-inset-bottom));
		}
		.tabbar {
			position: fixed;
			inset: auto 0 0 0;
			display: flex;
			justify-content: space-around;
			height: calc(var(--tabbar) + env(safe-area-inset-bottom));
			padding-bottom: env(safe-area-inset-bottom);
			background: color-mix(in srgb, var(--bg) 88%, transparent);
			backdrop-filter: blur(16px);
			-webkit-backdrop-filter: blur(16px);
			border-top: 1px solid var(--border);
			z-index: 20;
		}
		.tabbar a {
			flex: 1;
			display: grid;
			place-items: center;
			align-content: center;
			gap: 2px;
			font-size: 0.68rem;
			font-weight: 600;
			color: var(--fg-muted);
		}
		.tabbar a.active {
			color: var(--accent);
		}
	}
</style>
