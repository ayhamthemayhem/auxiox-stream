<script lang="ts">
	// The play queue: what is playing and where it came from (Q-002), what comes next, and
	// what already played. Next-up rows reorder by dragging their handle or with the arrow
	// keys on it, and come out with ×. A row plays when chosen.
	import { tick } from 'svelte';
	import { count, duration, formatLine, longDuration } from '#lib/format.js';
	import { keyMove, sortable } from '#lib/sortable.js';
	import { player } from '#lib/stores/player.svelte.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';
	import Playing from './Playing.svelte';

	let {
		onnavigate,
		nowPlaying = true
	}: {
		/** A link inside was followed (closes the sheet). */
		onnavigate?: () => void;
		/** Show the current track at the top (the full now-playing screen already does). */
		nowPlaying?: boolean;
	} = $props();

	let list: HTMLOListElement | undefined = $state();
	let announce = $state('');

	const upcoming = $derived(player.queue.slice(player.index + 1));
	const played = $derived(player.queue.slice(0, Math.max(0, player.index)));
	const upcomingMs = $derived(upcoming.reduce((n, t) => n + (t.length_ms ?? 0), 0));

	async function move(from: number, to: number, focus = false) {
		const t = upcoming[from];
		player.move(player.index + 1 + from, player.index + 1 + to);
		announce = `Moved ${t?.title ?? 'the track'} to position ${to + 1} of ${upcoming.length}.`;
		if (!focus) return;
		await tick();
		list?.querySelector<HTMLElement>(`[data-index="${to}"] [data-handle]`)?.focus();
	}

	function onhandlekey(e: KeyboardEvent, i: number) {
		const to = keyMove(e, i, upcoming.length);
		if (to !== null) void move(i, to, true);
	}

	/** The toast says what came out and offers Undo. */
	function remove(i: number) {
		player.remove(player.index + 1 + i);
	}
</script>

