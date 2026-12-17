<script lang="ts">
	// The album cover; tapping it opens every image of the release: front, back, booklet,
	// medium (§6.7 header).
	import { imageUrl, type Schemas } from '#lib/api/client.js';
	import { capitalize, sourceName } from '#lib/format.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';

	let {
		cover,
		images,
		title
	}: { cover: string | null | undefined; images: Schemas['ImageInfo'][]; title: string } = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	let index = $state(0);

	// The cover shown in the header first, then the others in their order.
	const all = $derived.by(() => {
		const list = images.filter((im, i) => images.findIndex((x) => x.id === im.id) === i);
		const first = list.findIndex((im) => im.id === cover);
		if (first > 0) list.unshift(...list.splice(first, 1));
		return list;
	});
	const current = $derived(all[index] ?? all[0]);

	function open() {
		index = 0;
		dialog?.showModal();
	}

	function step(d: number) {
		if (all.length) index = (index + d + all.length) % all.length;
	}

	function onkeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowRight') step(1);
		else if (e.key === 'ArrowLeft') step(-1);
	}
</script>

{#if all.length}
	<button class="trigger" onclick={open} aria-label="Show all {all.length} images of {title}">
		<Cover id={cover ?? all[0].id} {title} size={512} />
		{#if all.length > 1}
			<span class="count small"><Icon name="image" size={14} /> {all.length}</span>
		{/if}
	</button>
{:else}
	<Cover id={cover} {title} size={512} />
{/if}

<dialog bind:this={dialog} class="gallery" aria-label="Images of {title}" {onkeydown}>
	{#if current}
		<div class="top">
			<div>
				<strong>{capitalize(current.kind)}</strong>
				<span class="small muted">
					· {index + 1} of {all.length} · {current.attribution ?? sourceName(current.source)}
					{#if current.license}· {current.license}{/if}
				</span>
				{#if current.comment}<div class="small muted">{current.comment}</div>{/if}
			</div>
			<button class="btn ghost" onclick={() => dialog?.close()} aria-label="Close">
				<Icon name="x" size={18} />
			</button>
		</div>
		<div class="stage">
			{#if all.length > 1}
				<button class="nav btn ghost" onclick={() => step(-1)} aria-label="Previous image">
					<Icon name="back" size={20} />
				</button>
			{/if}
			<img src={imageUrl(current.id, 1024)} alt="{capitalize(current.kind)} of {title}" />
			{#if all.length > 1}
				<button class="nav btn ghost next" onclick={() => step(1)} aria-label="Next image">
					<Icon name="back" size={20} />
				</button>
			{/if}
		</div>
		{#if all.length > 1}
			<div class="thumbs">
				{#each all as im, i (im.id)}
					<button
						class="thumb"
						class:on={i === index}
						aria-label="{capitalize(im.kind)} ({sourceName(im.source)})"
						aria-current={i === index}
						onclick={() => (index = i)}
					>
						<img src={imageUrl(im.id, 128)} alt="" />
						<span class="small">{capitalize(im.kind)}</span>
					</button>
				{/each}
			</div>
		{/if}
	{/if}
</dialog>

<style>
	.trigger {
		display: block;
		position: relative;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		cursor: zoom-in;
		border-radius: var(--radius-sm);
	}
	.trigger:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 3px;
	}
	.count {
		position: absolute;
		right: 0.5rem;
		bottom: 0.5rem;
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		padding: 0.15rem 0.5rem;
		border-radius: var(--r-full);
		background: rgba(0, 0, 0, 0.6);
		color: #fff;
		font-weight: 700;
	}
	.gallery {
		width: min(920px, calc(100vw - 2rem));
		max-height: calc(100vh - 2rem);
		padding: 1rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-xl);
		background: var(--glass-sheet);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		box-shadow: var(--sheen), var(--shadow);
		color: var(--fg);
	}
	.gallery[open] {
		animation: gallery-in var(--t-open) var(--ease-out);
	}
	.gallery::backdrop {
		background: rgba(0, 0, 0, 0.65);
		-webkit-backdrop-filter: blur(3px);
		backdrop-filter: blur(3px);
		animation: gallery-scrim 320ms cubic-bezier(0.22, 1, 0.36, 1);
	}
	@keyframes gallery-in {
		from {
			opacity: 0;
			transform: scale(0.96);
		}
	}
	@keyframes gallery-scrim {
		from {
			opacity: 0;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.gallery[open],
		.gallery::backdrop {
			animation: none;
		}
	}
	.top {
		display: flex;
		justify-content: space-between;
		align-items: start;
		gap: 1rem;
		margin-bottom: 0.75rem;
	}
	.stage {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
	}
	.stage img {
		max-width: 100%;
		max-height: 62vh;
		min-width: 0;
		object-fit: contain;
		border-radius: var(--radius-sm);
		background: var(--bg-sunken);
	}
	.nav {
		padding: 0.5rem;
		flex-shrink: 0;
	}
	.next :global(svg) {
		transform: rotate(180deg);
	}
	.thumbs {
		display: flex;
		gap: 0.5rem;
		overflow-x: auto;
		margin-top: 0.75rem;
	}
	.thumb {
		display: grid;
		gap: 0.2rem;
		justify-items: center;
		padding: 0.25rem;
		border: 2px solid transparent;
		border-radius: var(--radius-sm);
		background: none;
		cursor: pointer;
	}
	.thumb img {
		width: 64px;
		height: 64px;
		object-fit: cover;
		border-radius: calc(var(--r-sm) - 2px);
	}
	.thumb.on {
		border-color: var(--fg);
	}
</style>
