<script lang="ts">
	// Releases on a label (with catalogue numbers) or made at a studio (with what was done
	// there) (PER-005).
	import type { Schemas } from '#lib/api/client.js';
	import { partialDate } from '#lib/format.js';
	import Cover from './Cover.svelte';

	let { releases }: { releases: Schemas['EntityRelease'][] } = $props();
</script>

<ul class="releases">
	{#each releases as r (r.release_id)}
		<li class:out={!r.in_library}>
			<a class="rel" href="/albums/{r.album_id}?edition={r.release_id}">
				<span class="thumb"><Cover id={r.cover_image_id} title={r.title} size={64} /></span>
				<span class="txt">
					<span class="t">{r.title}</span>
					<span class="small muted">
						{r.artist_credit ?? ''}{r.date ? ` · ${partialDate(r.date)}` : ''}
					</span>
				</span>
			</a>
			<span class="small muted what">
				{#if r.catalog_number}<span class="cat tabular">{r.catalog_number}</span>{/if}
				{#if r.roles.length}{r.roles.join(', ')}{/if}
				{#if !r.in_library}<span class="badge">Not in your library</span>{/if}
			</span>
		</li>
	{:else}
		<li class="muted">No releases in the library.</li>
	{/each}
</ul>

<style>
	/* Capped, so a catalogue number stays near its title on a wide screen. */
	.releases {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
		max-width: 52rem;
	}
	li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.35rem 0.5rem;
		border-radius: var(--radius-sm);
	}
	li:hover {
		background: var(--bg-hover);
	}
	/* Not in the library: said by the badge; the text steps down a token (still readable),
	   only the picture fades. */
	li.out .t {
		color: var(--fg-muted);
	}
	li.out .txt .small {
		color: var(--fg-faint);
	}
	li.out .thumb {
		opacity: 0.5;
	}
	.rel {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-width: 0;
	}
	.thumb {
		width: 44px;
		flex-shrink: 0;
	}
	.txt {
		display: grid;
		min-width: 0;
	}
	.t {
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.rel:hover .t {
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
	}
	.what {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		flex-shrink: 0;
	}
	.cat {
		white-space: nowrap;
		color: var(--fg-muted);
		letter-spacing: 0.02em;
	}
	@media (max-width: 760px) {
		li {
			flex-direction: column;
			align-items: start;
			gap: 0.2rem;
		}
		.what {
			padding-left: calc(44px + 0.75rem);
		}
	}
</style>
