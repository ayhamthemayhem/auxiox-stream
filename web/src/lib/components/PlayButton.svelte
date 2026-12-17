<script lang="ts">
	// A page's own Play (album, playlist, artist, work, label, studio): the spot-violet
	// button. While that page's queue is the one loaded it pauses and resumes it instead of
	// starting it over.
	import { player } from '#lib/stores/player.svelte.js';
	import Icon from './Icon.svelte';

	let {
		href,
		onplay,
		disabled = false,
		label = 'Play'
	}: {
		/** The page's play context (`PlayContext.href`), to tell whether it is playing. */
		href: string | null | undefined;
		/** Starts the page's queue from the top. */
		onplay: () => void;
		disabled?: boolean;
		label?: string;
	} = $props();

	const here = $derived(player.inContext(href));
	const pause = $derived(here && player.playing);
</script>

<button class="btn play" {disabled} onclick={() => (here ? player.toggle() : onplay())}>
	<Icon name={pause ? 'pauseSolid' : 'playSolid'} size={16} />
	{pause ? 'Pause' : here ? 'Resume' : label}
</button>
