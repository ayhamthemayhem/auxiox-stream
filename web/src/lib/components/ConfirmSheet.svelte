<script lang="ts">
	// The sheet behind `ask()` (stores/confirm): the question, what follows, and two buttons
	// named for what they do. Escape, the backdrop and the close button all mean no.
	import { confirmer } from '#lib/stores/confirm.svelte.js';
	import Sheet from './Sheet.svelte';

	const r = $derived(confirmer.request);
</script>

<Sheet
	bind:open={() => !!confirmer.request, (open) => !open && confirmer.answer(false)}
	label={r?.title ?? ''}
>
	{#if r}
		<p class="body">{r.body}</p>
		<div class="actions">
			<button class="btn ghost" onclick={() => confirmer.answer(false)}>
				{r.cancel ?? 'Cancel'}
			</button>
			<button class="btn {r.danger ? 'danger' : 'primary'}" onclick={() => confirmer.answer(true)}>
				{r.confirm}
			</button>
		</div>
	{/if}
</Sheet>

<style>
	.body {
		max-width: 36rem;
		margin: 0;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
		margin-top: 1.25rem;
	}
</style>
