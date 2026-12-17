<script lang="ts">
	// One search box for everything (§6.10): results as you type (debounced 120 ms),
	// grouped by type, as an ARIA combobox (arrow keys, Enter, Escape).
	import { goto } from '$app/navigation';
	import { searchLibrary, type Schemas } from '#lib/api/client.js';
	import { loadError, plainError } from '#lib/load-error.js';
	import { canPlayHit, playHit } from '#lib/play.js';
	import { groupLabel, hitHref, hitWhy } from '#lib/search.js';
	import Cover from './Cover.svelte';
	import Icon from './Icon.svelte';

	let { id = 'search' }: { id?: string } = $props();

	let q = $state('');
	let groups = $state<Schemas['SearchGroup'][]>([]);
	let searched = $state('');
	let open = $state(false);
	let active = $state(-1);
	let error = $state<string | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	let controller: AbortController | null = null;

	interface Option {
		key: string;
		href: string;
		hit?: Schemas['SearchHit'];
		type?: string;
	}

	const allHref = $derived(`/search?q=${encodeURIComponent(q.trim())}`);
	const options = $derived<Option[]>([
		...groups.flatMap((g) =>
			g.hits.map((hit) => ({
				key: `${g.type}:${hit.id}`,
				href: hitHref(g.type, hit),
				hit,
				type: g.type
			}))
		),
		...(q.trim() ? [{ key: 'all', href: allHref }] : [])
	]);
	// Earlier results stay up while the next ones load.
	const expanded = $derived(open && !!q.trim() && !!searched);

	function oninput() {
		clearTimeout(timer);
		active = -1;
		const text = q.trim();
		if (!text) {
			controller?.abort();
			groups = [];
			searched = '';
			return;
		}
		timer = setTimeout(() => void run(text), 120);
	}

	async function run(text: string) {
		controller?.abort();
		const c = new AbortController();
		controller = c;
		try {
			const res = await searchLibrary(text, 5, c.signal);
			if (c.signal.aborted) return;
			groups = res.groups;
			error = null;
		} catch (e) {
			if (c.signal.aborted) return;
			// Earlier matches stay below the note, so a blip doesn't empty the list.
			error = plainError(loadError(e));
		}
		searched = text;
		open = true;
	}

	function close() {
		open = false;
		active = -1;
	}

	function reset() {
		close();
		q = '';
		groups = [];
		searched = '';
	}

	function choose(o: Option | undefined) {
		const href = o?.href ?? allHref;
		reset();
		void goto(href);
	}

	/** Shift+Enter, or the play square: plays an album or a track without opening it. */
	function play(o: Option | undefined) {
		if (!o?.hit || !o.type || !canPlayHit(o.type, o.hit)) return false;
		void playHit(o.type, o.hit);
		reset();
		return true;
	}

	function onkeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			if (!expanded) {
				open = true;
				return;
			}
			e.preventDefault();
			const n = options.length;
			if (!n) return;
			active = e.key === 'ArrowDown' ? (active + 1) % n : (active - 1 + n) % n;
			document.getElementById(`${id}-opt-${active}`)?.scrollIntoView({ block: 'nearest' });
		} else if (e.key === 'Enter') {
			if (!q.trim()) return;
			e.preventDefault();
			if (e.shiftKey && play(options[active])) return;
			choose(active >= 0 ? options[active] : undefined);
		} else if (e.key === 'Escape') {
			if (expanded) {
				e.preventDefault();
				close();
			} else q = '';
		}
	}

	const indexOf = (key: string) => options.findIndex((o) => o.key === key);
</script>

