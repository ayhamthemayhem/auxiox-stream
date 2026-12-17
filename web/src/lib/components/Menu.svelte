<script lang="ts">
	// The "⋯" button and its menu: next to the pointer on wide screens, a sheet from the
	// bottom on phones. Built on the popover attribute, so it sits above everything, closes
	// on Escape or a click outside, and returns focus to the button. Arrow keys move between
	// items. `null` items are separators.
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
		const top = below > m.height + 12 ? r.bottom + 4 : Math.max(8, r.top - m.height - 4);
		const left = Math.min(Math.max(8, r.right - m.width), window.innerWidth - m.width - 8);
		menu.style.top = `${top}px`;
		menu.style.left = `${left}px`;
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
		padding: 0.3rem 0;
		border: 1px solid var(--border);
		background: var(--bg-lift);
		color: var(--fg);
		box-shadow: var(--shadow);
	}
	.menu::backdrop {
		background: transparent;
	}
	.title {
		margin: 0;
		padding: 0.6rem 1rem 0.5rem;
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
		padding: 0 1rem 0 0.85rem;
		border: 0;
		background: transparent;
		color: inherit;
		font-size: 0.92rem;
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
		margin: 0.3rem 0;
		background: var(--rule);
	}

	@media (pointer: coarse) {
		.more-btn {
			width: 44px;
			height: 44px;
		}
	}

	@media (max-width: 760px) {
		.menu {
			inset: auto 0 0 0;
			width: 100vw;
			max-width: none;
			padding-bottom: calc(0.5rem + env(safe-area-inset-bottom));
			border-width: 1px 0 0;
		}
		.menu::backdrop {
			background: rgba(0, 0, 0, 0.5);
		}
		[role='menuitem'] {
			min-height: 52px;
			font-size: 1rem;
			padding-left: 1.1rem;
		}
	}
</style>
