<script lang="ts">
	// "← Albums" above a detail page. Coming straight from that list, it goes back in history
	// so the list keeps its sort, filters and scroll position; otherwise it opens the list.
	import { afterNavigate } from '$app/navigation';
	import Icon from './Icon.svelte';

	let { href, label }: { href: string; label: string } = $props();

	let fromList = $state(false);

	afterNavigate(({ from }) => {
		fromList = !!from && from.url.pathname === new URL(href, from.url).pathname;
	});

	function onclick(e: MouseEvent) {
		if (!fromList || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
		e.preventDefault();
		history.back();
	}
</script>

<a class="back small muted" {href} {onclick}><Icon name="back" size={16} /> {label}</a>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		margin-bottom: 1.25rem;
		font-weight: 600;
	}
</style>
