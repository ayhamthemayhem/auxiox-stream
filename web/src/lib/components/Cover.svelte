<script lang="ts">
	import { imageUrl } from '#lib/api/client.js';

	let {
		id,
		url = null,
		title = '',
		size = 256,
		round = false
	}: {
		id?: string | null;
		/** A served image URL, instead of an image ID. */
		url?: string | null;
		title?: string;
		size?: 64 | 128 | 256 | 512 | 1024;
		round?: boolean;
	} = $props();

	let failed = $state(false);
	const src = $derived(failed ? null : (url ?? imageUrl(id, size)));
	const larger = $derived(
		!url && size < 1024 ? imageUrl(id, (size * 2) as 128 | 256 | 512 | 1024) : null
	);

	// A stable colour per title for the placeholder.
	const hue = $derived([...title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 17));
	const initials = $derived(
		title
			.split(/\s+/)
			.filter(Boolean)
			.slice(0, 2)
			.map((w) => [...w][0]?.toUpperCase())
			.join('')
	);
</script>

<div class="cover" class:round style:--h={hue}>
	{#if src}
		<img
			{src}
			srcset={larger ? `${src} 1x, ${larger} 2x` : undefined}
			alt=""
			loading="lazy"
			decoding="async"
			onerror={() => (failed = true)}
		/>
	{:else}
		<span class="ph" aria-hidden="true">{initials}</span>
	{/if}
</div>

<style>
	.cover {
		position: relative;
		aspect-ratio: 1;
		width: 100%;
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: linear-gradient(135deg, hsl(var(--h) 45% 46%), hsl(calc(var(--h) + 40) 50% 30%));
		box-shadow: var(--shadow);
	}
	.round {
		border-radius: 50%;
	}
	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}
	.ph {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		color: rgba(255, 255, 255, 0.85);
		font-weight: 800;
		font-size: clamp(1rem, 22cqw, 3rem);
		letter-spacing: 0.02em;
		container-type: inline-size;
	}
</style>
