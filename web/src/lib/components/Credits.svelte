<script lang="ts">
	import type { Schemas } from '#lib/api/client.js';

	let { credit }: { credit: Schemas['CreditName'][] | null | undefined } = $props();
</script>

{#if credit?.length}
	<span class="credits">
		{#each credit as c, i (i)}<a class="link" href="/artists/{c.artist_id}">
				{c.credited_as}
			</a>{c.join_phrase}{/each}
	</span>
{:else}
	<span class="faint">Unknown artist</span>
{/if}
