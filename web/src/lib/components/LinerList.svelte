<script lang="ts">
	// A track's credits as a liner note prints them: what they did on the left, who did it on
	// the right, a rule between lines. The one layout for credits of a single track, in now
	// playing and under a tracklist row.
	import type { LinerRow } from '#lib/credits.js';

	let {
		rows,
		large = false,
		compact = false,
		onnavigate
	}: {
		rows: LinerRow[];
		/** Now playing on a wide screen: names at reading size, a wider label column. */
		large?: boolean;
		/** Under a tracklist row: tighter, and no rule after the last line (the row has one). */
		compact?: boolean;
		/** A name was followed (now playing closes itself). */
		onnavigate?: () => void;
	} = $props();
</script>

<dl class:large class:compact>
	{#each rows as row (row.key)}
		<div class="row">
			<dt>{row.label}</dt>
			<dd>
				<ul>
					{#each row.entries as e (e.key)}
						<li>
							{#if e.href}<a class="name" href={e.href} onclick={onnavigate}>
									{e.name}
								</a>{:else}<span class="name">{e.name}</span>{/if}
							{#if e.detail}<span class="muted detail">{e.detail}</span>{/if}
						</li>
					{/each}
				</ul>
			</dd>
		</div>
	{/each}
</dl>

<style>
	dl {
		margin: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 7.5rem minmax(0, 1fr);
		gap: 0.75rem;
		padding: 0.7rem 0;
		border-bottom: 1px solid var(--rule);
	}
	.compact .row {
		padding: 0.4rem 0;
	}
	.compact .row:last-child {
		border-bottom: 0;
	}
	dt {
		padding-top: 0.1rem;
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--fg-muted);
	}
	dd {
		margin: 0;
	}
	ul {
		display: grid;
		gap: 0.3rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: 0.5rem;
	}
	.name {
		font-weight: 550;
	}
	/* Links in the note carry the house rule: a faint underline at rest, full on hover. */
	a.name {
		color: inherit;
		text-decoration: underline;
		text-decoration-color: color-mix(in srgb, currentColor 35%, transparent);
		text-decoration-thickness: 1px;
		text-underline-offset: 0.2em;
		transition: text-decoration-color 0.15s;
	}
	a.name:hover {
		text-decoration-color: currentColor;
	}
	.detail {
		font-size: 0.85rem;
	}
	@media (min-width: 761px) {
		.large .row {
			grid-template-columns: 10rem minmax(0, 1fr);
			gap: 1.5rem;
			padding: 0.95rem 0;
		}
		.large dt {
			padding-top: 0.3rem;
		}
		.large .name {
			font-size: 1.1rem;
			font-weight: 600;
		}
	}
</style>