<div class="search" role="search">
	<label for={id} class="sr-only">Search the library</label>
	<span id="{id}-hint" class="sr-only">
		Enter opens a result; Shift and Enter plays an album or a track.
	</span>
	<span class="icon" aria-hidden="true"><Icon name="search" size={16} /></span>
	<input
		{id}
		class="input"
		type="search"
		placeholder="Search"
		autocomplete="off"
		spellcheck="false"
		role="combobox"
		aria-autocomplete="list"
		aria-expanded={expanded}
		aria-controls="{id}-results"
		aria-activedescendant={expanded && active >= 0 ? `${id}-opt-${active}` : undefined}
		aria-describedby="{id}-hint"
		bind:value={q}
		{oninput}
		{onkeydown}
		onfocus={() => (open = true)}
		onblur={close}
	/>
	<!-- pointerdown keeps the focus in the input so a click can follow the link. -->
	<div
		id="{id}-results"
		class="results"
		role="listbox"
		aria-label="Search results"
		hidden={!expanded}
		tabindex="-1"
		onpointerdown={(e) => e.preventDefault()}
	>
		{#if error}
			<div class="note small" role="alert">
				<strong class="err">Couldn’t search.</strong>
				<span class="muted">{error}</span>
				<button class="link" type="button" onclick={() => void run(q.trim())}>Try again</button>
			</div>
		{:else if !groups.length}
			<div class="note muted small">No matches</div>
		{/if}
		{#each groups as g (g.type)}
			<div class="group" role="group" aria-labelledby="{id}-g-{g.type}">
				<div class="gl" id="{id}-g-{g.type}">{groupLabel(g.type)}</div>
				{#each g.hits as hit (hit.id)}
					{@const i = indexOf(`${g.type}:${hit.id}`)}
					<a
						id="{id}-opt-{i}"
						class="opt"
						class:active={i === active}
						role="option"
						aria-selected={i === active}
						href={hitHref(g.type, hit)}
						tabindex="-1"
						onclick={(e) => {
							e.preventDefault();
							choose(options[i]);
						}}
					>
						{#if g.type === 'artist' || g.type === 'person' || g.type === 'release_group'}
							<span class="pic">
								<Cover
									id={hit.image_id}
									title={hit.name}
									size={64}
									person={g.type !== 'release_group'}
								/>
							</span>
						{/if}
						<span class="txt">
							<span class="name">{hit.name}</span>
							{#if hit.subtitle}<span class="sub small muted">{hit.subtitle}</span>{/if}
							{#if hitWhy(g.type, hit)}
								<span class="sub small faint">{hitWhy(g.type, hit)}</span>
							{/if}
						</span>
						{#if canPlayHit(g.type, hit)}
							<!-- For pointers; keyboards use Shift+Enter (the option stays one stop). -->
							<span
								class="play-sq"
								aria-hidden="true"
								onclick={(e) => {
									e.preventDefault();
									e.stopPropagation();
									play(options[i]);
								}}
							>
								<Icon name="playSolid" size={12} />
							</span>
						{/if}
					</a>
				{/each}
			</div>
		{/each}
		{#if q.trim()}
			{@const i = indexOf('all')}
			<a
				id="{id}-opt-{i}"
				class="opt all small"
				class:active={i === active}
				role="option"
				aria-selected={i === active}
				href={allHref}
				tabindex="-1"
				onclick={(e) => {
					e.preventDefault();
					choose(options[i]);
				}}
			>
				All results for “{q.trim()}”
			</a>
		{/if}
		<!-- The keys, in sight: screen readers get them from the input's description. -->
		{#if groups.length}
			<div class="keys small muted" aria-hidden="true">
				<span><kbd>↑</kbd><kbd>↓</kbd> choose</span>
				<span><kbd>Enter</kbd> open</span>
				<span><kbd>Shift</kbd><kbd>Enter</kbd> play</span>
			</div>
		{/if}
	</div>
</div>

<style>
	.search {
		position: relative;
	}
	.icon {
		position: absolute;
		left: 0.65rem;
		top: 50%;
		transform: translateY(-50%);
		color: var(--fg-muted);
		display: grid;
	}
	.input {
		padding: 0.5rem 0.6rem 0.5rem 2rem;
		border-radius: var(--r-md);
		font-size: 0.9rem;
	}
	.results {
		position: absolute;
		top: calc(100% + 6px);
		left: 0;
		width: min(380px, calc(100vw - 2rem));
		max-height: min(70vh, 520px);
		overflow-y: auto;
		border: 1px solid var(--edge);
		border-radius: var(--r-lg);
		background: var(--glass);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		box-shadow: var(--sheen), var(--shadow);
		padding: 0.35rem;
		z-index: 40;
		transform-origin: top left;
		animation: drop 200ms var(--ease-out);
	}
	@keyframes drop {
		from {
			opacity: 0;
			transform: translateY(-4px) scale(0.98);
		}
	}
	.results[hidden] {
		display: none;
	}
	.keys {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.9rem;
		margin-top: 0.35rem;
		padding: 0.5rem 0.5rem 0.2rem;
		border-top: 1px solid var(--rule);
	}
	kbd {
		margin-right: 0.25rem;
		padding: 0 0.3rem;
		border: 1px solid var(--fg-faint);
		font: inherit;
		font-size: 0.75rem;
		font-weight: 600;
	}
	/* Touch screens have no keys to press. */
	@media (hover: none) {
		.keys {
			display: none;
		}
	}
	.note {
		padding: 0.5rem 0.6rem;
	}
	.err {
		color: var(--danger);
		font-weight: 600;
	}
	.note .link {
		background: none;
		border: 0;
		padding: 0;
		cursor: pointer;
	}
	.gl {
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		font-weight: 700;
		color: var(--fg-muted);
		padding: 0.5rem 0.6rem 0.25rem;
	}
	.opt {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		min-width: 0;
	}
	.opt:hover,
	.opt.active {
		background: var(--bg-hover);
	}
	.opt.active {
		box-shadow: inset 0 0 0 1px var(--fg-faint);
	}
	.play-sq {
		flex: none;
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		margin-left: auto;
		background: var(--bg-lift);
		color: var(--fg);
		opacity: 0;
		cursor: pointer;
	}
	.opt:hover .play-sq,
	.opt.active .play-sq {
		opacity: 1;
	}
	.play-sq:hover {
		background: var(--primary-bg);
		color: var(--primary-fg);
	}
	@media (hover: none) {
		.play-sq {
			opacity: 1;
			width: 40px;
			height: 40px;
		}
	}
	.pic {
		width: 32px;
		flex-shrink: 0;
	}
	.txt {
		display: grid;
		min-width: 0;
	}
	.name,
	.sub {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name {
		font-weight: 600;
		font-size: 0.9rem;
	}
	.all {
		color: var(--fg);
		font-weight: 600;
		border-top: 1px solid var(--border);
		border-radius: 0 0 var(--r-sm) var(--r-sm);
		margin-top: 0.25rem;
		padding-top: 0.6rem;
	}
</style>
