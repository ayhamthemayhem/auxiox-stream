<script lang="ts">
	// Play all and Shuffle for a label or a studio: every release of theirs in the library,
	// in the order listed. Nothing in the library, no buttons.
	import type { Schemas } from '#lib/api/client.js';
	import { releasesQueue } from '#lib/play.js';
	import { player, type PlayContext } from '#lib/stores/player.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import Icon from './Icon.svelte';
	import PlayButton from './PlayButton.svelte';

	let { releases, context }: { releases: Schemas['EntityRelease'][]; context: PlayContext } =
		$props();

	let busy = $state(false);
	const own = $derived(releases.filter((r) => r.in_library).length);

	async function start(shuffle: boolean) {
		busy = true;
		try {
			const tracks = await releasesQueue(releases);
			if (shuffle) player.shuffle(tracks, context);
			else player.play(tracks, 0, context);
		} catch (e) {
			toast.show(`Couldn't play ${context.label}: ${(e as Error).message ?? e}`);
		} finally {
			busy = false;
		}
	}
</script>

{#if own}
	<div class="actions">
		<PlayButton
			href={context.href}
			label="Play all"
			disabled={busy}
			onplay={() => void start(false)}
		/>
		<button class="btn" disabled={busy} onclick={() => void start(true)}>
			<Icon name="shuffle" size={18} /> Shuffle
		</button>
	</div>
{/if}

<style>
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-top: 1.1rem;
	}
</style>
