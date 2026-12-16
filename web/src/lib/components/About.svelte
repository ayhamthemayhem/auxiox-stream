<script lang="ts">
	// A Wikipedia (or other) description with its source and licence line (§6.7 "About").
	import type { Schemas } from '#lib/api/client.js';
	import { relativeTime, sourceName } from '#lib/format.js';

	let { descriptions }: { descriptions: Schemas['Description'][] } = $props();
	const d = $derived(descriptions[0]);
	let expanded = $state(false);
	const long = $derived((d?.text.length ?? 0) > 480);
	const textId = $props.id();
</script>

{#if d}
	<div class="about">
		<p id={textId} class="text" class:clamped={long && !expanded}>{d.text}</p>
		{#if long}
			<button
				class="more link small"
				aria-expanded={expanded}
				aria-controls={textId}
				onclick={() => (expanded = !expanded)}
			>
				{expanded ? 'Show less' : 'Read more'}
			</button>
		{/if}
		<p class="source small muted">
			From
			{#if d.source_url}
				<a class="link" href={d.source_url} target="_blank" rel="noopener noreferrer">
					{sourceName(d.source)}
				</a>
			{:else}
				{sourceName(d.source)}
			{/if}
			{#if d.license}· text available under {d.license}{/if}
			· fetched {relativeTime(d.fetched_at)}
			{#if d.source_url}
				· <a class="link" href={d.source_url} target="_blank" rel="noopener noreferrer">
					Read more on {sourceName(d.source)}
				</a>
			{/if}
		</p>
	</div>
{/if}

<style>
	.text {
		margin: 0;
		max-width: 75ch;
		white-space: pre-line;
		line-height: 1.6;
	}
	.clamped {
		display: -webkit-box;
		-webkit-line-clamp: 5;
		line-clamp: 5;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.more {
		border: 0;
		background: none;
		padding: 0;
		margin-top: 0.35rem;
		color: var(--fg);
		font-weight: 600;
		text-decoration: underline;
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
		cursor: pointer;
	}
	.source {
		margin: 0.6rem 0 0;
	}
	.source a {
		color: var(--fg);
	}
</style>
