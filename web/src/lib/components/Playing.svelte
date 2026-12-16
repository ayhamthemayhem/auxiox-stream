<script lang="ts">
	// The playing mark: three level bars in the spot ink, moving while the music plays and
	// still when it is paused (or when the visitor asked for less motion).
	import { player } from '#lib/stores/player.svelte.js';
</script>

<span class="eq" class:live={player.playing} role="img" aria-label="Now playing">
	<i></i><i></i><i></i>
</span>

<style>
	.eq {
		display: inline-flex;
		align-items: flex-end;
		gap: 2px;
		width: 14px;
		height: 12px;
	}
	i {
		flex: 1;
		height: 45%;
		background: var(--accent-ink);
		transform-origin: bottom;
	}
	i:nth-child(2) {
		height: 100%;
	}
	i:nth-child(3) {
		height: 70%;
	}
	.live i {
		animation: level 0.9s cubic-bezier(0.16, 1, 0.3, 1) infinite alternate;
	}
	.live i:nth-child(2) {
		animation-duration: 0.7s;
		animation-delay: -0.3s;
	}
	.live i:nth-child(3) {
		animation-duration: 1.1s;
		animation-delay: -0.6s;
	}
	@keyframes level {
		from {
			transform: scaleY(0.3);
		}
		to {
			transform: scaleY(1);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.live i {
			animation: none;
		}
	}
</style>
