<script lang="ts">
	// The bar a selection floats in, above the player: the count, Play, Play next, Add to
	// queue and Add to playlist (on phones the last three as one menu, in words), the page's
	// own actions (`extra`), and Clear. It sticks to the bottom of the list it ends, so it
	// goes when the list scrolls away.
	import type { Snippet } from 'svelte';
	import type { Schemas } from '#lib/api/client.js';
	import { count } from '#lib/format.js';
	import type { Selection } from '#lib/selection.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import Icon from './Icon.svelte';
	import TrackMenu from './TrackMenu.svelte';
	import { fly } from 'svelte/transition';
	import { cubicIn, cubicOut } from 'svelte/easing';
	import { ms } from '#lib/motion.js';

	let {
		selection,
		tracks,
		extra
	}: {
		selection: Selection;
		/** The picked rows that can play, in list order. */
		tracks: Schemas['PlayableTrack'][];
		extra?: Snippet;
	} = $props();

	const what = $derived(`${count(selection.size, 'track')} selected`);

	// Messages rise above the bar while it sits low on the screen, so neither hides the
	// other's words: --selbar-top is how far its top edge is from the bottom of the window
	// (Toast keeps clear of it).
	const shown = $derived(selection.on && selection.size > 0);
	let bar = $state<HTMLDivElement>();
	$effect(() => {
		const el = bar;
		if (!shown || !el) return;
		const root = document.documentElement.style;
		let frame = 0;
		const place = () => {
			frame = 0;
			const r = el.getBoundingClientRect();
			const low = r.bottom > innerHeight - 160;
			root.setProperty('--selbar-top', low ? `${Math.round(innerHeight - r.top)}px` : '0px');
		};
		const soon = () => (frame ||= requestAnimationFrame(place));
		place();
		const ro = new ResizeObserver(soon);
		ro.observe(el);
		addEventListener('resize', soon);
		document.addEventListener('scroll', soon, { capture: true, passive: true });
		return () => {
			cancelAnimationFrame(frame);
			ro.disconnect();
			removeEventListener('resize', soon);
			document.removeEventListener('scroll', soon, { capture: true });
			root.removeProperty('--selbar-top');
		};
	});
</script>

{#if shown}
	<div
		class="selbar"
		role="region"
		aria-label="Selected tracks"
		bind:this={bar}
		in:fly={{ y: 16, duration: ms(280), easing: cubicOut }}
		out:fly={{ y: 12, duration: ms(160), easing: cubicIn }}
	>
		<span class="count tabular">{what}</span>
		<!-- Neutral: the spot violet is the page's own Play, once (DESIGN.md). -->
		<button class="btn" onclick={() => player.play(tracks, 0, null)} disabled={!tracks.length}>
			<Icon name="playSolid" size={16} /> Play
		</button>
		<button class="btn wide" onclick={() => player.playNext(tracks)} disabled={!tracks.length}>
			<Icon name="playNext" size={18} /> Play next
		</button>
		<button class="btn wide" onclick={() => player.addToQueue(tracks)} disabled={!tracks.length}>
			<Icon name="queue" size={18} /> Add to queue
		</button>
		<button
			class="btn wide"
			onclick={() => picker.open(tracks, count(tracks.length, 'track'))}
			disabled={!tracks.length}
		>
			<Icon name="playlistAdd" size={18} /> Add to playlist
		</button>
		<!-- Phones: the three as one menu, named in words rather than three look-alike icons. -->
		<span class="phone-only">
			<TrackMenu {tracks} label={what} album={false} />
		</span>
		{@render extra?.()}
		<button class="btn ghost" onclick={() => selection.clear()}>Clear</button>
	</div>
{/if}
<p class="sr-only" role="status">{selection.on ? what : ''}</p>

<style>
	/* The selection floats above the player, a pane of glass like the player itself. */
	.selbar {
		position: sticky;
		bottom: calc(var(--chrome-bottom, 0px) + 0.5rem);
		z-index: 5;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-top: 1rem;
		padding: 0.6rem 0.6rem 0.6rem 1rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-lg);
		background: var(--glass);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		box-shadow: var(--sheen), var(--shadow);
	}
	.count {
		margin-right: auto;
		font-weight: 650;
	}
	.phone-only {
		display: none;
	}
	@media (max-width: 760px) {
		.selbar {
			bottom: calc(var(--chrome-bottom, 0px) + 0.5rem);
			flex-wrap: wrap;
		}
		.btn {
			min-height: 44px;
		}
		.wide {
			display: none;
		}
		.phone-only {
			display: contents;
		}
	}
</style>
