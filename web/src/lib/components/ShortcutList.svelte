<script lang="ts">
	// The shortcut table: keys on the left, what they do on the right.
	import { SHORTCUTS } from '#lib/shortcuts.js';
</script>

<dl class="keys">
	{#each SHORTCUTS as [keys, what] (what)}
		<dt>
			{#each keys as k, i (k)}{#if i}<span class="faint or">or</span>{/if}<kbd>{k}</kbd>{/each}
		</dt>
		<dd>{what}</dd>
	{/each}
</dl>

<style>
	.keys {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.6rem 1.5rem;
		margin: 0;
	}
	dt {
		white-space: nowrap;
	}
	dd {
		margin: 0;
	}
	.or {
		margin: 0 0.4rem;
	}
	kbd {
		display: inline-block;
		min-width: 1.6rem;
		padding: 0.05rem 0.4rem;
		border: 1px solid var(--fg-faint);
		font: inherit;
		font-size: 0.85rem;
		font-weight: 600;
		text-align: center;
	}
</style>
