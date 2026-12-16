<script lang="ts">
	import type { Snippet } from 'svelte';

	let { title, subtitle, children }: { title: string; subtitle?: string; children: Snippet } =
		$props();
</script>

<main class="wrap">
	<div class="card auth">
		<img src="/icon.svg" alt="" width="48" height="48" />
		<h1>{title}</h1>
		{#if subtitle}<p class="muted">{subtitle}</p>{/if}
		{@render children()}
	</div>
</main>

<style>
	.wrap {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 1.5rem;
		background:
			radial-gradient(1200px 600px at 10% -10%, var(--accent-soft), transparent 60%), var(--bg);
	}
	.auth {
		width: min(400px, 100%);
		padding: 2rem;
		display: grid;
		gap: 0.9rem;
		box-shadow: var(--shadow);
	}
	h1 {
		font-size: 1.5rem;
	}
	p {
		margin: -0.4rem 0 0.4rem;
	}
</style>
