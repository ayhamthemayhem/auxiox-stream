<script lang="ts">
	// Links out from MusicBrainz URL relationships (§6.7 section 8).
	import type { Schemas } from '#lib/api/client.js';
	import { sourceName } from '#lib/format.js';
	import Icon from './Icon.svelte';

	let { links }: { links: Schemas['ExternalLink'][] } = $props();

	// Several entities can carry the same URL (release and release group).
	const unique = $derived(links.filter((l, i) => links.findIndex((x) => x.url === l.url) === i));
	// MusicBrainz links point at the album, the edition or the artist.
	function label(l: Schemas['ExternalLink']) {
		const name = sourceName(l.kind);
		if (l.kind !== 'musicbrainz') return name;
		if (l.url.includes('/release-group/')) return `${name} album`;
		if (l.url.includes('/release/')) return `${name} edition`;
		return name;
	}
	const host = (url: string) => {
		try {
			return new URL(url).host.replace(/^www\./, '');
		} catch {
			return url;
		}
	};
</script>

<ul class="links">
	{#each unique as l (l.url)}
		<li>
			<a class="ext" href={l.url} target="_blank" rel="noopener noreferrer">
				<span class="kind">{label(l)}</span>
				<span class="host small muted">{host(l.url)}</span>
				<Icon name="external" size={14} />
			</a>
		</li>
	{/each}
</ul>

<style>
	.links {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
	.ext {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.45rem 0.8rem;
		border: 1px solid var(--border);
		border-radius: var(--r-full);
		background: var(--bg-elev);
		font-weight: 600;
		font-size: 0.9rem;
	}
	.ext:hover {
		background: var(--bg-hover);
	}
	.ext:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.host {
		font-weight: 400;
	}
</style>