{#if player.current}
	{@const t = player.current}
	{#if nowPlaying}<section class="now" aria-label="Playing now">
			<div class="row current">
				<span class="cover"><Cover id={t.cover_image_id} title={t.release_title} size={64} /></span>
				<div class="text">
					<span class="name">{t.title}</span>
					<span class="small muted line">{t.artist_credit ?? ''}</span>
					{#if formatLine(t.file)}<span class="fmt small">{formatLine(t.file)}</span>{/if}
				</div>
				{#if !player.failed}<span class="bars"><Playing /></span>{/if}
			</div>
			{#if player.context}
				<p class="from small muted">
					Playing from
					{#if player.context.href}
						<a class="link" href={player.context.href} onclick={() => onnavigate?.()}>
							{player.context.label}
						</a>
					{:else}{player.context.label}{/if}
				</p>
			{/if}
		</section>{/if}

	<section class="next" aria-labelledby="next-up">
		<div class="head">
			<div>
				<h3 id="next-up">Next up</h3>
				{#if upcoming.length}
					<p class="spec">
						{count(upcoming.length, 'track')} · {longDuration(upcomingMs)}
					</p>
				{/if}
			</div>
			{#if upcoming.length}
				<button class="btn ghost small" onclick={() => player.clearUpcoming()}>Clear</button>
			{/if}
		</div>
		{#if upcoming.length}
			<ol
				class="list"
				bind:this={list}
				use:sortable={{ onmove: (from, to) => void move(from, to) }}
			>
				{#each upcoming as u, i (i)}
					<li data-index={i}>
						<button
							class="handle"
							data-handle
							aria-label="Move {u.title}: use the arrow keys"
							onkeydown={(e) => onhandlekey(e, i)}
						>
							<Icon name="grip" size={18} stroke={2.6} />
						</button>
						<button class="pick" onclick={() => player.jump(player.index + 1 + i)}>
							<span class="cover">
								<Cover id={u.cover_image_id} title={u.release_title} size={64} />
							</span>
							<span class="text">
								<span class="name">{u.title}</span>
								<span class="small muted line">{u.artist_credit ?? ''}</span>
							</span>
							<span class="small muted tabular">{duration(u.length_ms)}</span>
						</button>
						<button
							class="remove"
							onclick={() => remove(i)}
							aria-label="Remove {u.title} from the queue"
						>
							<Icon name="x" size={16} />
						</button>
					</li>
				{/each}
			</ol>
		{:else}
			<p class="empty small muted">
				Nothing after this track. Choose Play next or Add to queue in any track's ⋯ menu.
			</p>
		{/if}
	</section>

	{#if played.length}
		<details class="played">
			<summary class="small">Played · {played.length}</summary>
			<ol class="list">
				{#each played as p, i (i)}
					<li>
						<span class="handle-space"></span>
						<button class="pick" onclick={() => player.jump(i)}>
							<span class="cover">
								<Cover id={p.cover_image_id} title={p.release_title} size={64} />
							</span>
							<span class="text">
								<span class="name">{p.title}</span>
								<span class="small muted line">{p.artist_credit ?? ''}</span>
							</span>
							<span class="small muted tabular">{duration(p.length_ms)}</span>
						</button>
					</li>
				{/each}
			</ol>
		</details>
	{/if}
	<p class="sr-only" role="status">{announce}</p>
{:else}
	<p class="empty small muted">Nothing is playing.</p>
{/if}

<style>
	.now {
		padding: 1rem 1.25rem 0.75rem;
		border-bottom: 1px solid var(--rule);
	}
	.row {
		display: grid;
		grid-template-columns: 48px minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.85rem;
	}
	.cover {
		width: 48px;
		display: block;
	}
	.text {
		display: grid;
		min-width: 0;
	}
	.name,
	.line {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name {
		font-weight: 600;
	}
	.current .name {
		color: var(--accent-ink);
	}
	.fmt {
		color: var(--accent-ink);
		font-weight: 500;
	}
	.from {
		margin: 0.75rem 0 0;
	}
	.next {
		padding: 1rem 0 0.5rem;
	}
	.head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 1rem;
		padding: 0 0.75rem 0.5rem 1.25rem;
	}
	.head h3 {
		font-size: 1rem;
	}
	.head .spec {
		margin: 0.15rem 0 0;
	}
	.btn.small {
		min-height: 32px;
		padding: 0 0.6rem;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.list li {
		display: grid;
		grid-template-columns: 36px minmax(0, 1fr) 36px;
		align-items: center;
		padding: 0 0.5rem 0 0.4rem;
		border-radius: var(--r-md);
		transition: transform 0.15s;
	}
	/* The row in hand lifts off the glass. */
	.list li:global(.dragging) {
		position: relative;
		z-index: 1;
		transition: none;
		background: var(--bg-lift);
		box-shadow: var(--sheen), var(--shadow);
	}
	.handle,
	.remove {
		display: grid;
		place-items: center;
		width: 36px;
		height: 44px;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--fg-faint);
		cursor: grab;
	}
	.handle {
		touch-action: none;
	}
	.remove {
		cursor: pointer;
	}
	.handle:hover,
	.remove:hover {
		color: var(--fg);
	}
	.pick {
		display: grid;
		grid-template-columns: 40px minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.75rem;
		min-height: 52px;
		padding: 0.3rem 0.4rem;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		text-align: left;
		cursor: pointer;
	}
	.pick .cover {
		width: 40px;
	}
	/* Hover only where there is a pointer: on touch it would stick after the tap. */
	@media (hover: hover) {
		.pick:hover {
			background: var(--bg-hover);
		}
	}
	.empty {
		margin: 0;
		padding: 0.25rem 1.25rem 1rem;
	}
	.played {
		border-top: 1px solid var(--rule);
		padding: 0.5rem 0 1rem;
	}
	.played summary {
		padding: 0.5rem 1.25rem;
		font-weight: 600;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.handle-space {
		width: 36px;
	}
</style>
