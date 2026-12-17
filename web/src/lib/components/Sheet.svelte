<script lang="ts">
	// A sheet that floats over the page: a drawer from the right on wide screens (the queue),
	// a centred panel (forms such as "New playlist"), or the whole screen (now playing on a
	// phone). On phones drawers and panels rise from the bottom. A native modal <dialog>, so
	// focus stays inside, Escape closes it and the page behind is inert.
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	let {
		open = $bindable(false),
		label,
		variant = 'panel',
		hideTitle = false,
		children,
		head
	}: {
		open?: boolean;
		label: string;
		variant?: 'drawer' | 'panel' | 'full';
		/** Keep the title for screen readers only (the content has its own heading). */
		hideTitle?: boolean;
		children: Snippet;
		/** Replaces the title row (the full-screen player's own top bar). */
		head?: Snippet<[() => void]>;
	} = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let opener: Element | null = null;
	const id = `sheet-${Math.random().toString(36).slice(2, 9)}`;

	$effect(() => {
		const d = dialog;
		if (!d) return;
		if (open && !d.open) {
			opener = document.activeElement;
			d.showModal();
		} else if (!open && d.open) {
			d.close();
		}
	});

	function close() {
		open = false;
	}

	function onclose() {
		open = false;
		if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
	}

	/** A click on the backdrop (the dialog itself, outside its box) closes it. */
	function onclick(e: MouseEvent) {
		if (e.target === dialog && variant !== 'full') close();
	}
</script>

<dialog bind:this={dialog} class={variant} aria-labelledby={id} {onclose} {onclick}>
	<div class="box">
		{#if head}
			<h2 class="sr-only" {id}>{label}</h2>
			{@render head(close)}
		{:else}
			<header class:sr-only={hideTitle}>
				<h2 {id}>{label}</h2>
				<button class="close" onclick={close} aria-label="Close">
					<Icon name="x" size={18} />
				</button>
			</header>
		{/if}
		<div class="body">{@render children()}</div>
	</div>
</dialog>

<style>
	dialog {
		padding: 0;
		border: 1px solid var(--border);
		background: var(--bg-elev);
		color: var(--fg);
		box-shadow: var(--shadow);
		max-width: none;
		max-height: none;
	}
	dialog::backdrop {
		background: rgba(0, 0, 0, 0.5);
	}
	.box {
		display: flex;
		flex-direction: column;
		height: 100%;
		max-height: inherit;
	}
	header {
		flex: none;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.9rem 0.75rem 0.9rem 1.25rem;
		border-bottom: 1px solid var(--rule);
	}
	.close {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border: 0;
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.close:hover {
		color: var(--fg);
		background: var(--bg-hover);
	}
	.body {
		flex: 1;
		min-height: 0;
		overflow: auto;
		overscroll-behavior: contain;
	}
	/* Panels hold forms and lists: the same inset as the title. */
	.panel .body {
		padding: 1rem 1.25rem 1.25rem;
	}

	/* The queue: full height along the right edge. */
	.drawer {
		inset: 0 0 0 auto;
		margin: 0;
		width: min(420px, 100vw);
		height: 100%;
		max-height: 100dvh;
		border-width: 0 0 0 1px;
	}
	.drawer[open] {
		animation: from-right 0.24s cubic-bezier(0.16, 1, 0.3, 1);
	}
	.panel {
		width: min(440px, calc(100vw - 2rem));
		max-height: min(640px, calc(100dvh - 4rem));
	}
	.panel[open] {
		animation: rise 0.2s cubic-bezier(0.16, 1, 0.3, 1);
	}
	.full {
		inset: 0;
		margin: 0;
		width: 100vw;
		height: 100dvh;
		max-height: 100dvh;
		border: 0;
		box-shadow: none;
		background: var(--bg);
	}
	.full[open] {
		animation: from-bottom 0.28s cubic-bezier(0.16, 1, 0.3, 1);
	}

	@keyframes from-right {
		from {
			transform: translateX(24px);
			opacity: 0;
		}
	}
	@keyframes from-bottom {
		from {
			transform: translateY(32px);
			opacity: 0;
		}
	}
	@keyframes rise {
		from {
			transform: translateY(8px);
			opacity: 0;
		}
	}

	@media (max-width: 760px) {
		.drawer,
		.panel {
			inset: auto 0 0 0;
			margin: 0;
			width: 100vw;
			height: auto;
			max-height: 88dvh;
			border-width: 1px 0 0;
			padding-bottom: env(safe-area-inset-bottom);
		}
		.drawer[open],
		.panel[open] {
			animation: from-bottom 0.24s cubic-bezier(0.16, 1, 0.3, 1);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		dialog[open] {
			animation: none;
		}
	}
</style>
