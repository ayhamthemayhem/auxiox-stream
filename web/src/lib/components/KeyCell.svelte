<script lang="ts">
	// A track's key as DJs read it ("8A"), with its name one tap or focus away: "A minor
	// (Am, Open Key 1m), from the file's tags". The popover's text exists only while open.
	import type { Schemas } from '#lib/api/client.js';
	import { keyTitle } from '#lib/format.js';

	let { file }: { file: Schemas['FileInfo'] | null | undefined } = $props();

	const id = `key-${Math.random().toString(36).slice(2, 9)}`;
	let button: HTMLButtonElement | undefined = $state();
	let tip: HTMLDivElement | undefined = $state();
	let open = $state(false);

	function ontoggle(e: Event) {
		open = (e as ToggleEvent).newState === 'open';
		if (!open || !button || !tip) return;
		const r = button.getBoundingClientRect();
		tip.style.top = `${r.bottom + 6}px`;
		tip.style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - 280))}px`;
	}
</script>

{#if file?.key}
	<button
		bind:this={button}
		class="k tabular"
		popovertarget={id}
		aria-label="Key {file.key.camelot}: {keyTitle(file)}"
		title={keyTitle(file)}
	>
		{file.key.camelot}
	</button>
	<div bind:this={tip} {id} class="tip small" popover="auto" {ontoggle}>
		{#if open}{keyTitle(file)}{/if}
	</div>
{:else}
	<span></span>
{/if}

<style>
	.k {
		padding: 0.15rem 0.25rem;
		margin: -0.15rem -0.25rem;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		cursor: help;
		text-align: left;
		border-radius: var(--r-xs);
	}
	.k:hover {
		background: var(--bg-hover);
	}
	.tip {
		position: fixed;
		inset: auto;
		margin: 0;
		max-width: 272px;
		padding: 0.5rem 0.75rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-md);
		background: var(--glass);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		color: var(--fg);
		box-shadow: var(--sheen), var(--shadow);
		opacity: 0;
		transform: translateY(-4px);
		transition:
			opacity var(--t-quick) ease-out,
			transform var(--t-quick) var(--ease-out),
			overlay var(--t-quick) allow-discrete,
			display var(--t-quick) allow-discrete;
	}
	.tip:popover-open {
		opacity: 1;
		transform: none;
	}
	@starting-style {
		.tip:popover-open {
			opacity: 0;
			transform: translateY(-4px);
		}
	}
</style>
