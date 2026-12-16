<script lang="ts">
	// Genres first (MusicBrainz, then Discogs styles and file tags), then Last.fm and
	// ListenBrainz tags, each with its weight and source (§6.7 section 5).
	import type { Schemas } from '#lib/api/client.js';
	import { sourceName } from '#lib/format.js';

	let { genres, tags }: { genres: Schemas['WeightedTag'][]; tags: Schemas['WeightedTag'][] } =
		$props();

	function bySource(list: Schemas['WeightedTag'][]) {
		const out: { source: string; tags: Schemas['WeightedTag'][] }[] = [];
		for (const t of list) {
			let g = out.find((x) => x.source === t.source);
			if (!g) out.push((g = { source: t.source, tags: [] }));
			g.tags.push(t);
		}
		return out;
	}
	const rows = $derived([
		...bySource(genres).map((g) => ({ ...g, kind: 'Genres' })),
		...bySource(tags).map((g) => ({ ...g, kind: 'Tags' }))
	]);
	const max = (list: Schemas['WeightedTag'][]) => Math.max(1, ...list.map((t) => t.weight));
	const weight = (w: number) => (Number.isInteger(w) ? String(w) : w.toFixed(2));
</script>

<dl class="tags">
	{#each rows as row (row.kind + row.source)}
		{@const top = max(row.tags)}
		<dt class="small muted">{row.kind} · {sourceName(row.source)}</dt>
		<dd>
			<ul>
				{#each row.tags as t (t.name)}
					<li class="tag" style:--w={0.35 + (0.65 * t.weight) / top}>
						<span>{t.name}</span>
						<span class="w tabular" title="Weight">{weight(t.weight)}</span>
					</li>
				{/each}
			</ul>
		</dd>
	{/each}
</dl>

<style>
	.tags {
		display: grid;
		grid-template-columns: minmax(8rem, auto) 1fr;
		gap: 0.6rem 1rem;
		margin: 0;
		align-items: baseline;
	}
	dd {
		margin: 0;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.tag {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.2rem 0.4rem 0.2rem 0.7rem;
		border-radius: 999px;
		font-size: 0.88rem;
		font-weight: 600;
		background: color-mix(in srgb, var(--accent) calc(var(--w) * 18%), var(--bg-sunken));
	}
	.w {
		font-size: 0.72rem;
		color: var(--fg-muted);
		background: var(--bg-elev);
		border-radius: 999px;
		padding: 0 0.4rem;
	}
	@media (max-width: 760px) {
		.tags {
			grid-template-columns: 1fr;
			gap: 0.3rem;
		}
		dd {
			margin-bottom: 0.5rem;
		}
	}
</style>
