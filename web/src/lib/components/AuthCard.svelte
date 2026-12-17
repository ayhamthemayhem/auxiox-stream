<script lang="ts">
	import type { Snippet } from 'svelte';

	let { title, subtitle, children }: { title: string; subtitle?: string; children: Snippet } =
		$props();
</script>

<main class="wrap">
	<div class="card auth">
		<span class="brand"><span class="mark" aria-hidden="true"></span>Auxiox</span>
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
		background: var(--rail);
	}
	.auth {
		width: min(400px, 100%);
		padding: 2rem;
		display: grid;
		gap: 0.9rem;
	}
	/* The Auxiox mark and wordmark, as in the sidebar. */
	.brand {
		display: flex;
		align-items: center;
		gap: 0.65rem;
		font-weight: 700;
		font-size: 1.2rem;
		letter-spacing: -0.02em;
		margin-bottom: 0.75rem;
	}
	.mark {
		width: 14px;
		height: 14px;
		border-radius: 4px;
		background: var(--accent);
		box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.25);
	}
	h1 {
		font-size: 1.75rem;
	}
	p {
		margin: -0.4rem 0 0.4rem;
	}
</style>
