<script lang="ts">
	// A sheet that floats over the page: a drawer from the right on wide screens (the queue),
	// a centred panel (forms such as "New playlist"), or the whole screen (now playing). On
	// phones drawers and panels rise from the bottom, and a downward swipe on their top edge
	// puts them away. A native modal <dialog>, so focus stays inside, Escape closes it and
	// the page behind is inert. It arrives on a long ease-out and leaves quicker, the way it
	// came; with reduced motion it simply appears and goes.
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

	/** Stops a close that is still animating (the sheet was asked to open again). */
	let stopClosing: (() => void) | null = null;

	const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

	$effect(() => {
		const d = dialog;
		if (!d) return;
		if (open && stopClosing) {
			stopClosing();
		} else if (open && !d.open) {
			opener = document.activeElement;
			d.style.transform = '';
			d.showModal();
		} else if (!open && d.open && !stopClosing) {
			shut(d);
		}
	});

	/** Plays the way out, then closes the dialog. */
	function shut(d: HTMLDialogElement) {
		if (still()) {
			d.close();
			return;
		}
		d.classList.add('closing');
		const finish = (close: boolean) => {
			clearTimeout(timer);
			d.removeEventListener('animationend', onEnd);
			d.classList.remove('closing');
			stopClosing = null;
			if (close) {
				d.close();
				d.style.transform = '';
			}
		};
		const onEnd = (e: AnimationEvent) => {
			if (e.target === d) finish(true);
		};
		d.addEventListener('animationend', onEnd);
		// Animations can be skipped (a hidden tab): close anyway.
		const timer = setTimeout(() => finish(true), 500);
		stopClosing = () => finish(false);
	}

	function close() {
		open = false;
	}

	function onclose() {
		open = false;
		if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
	}

	/** Escape plays the way out instead of vanishing. */
	function oncancel(e: Event) {
		e.preventDefault();
		close();
	}

	/** A click on the backdrop (the dialog itself, outside its box) closes it. */
	function onclick(e: MouseEvent) {
		if (e.target === dialog && variant !== 'full') close();
	}

	// Swipe down to put a phone sheet away: from its title row (or a [data-grab] bar). A touch
	// that moves less than a few pixels stays a tap, so the buttons and links there still work.
	let drag: { id: number; y: number; t: number; dy: number; on: boolean } | null = null;

	function onpointerdown(e: PointerEvent) {
		if (e.pointerType !== 'touch' || !matchMedia('(max-width: 760px)').matches) return;
		const t = e.target instanceof Element ? e.target : null;
		if (!t?.closest('header, [data-grab]') || t.closest('input, select, textarea')) return;
		drag = { id: e.pointerId, y: e.clientY, t: e.timeStamp, dy: 0, on: false };
	}

	function onpointermove(e: PointerEvent) {
		const d = dialog;
		if (!drag || e.pointerId !== drag.id || !d) return;
		const dy = e.clientY - drag.y;
		if (!drag.on) {
			if (dy < 6) return;
			drag.on = true;
			d.setPointerCapture(e.pointerId);
			d.style.transition = 'none';
		}
		drag.dy = Math.max(0, dy);
		d.style.transform = drag.dy ? `translateY(${drag.dy}px)` : '';
	}

	function onpointerup(e: PointerEvent) {
		const d = dialog;
		if (!drag || e.pointerId !== drag.id || !d) return;
		const { dy, t, on } = drag;
		drag = null;
		if (!on) return;
		// The drag ended on a button or link: that is not a tap on it.
		const swallow = (ev: Event) => {
			ev.preventDefault();
			ev.stopPropagation();
		};
		d.addEventListener('click', swallow, { capture: true, once: true });
		setTimeout(() => d.removeEventListener('click', swallow, { capture: true }), 350);
		d.style.transition = '';
		const speed = dy / Math.max(1, e.timeStamp - t);
		if (dy > Math.min(160, d.offsetHeight * 0.3) || (speed > 0.6 && dy > 30)) {
			// The way out starts where the finger left it.
			close();
		} else if (dy) {
			d.style.transition = 'transform 0.3s var(--ease-out)';
			d.style.transform = '';
			d.addEventListener('transitionend', () => (d.style.transition = ''), { once: true });
		}
	}
</script>

<dialog
	bind:this={dialog}
	class={variant}
	aria-labelledby={id}
	{onclose}
	{oncancel}
	{onclick}
	{onpointerdown}
	{onpointermove}
	{onpointerup}
	onpointercancel={onpointerup}
