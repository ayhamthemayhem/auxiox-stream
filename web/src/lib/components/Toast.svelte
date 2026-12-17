<script lang="ts">
	// The one short message along the bottom, above the player: what just happened and, when
	// it can be taken back, Undo. A lifted sheet that floats, so it carries the shadow.
	import { player } from '#lib/stores/player.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import { withKey } from '#lib/shortcuts.js';
	import Icon from './Icon.svelte';
</script>

<div class="host" class:above-player={!!player.current} role="status" aria-live="polite">
	{#if toast.current}
		{#key toast.current.id}
			<div
				class="toast"
				role="group"
				aria-label="Notification"
				onpointerenter={() => toast.hold(true)}
				onpointerleave={() => toast.hold(false)}
				onfocusin={() => toast.hold(true)}
				onfocusout={() => toast.hold(false)}
			>
				<span class="msg">{toast.current.message}</span>
				{#if toast.current.action}
					<button
						class="act"
						onclick={() => toast.run()}
						title={withKey(toast.current.action.label, 'Z')}
					>
						{toast.current.action.label}
					</button>
				{/if}
				<button class="close" onclick={() => toast.dismiss()} aria-label="Dismiss">
					<Icon name="x" size={16} />
				</button>
			</div>
		{/key}
	{/if}
</div>

<style>
	.host {
		position: fixed;
		left: calc(var(--sidebar) + 1.5rem);
		z-index: 30;
		max-width: min(30rem, calc(100vw - var(--sidebar) - 3rem));
		pointer-events: none;
		/* Clear of a selection bar low on the screen (SelectionBar sets --selbar-top). */
		bottom: max(var(--toast-bottom), calc(var(--selbar-top, 0px) + 0.5rem));
		--toast-bottom: 1.25rem;
	}
	.host.above-player {
		--toast-bottom: calc(var(--player) + 1rem);
	}
	.toast {
		pointer-events: auto;
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-height: 48px;
		padding: 0.4rem 0.4rem 0.4rem 1rem;
		background: var(--bg-lift);
		border: 1px solid var(--border);
		box-shadow: var(--shadow);
		animation: rise 0.2s cubic-bezier(0.16, 1, 0.3, 1);
	}
	.msg {
		flex: 1;
		min-width: 0;
		font-size: 0.9rem;
		overflow-wrap: anywhere;
	}
	.act {
		flex: none;
		min-height: 36px;
		padding: 0 0.75rem;
		border: 0;
		background: transparent;
		font-weight: 700;
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
		cursor: pointer;
	}
	.act:hover {
		background: var(--bg-hover);
	}
	.close {
		flex: none;
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border: 0;
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.close:hover {
		color: var(--fg);
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.toast {
			animation: none;
		}
	}
	@media (max-width: 760px) {
		.host {
			left: 0.5rem;
			right: 0.5rem;
			max-width: none;
			--toast-bottom: calc(var(--tabbar) + env(safe-area-inset-bottom) + 0.5rem);
		}
		.host.above-player {
			--toast-bottom: calc(var(--tabbar) + var(--player) + env(safe-area-inset-bottom) + 0.5rem);
		}
		.act,
		.close {
			min-height: 44px;
			min-width: 44px;
		}
	}
</style>
