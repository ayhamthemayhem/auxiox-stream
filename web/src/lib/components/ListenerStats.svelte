<script lang="ts">
	// Global listener numbers, labelled with the source and the date fetched (§6.7 section 6).
	import type { Schemas } from '#lib/api/client.js';
	import { relativeTime, sourceName } from '#lib/format.js';

	let { stats }: { stats: Schemas['ListenerStat'][] } = $props();
</script>

<ul class="stats">
	{#each stats as s (s.source)}
		<li class="card stat">
			<div class="nums">
				<div>
					<span class="n tabular">{s.listeners != null ? s.listeners.toLocaleString() : '—'}</span>
					<span class="small muted">listeners</span>
				</div>
				<div>
					<span class="n tabular">{s.plays != null ? s.plays.toLocaleString() : '—'}</span>
					<span class="small muted">plays</span>
				</div>
			</div>
			<div class="small muted">{sourceName(s.source)} · fetched {relativeTime(s.fetched_at)}</div>
		</li>
	{/each}
</ul>

<style>
	.stats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
	}
	.stat {
		display: grid;
		gap: 0.4rem;
		padding: 0.8rem 1rem;
		min-width: 220px;
	}
	.nums {
		display: flex;
		gap: 1.25rem;
	}
	.n {
		font-size: 1.25rem;
		font-weight: 750;
		margin-right: 0.25rem;
	}
</style>