>
	<div class="box">
		{#if head}
			<h2 class="sr-only" {id}>{label}</h2>
			{@render head(close)}
		{:else}
			<header class:sr-only={hideTitle}>
				<span class="grabber" aria-hidden="true"></span>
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
	/* Frosted sheet ink, rounder than what rests on the page. */
	dialog {
		padding: 0;
		border: 1px solid var(--edge);
		border-radius: var(--r-xl);
		background: var(--glass-sheet);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		color: var(--fg);
		box-shadow: var(--sheen), var(--shadow);
		max-width: none;
		max-height: none;
		overflow: hidden;
	}
	/* The page behind dims and softens. ::backdrop inherits no custom properties in every
	   browser yet, so its values are written out. */
	dialog::backdrop {
		background: rgb(10 9 12 / 0.5);
		-webkit-backdrop-filter: blur(3px);
		backdrop-filter: blur(3px);
		animation: scrim-in 320ms cubic-bezier(0.22, 1, 0.36, 1);
	}
	dialog.closing::backdrop {
		animation: scrim-out 200ms cubic-bezier(0.5, 0, 0.75, 0) forwards;
	}
	.box {
		display: flex;
		flex-direction: column;
		height: 100%;
		max-height: inherit;
	}
	header {
		position: relative;
		flex: none;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.9rem 0.75rem 0.9rem 1.25rem;
		border-bottom: 1px solid var(--rule);
	}
	.grabber {
		display: none;
	}
	.close {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border: 0;
		border-radius: 50%;
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
		transition:
			color 0.15s,
			background-color 0.15s;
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

	/* The queue: a pane of glass along the right edge, clear of the window's edges. */
	.drawer {
		inset: calc(var(--float-gap) + var(--safe-top)) calc(var(--float-gap) + var(--safe-right))
			calc(var(--float-gap) + var(--safe-bottom)) auto;
		margin: 0;
		width: min(420px, calc(100vw - 2 * var(--float-gap)));
		height: auto;
	}
	.drawer[open] {
		animation: drawer-in var(--t-open) var(--ease-sheet);
	}
	dialog.drawer.closing {
		animation: drawer-out var(--t-close) var(--ease-in) forwards;
	}
	.panel {
		width: min(440px, calc(100vw - 2rem));
		max-height: min(640px, calc(100dvh - 4rem));
	}
	.panel[open] {
		animation: pop-in var(--t-open) var(--ease-out);
	}
	dialog.panel.closing {
		animation: pop-out var(--t-close) var(--ease-in) forwards;
	}
	/* Now playing replaces the page: ground ink, no frost or shadow. */
	.full {
		inset: 0;
		margin: 0;
		width: 100vw;
		height: 100dvh;
		max-height: 100dvh;
		border: 0;
		border-radius: 0;
		box-shadow: none;
		background: var(--bg);
		-webkit-backdrop-filter: none;
		backdrop-filter: none;
	}
	.full::backdrop {
		background: transparent;
		-webkit-backdrop-filter: none;
		backdrop-filter: none;
	}
	.full[open] {
		animation: full-in 380ms var(--ease-sheet);
	}
	dialog.full.closing {
		animation: full-out 240ms var(--ease-in) forwards;
	}

	@keyframes scrim-in {
		from {
			opacity: 0;
		}
	}
	@keyframes scrim-out {
		to {
			opacity: 0;
		}
	}
	@keyframes drawer-in {
		from {
			transform: translateX(calc(100% + 2rem));
		}
	}
	@keyframes drawer-out {
		to {
			transform: translateX(calc(100% + 2rem));
		}
	}
	@keyframes pop-in {
		from {
			opacity: 0;
			transform: translateY(12px) scale(0.96);
		}
	}
	@keyframes pop-out {
		to {
			opacity: 0;
			transform: translateY(8px) scale(0.97);
		}
	}
	@keyframes full-in {
		from {
			opacity: 0;
			transform: translateY(32px) scale(0.985);
		}
	}
	@keyframes full-out {
		to {
			opacity: 0;
			transform: translateY(24px) scale(0.985);
		}
	}
	@keyframes sheet-in {
		from {
			transform: translateY(100%);
		}
	}
	@keyframes sheet-out {
		to {
			transform: translateY(100%);
		}
	}

	/* Phones: drawers and panels are sheets from the bottom with a grabber to swipe them
	   away; now playing slides up over the page. */
	@media (max-width: 760px) {
		.drawer,
		.panel {
			inset: auto 0 0 0;
			margin: 0;
			width: 100vw;
			height: auto;
			max-height: calc(100dvh - var(--safe-top) - 0.75rem);
			border-width: 1px 0 0;
			border-radius: var(--r-xl) var(--r-xl) 0 0;
			padding-bottom: var(--safe-bottom);
		}
		header {
			padding-top: 1.1rem;
			touch-action: none;
		}
		.grabber {
			display: block;
			position: absolute;
			top: 6px;
			left: 50%;
			width: 36px;
			height: 5px;
			margin-left: -18px;
			border-radius: 3px;
			background: var(--control-border);
		}
		.drawer[open],
		.panel[open],
		.full[open] {
			animation: sheet-in 420ms var(--ease-sheet);
		}
		dialog.drawer.closing,
		dialog.panel.closing,
		dialog.full.closing {
			animation: sheet-out 260ms var(--ease-in) forwards;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		dialog[open],
		dialog[open]::backdrop {
			animation: none;
		}
	}
</style>
