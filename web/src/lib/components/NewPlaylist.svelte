<script lang="ts">
	// "New playlist": a name, then straight to its page. Private until its owner shares it.
	import { goto } from '$app/navigation';
	import { playlists } from '#lib/stores/playlists.svelte.js';
	import Sheet from './Sheet.svelte';

	let { open = $bindable(false) }: { open?: boolean } = $props();

	let name = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	$effect(() => {
		if (open) {
			name = '';
			error = null;
		}
	});

	async function create(e: SubmitEvent) {
		e.preventDefault();
		const title = name.trim();
		if (!title) return;
		busy = true;
		error = null;
		try {
			const p = await playlists.create(title);
			open = false;
			void goto(`/playlists/${p.id}`);
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			busy = false;
		}
	}
</script>

<Sheet bind:open label="New playlist">
	<form class="new" onsubmit={create}>
		<label class="field">
			Name
			<input class="input" maxlength="200" autocomplete="off" required bind:value={name} />
		</label>
		<p class="small muted">Only you can see it until you share it.</p>
		{#if error}<p class="error small" role="alert">{error}</p>{/if}
		<div class="actions">
			<button type="button" class="btn ghost" onclick={() => (open = false)}>Cancel</button>
			<button class="btn primary" disabled={!name.trim() || busy}>
				{busy ? 'Making…' : 'Make playlist'}
			</button>
		</div>
	</form>
</Sheet>

<style>
	.new {
		display: grid;
		gap: 0.9rem;
	}
	.new p {
		margin: 0;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
	}
</style>
