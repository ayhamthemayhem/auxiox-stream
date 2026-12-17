<script lang="ts">
	// "← Albums" above a detail page. Coming straight from that list, it goes back in history
	// so the list keeps its sort, filters and scroll position; otherwise it opens the list.
	// Pages with no list of their own (a label, a studio, a work) pass `back`: arriving from
	// any page of the app it reads "Back" and returns there, so an installed app, which has
	// no browser back button, never leaves the visitor stranded.
	import { afterNavigate } from '$app/navigation';
	import Icon from './Icon.svelte';

	let { href, label, back = false }: { href: string; label: string; back?: boolean } = $props();

	let fromList = $state(false);
	let fromApp = $state(false);

	afterNavigate(({ from }) => {
		fromList = !!from && from.url.pathname === new URL(href, from.url).pathname;
		fromApp = !!from && from.url.origin === location.origin;
	});

	const returns = $derived(fromList || (back && fromApp));

	function onclick(e: MouseEvent) {
		if (!returns || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
		e.preventDefault();
		history.back();
	}
</script>

<a class="back small muted" {href} {onclick}>
	<Icon name="back" size={16} />
	{back && fromApp && !fromList ? 'Back' : label}
</a>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		margin-bottom: 1.25rem;
		font-weight: 600;
	}
	/* Touch: the main way back in an installed app gets a whole fingertip, without moving
	   the page down (the extra height comes out of the margin). */
	@media (pointer: coarse) {
		.back {
			min-height: 44px;
			min-width: 44px;
			margin-top: -0.75rem;
			margin-bottom: 0.5rem;
			padding-right: 0.5rem;
			font-size: 0.9rem;
		}
	}
</style>
