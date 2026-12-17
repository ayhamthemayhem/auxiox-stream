<script lang="ts">
	// A sleeve: a rounded square resting on the page. Album art shows as it is; a person is
	// round, their photo printed in the house duotone (ink and violet) through a halftone
	// screen, the way a label prints every artist the same. Small, in lists, it prints in
	// plain grey: a column of violet discs would shout over the names. Without art the label
	// prints its own sleeve: the title in bold, or, too small for a title, its initials
	// (works, labels and studios); a person without a photo shows their initials.
	import { imageUrl } from '#lib/api/client.js';

	let {
		id,
		url = null,
		title = '',
		size = 256,
		person = false
	}: {
		id?: string | null;
		/** A served image URL, instead of an image ID. */
		url?: string | null;
		title?: string;
		size?: 64 | 128 | 256 | 512 | 1024;
		/** A person or group: duotone photo. */
		person?: boolean;
	} = $props();

	let failed = $state(false);
	const src = $derived(failed ? null : (url ?? imageUrl(id, size)));
	const larger = $derived(
		!url && size < 1024 ? imageUrl(id, (size * 2) as 128 | 256 | 512 | 1024) : null
	);

	const initials = $derived(
		title
			.split(/\s+/)
			.filter(Boolean)
			.slice(0, 2)
			.map((w) => [...w][0]?.toUpperCase())
			.join('')
	);
</script>

<div class="cover" class:person>
	{#if src}
		<img
			{src}
			srcset={larger ? `${src} 1x, ${larger} 2x` : undefined}
			alt=""
			loading="lazy"
			decoding="async"
			onerror={() => (failed = true)}
		/>
		{#if person}<span class="screen" aria-hidden="true"></span>{/if}
	{:else}
		<span class="sleeve" aria-hidden="true">
			<span class="t">{title}</span>
			<span class="i">{initials}</span>
		</span>
	{/if}
</div>

<style>
	/* The corner grows with the sleeve: 4px on a list thumb, 12px on a hero. */
	.cover {
		position: relative;
		aspect-ratio: 1;
		width: 100%;
		overflow: hidden;
		border-radius: var(--r-cover, clamp(4px, 4.5%, 12px));
		background: var(--bg-lift);
		box-shadow: var(--shadow-sleeve);
		container-type: inline-size;
	}
	.cover.person {
		border-radius: 50%;
	}
	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}
	.person img {
		filter: var(--duotone);
	}
	/* A hairline so dark sleeves keep their edge on the ink ground. */
	.cover::after {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: inherit;
		box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.06);
		pointer-events: none;
	}
	.sleeve {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: flex-end;
		padding: 9cqw;
		color: var(--fg-muted);
		font-weight: 700;
		line-height: 1.05;
		letter-spacing: -0.02em;
	}
	/* The duotone is printed through a fine halftone screen. */
	.screen {
		position: absolute;
		inset: 0;
		pointer-events: none;
		background: radial-gradient(circle, rgba(13, 12, 14, 0.45) 0.8px, transparent 1.15px) 0 0 / 4px
			4px;
	}
	@container (max-width: 95px) {
		.person img {
			filter: grayscale(1) contrast(1.08);
		}
		.screen {
			display: none;
		}
	}
	.t {
		font-size: clamp(0.75rem, 12cqw, 2.4rem);
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
	}
	.i {
		display: none;
		font-size: 34cqw;
	}
	/* A person without a photo: their initials, centred in the disc. */
	.person .sleeve {
		align-items: center;
		justify-content: center;
		padding: 0;
	}
	.person .t {
		display: none;
	}
	.person .i {
		display: block;
		font-size: 30cqw;
	}
	@container (max-width: 72px) {
		.sleeve {
			align-items: center;
			justify-content: center;
			padding: 0;
		}
		.t {
			display: none;
		}
		.i {
			display: block;
		}
	}
</style>
