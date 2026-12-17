<script lang="ts">
	// The "⋯" button and its menu: a pane of glass that grows out of the button on wide
	// screens, a sheet that rises from the bottom on phones. Built on the popover attribute,
	// so it sits above everything, closes on Escape or a click outside, and returns focus to
	// the button. Arrow keys move between items. `null` items are separators.
	import { tick } from 'svelte';
	import type { MenuItem } from '#lib/menu.js';
	import Icon from './Icon.svelte';

	let {
		items,
		label,
		title = ''
	}: {
		items: (MenuItem | null)[];
		/** The button's accessible name: "More for Tidewater". */
		label: string;
		/** Shown at the top of the phone sheet: what the menu is about. */
		title?: string;
	} = $props();

	let button: HTMLButtonElement | undefined = $state();
	let menu: HTMLDivElement | undefined = $state();
	let open = $state(false);
	const id = `menu-${Math.random().toString(36).slice(2, 9)}`;

	function entries() {
		return [...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? [])];
	}

	function place() {
		if (!button || !menu || matchMedia('(max-width: 760px)').matches) return;
		const r = button.getBoundingClientRect();
		const m = menu.getBoundingClientRect();
		const below = window.innerHeight - r.bottom;
		const down = below > m.height + 12;
		const top = down ? r.bottom + 4 : Math.max(8, r.top - m.height - 4);
		const left = Math.min(Math.max(8, r.right - m.width), window.innerWidth - m.width - 8);
		menu.style.top = `${top}px`;
		menu.style.left = `${left}px`;
		// It grows from the corner nearest the button.
		menu.style.transformOrigin = `${r.right - left}px ${down ? '0' : '100%'}`;
	}

	function ontoggle(e: Event) {
		open = (e as ToggleEvent).newState === 'open';
		if (open) {
			// The items render on open: measure and focus once they are there.
			void tick().then(() => {
				place();
				entries()[0]?.focus();
			});
		} else if (menu?.contains(document.activeElement) || document.activeElement === document.body) {
			button?.focus();
		}
	}

	function onkeydown(e: KeyboardEvent) {
		const list = entries();
		const at = list.indexOf(document.activeElement as HTMLElement);
		let next = -1;
		if (e.key === 'ArrowDown') next = (at + 1) % list.length;
		else if (e.key === 'ArrowUp') next = (at - 1 + list.length) % list.length;
		else if (e.key === 'Home') next = 0;
		else if (e.key === 'End') next = list.length - 1;
		else if (e.key === 'Tab') menu?.hidePopover();
		if (next >= 0) {
			e.preventDefault();
			list[next]?.focus();
		}
	}

	function choose(item: MenuItem) {
		menu?.hidePopover();
		item.run?.();
	}
</script>

<button
	bind:this={button}
	class="more-btn"
	popovertarget={id}
	aria-haspopup="menu"
	aria-expanded={open}
	aria-label={label}
>
	<Icon name="moreSolid" size={18} />
</button>
<div
	bind:this={menu}
	{id}
	class="menu"
	popover="auto"
	role="menu"
	tabindex="-1"
	aria-label={label}
	{ontoggle}
	{onkeydown}
>
	<!-- Items exist only while open: a long tracklist carries one closed menu per row. -->
	{#if open && title}<p class="title small muted">{title}</p>{/if}
	{#each open ? items : [] as item, i (i)}
		{#if item === null}
			<div class="sep" role="separator"></div>
		{:else if item.href}
			<a role="menuitem" href={item.href} onclick={() => menu?.hidePopover()}>
				{#if item.icon}<Icon name={item.icon} size={18} />{:else}<span class="pad"></span>{/if}
				<span>{item.label}</span>
			</a>
		{:else}
			<button role="menuitem" disabled={item.disabled} onclick={() => choose(item)}>
				{#if item.icon}<Icon name={item.icon} size={18} />{:else}<span class="pad"></span>{/if}
				<span>{item.label}</span>
			</button>
		{/if}
	{/each}
</div>

<style>
	.more-btn {
		display: grid;
		place-items: center;
		width: 2rem;
		height: 2rem;
		border: 0;
		border-radius: 50%;
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.more-btn:hover,
	.more-btn[aria-expanded='true'] {
		color: var(--fg);
		background: var(--bg-hover);
	}
	.menu {
		position: fixed;
		inset: auto;
		margin: 0;
		min-width: 13rem;
		max-width: min(20rem, calc(100vw - 1rem));
		padding: 0.3rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-lg);
		background: var(--glass);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		color: var(--fg);
		box-shadow: var(--sheen), var(--shadow);
		/* Out: a quick fade; in: from a touch smaller, on the house ease-out. */
		opacity: 0;
		transform: scale(0.96);
		transition:
			opacity var(--t-quick) ease-out,
			transform var(--t-quick) var(--ease-in),
			overlay var(--t-quick) allow-discrete,
			display var(--t-quick) allow-discrete;
	}
	.menu:popover-open {
		opacity: 1;
		transform: none;
		transition:
			opacity var(--t-quick) ease-out,
			transform 220ms var(--ease-out),
			overlay var(--t-quick) allow-discrete,
			display var(--t-quick) allow-discrete;
	}
	@starting-style {
		.menu:popover-open {
			opacity: 0;
			transform: scale(0.96);
		}
	}
	.menu::backdrop {
		background: transparent;
	}
	.title {
		margin: 0;
		padding: 0.6rem 0.75rem 0.5rem;
		border-bottom: 1px solid var(--rule);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	[role='menuitem'] {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		width: 100%;
		min-height: 38px;
		padding: 0 1rem 0 0.6rem;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: inherit;
		font-size: 0.9rem;
		text-align: left;
		cursor: pointer;
	}
	[role='menuitem'] :global(svg) {
		flex: none;
		color: var(--fg-muted);
	}
	[role='menuitem']:hover,
	[role='menuitem']:focus-visible {
		background: var(--bg-hover);
		outline: none;
	}
	[role='menuitem']:focus-visible {
		box-shadow: inset 0 0 0 2px var(--focus);
	}
	[role='menuitem']:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.pad {
		width: 18px;
	}
	.sep {
		height: 1px;
		margin: 0.3rem 0.4rem;
		background: var(--rule);
	}

	@media (pointer: coarse) {
		.more-btn {
			width: 44px;
			height: 44px;
		}
	}

	@media (max-width: 760px) {
		/* A sheet from the bottom, sliding up and back down. */
		.menu {
			inset: auto 0 0 0;
			width: 100vw;
			max-width: none;
			max-height: calc(100dvh - var(--safe-top) - 0.75rem);
			overflow-y: auto;
			padding: 0.4rem 0.5rem calc(0.5rem + var(--safe-bottom));
			border-width: 1px 0 0;
			border-radius: var(--r-xl) var(--r-xl) 0 0;
			background: var(--glass-sheet);
			opacity: 1;
			transform: translateY(100%);
			transition:
				transform var(--t-close) var(--ease-in),
				overlay var(--t-close) allow-discrete,
				display var(--t-close) allow-discrete;
		}
		.menu:popover-open {
			transform: none;
			transition:
				transform 380ms var(--ease-sheet),
				overlay var(--t-close) allow-discrete,
				display var(--t-close) allow-discrete;
		}
		@starting-style {
			.menu:popover-open {
				transform: translateY(100%);
			}
		}
		.menu::backdrop {
			background: rgba(0, 0, 0, 0.5);
		}
		.title {
			padding-left: 0.85rem;
		}
		[role='menuitem'] {
			min-height: 52px;
			font-size: 1rem;
			padding-left: 0.85rem;
		}
	}
</style>
