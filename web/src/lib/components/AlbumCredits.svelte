<script lang="ts">
	// Liner notes (§6.7 section 4): by role or by person, track ranges, studios with dates,
	// sources when asked ("Show sources"). Admins can hide and show credits after turning on
	// "Edit which credits show": switches, not hover, so no line moves under the pointer.
	import { api, call, type Schemas } from '#lib/api/client.js';
	import {
		creditDetails,
		creditHref,
		groupByPerson,
		groupByRole,
		roleName,
		sourceShort
	} from '#lib/credits.js';
	import { sourceName } from '#lib/format.js';
	import Icon from './Icon.svelte';

	type Credit = Schemas['CreditEntry'];

	let {
		credits,
		admin = false,
		onchange
	}: { credits: Credit[]; admin?: boolean; onchange?: () => void } = $props();

	let mode = $state<'role' | 'person'>('role');
	/** Where each credit comes from (MusicBrainz, Discogs, tags): one switch for all. */
	let showSources = $state(false);
	/** Admins: the hide and show buttons on every credit. */
	let editing = $state(false);
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);

	const byRole = $derived(groupByRole(credits));
	const byPerson = $derived(groupByPerson(credits));
	const hiddenCount = $derived(credits.filter((c) => c.hidden).length);

	async function setHidden(c: Credit, hidden: boolean) {
		busy = c.id;
		error = null;
		try {
			await call(
				api.PATCH('/api/v1/library/credits/{id}', {
					params: { path: { id: c.id } },
					body: { hidden }
				})
			);
			onchange?.();
		} catch (e) {
			error = String((e as Error).message ?? e);
		} finally {
			busy = null;
		}
	}
</script>

{#snippet sources(c: Credit)}
	{#if showSources}
		<span class="src">
			<span class="sr-only">Sources:</span>
			{#each c.sources as s (s)}<span class="srcb" title={sourceName(s)}>
					{sourceShort(s)}
				</span>{/each}
		</span>
	{/if}
{/snippet}

{#snippet adminButton(c: Credit, label: string)}
	{#if admin && editing}
		<button
			class="hide"
			disabled={busy === c.id}
			onclick={() => setHidden(c, !c.hidden)}
			aria-label="{c.hidden ? 'Show' : 'Hide'} credit: {label}"
			title={c.hidden ? 'Show this credit again' : 'Hide this credit'}
		>
			<Icon name={c.hidden ? 'eye' : 'eyeOff'} size={15} />
		</button>
	{/if}
{/snippet}

{#snippet details(c: Credit)}
	{@const d = creditDetails(c)}
	{#if d.length}<span class="det muted">({d.join(', ')})</span>{/if}{#if c.hidden}<span
			class="badge"
		>
			hidden
		</span>{/if}
{/snippet}

{#snippet who(c: Credit)}
	{@const href = creditHref(c)}
	<span class="who" class:off={c.hidden}>
		{#if href}<a class="link name" {href}>{c.name}</a>{:else}<span class="name">
				{c.name}
			</span>{/if}{@render details(c)}{@render sources(c)}{@render adminButton(
			c,
			`${roleName(c)}, ${c.name}`
		)}
	</span>
{/snippet}

<div class="bar">
	<div class="toggle" role="radiogroup" aria-label="Group credits">
		<button role="radio" aria-checked={mode === 'role'} onclick={() => (mode = 'role')}>
			By role
		</button>
		<button role="radio" aria-checked={mode === 'person'} onclick={() => (mode = 'person')}>
			By person
		</button>
	</div>
	<label class="check small">
		<input type="checkbox" bind:checked={showSources} />
		<span>Show sources</span>
	</label>
	{#if admin}
		<label class="check small">
			<input type="checkbox" bind:checked={editing} />
			<span>Edit which credits show</span>
		</label>
	{/if}
	{#if admin && hiddenCount}
		<span class="small muted">{hiddenCount} hidden (only admins see them)</span>
	{/if}
</div>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if mode === 'role'}
	<div class="cats">
		{#each byRole as g (g.category)}
			<section class="cat">
				<h3>{g.label}</h3>
				<ul>
					{#each g.roles as r (r.key)}
						<li class="line">
							<span class="role">{r.name}</span>
							<span class="dash" aria-hidden="true">—</span>
							<span class="people">
								{#each r.credits as c, i (c.id)}{@render who(c)}{#if i < r.credits.length - 1}<span
											class="sep"
										>
											,
										</span>{/if}{/each}
							</span>
						</li>
					{/each}
				</ul>
			</section>
		{/each}
	</div>
{:else}
	<ul class="persons">
		{#each byPerson as p (p.key)}
			<li class="line">
				{#if p.href}<a class="link role" href={p.href}>{p.name}</a>{:else}<span class="role">
						{p.name}
					</span>{/if}
				<span class="dash" aria-hidden="true">—</span>
				<span class="people">
					{#each p.credits as c, i (c.id)}
						<span class="who" class:off={c.hidden}>
							<span>{roleName(c)}</span>{@render details(c)}{@render sources(
								c
							)}{@render adminButton(c, `${roleName(c)}, ${c.name}`)}
						</span>{#if i < p.credits.length - 1}<span class="sep">;</span>{/if}
					{/each}
				</span>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.bar {
		display: flex;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
	}
	.toggle {
		display: inline-flex;
		padding: 3px;
		border-radius: var(--r-md);
		background: var(--bg-sunken);
	}
	.toggle button {
		border: 0;
		background: transparent;
		padding: 0.35rem 0.9rem;
		border-radius: var(--r-sm);
		font-weight: 600;
		font-size: 0.85rem;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.toggle button[aria-checked='true'] {
		background: var(--bg-lift);
		color: var(--fg);
		box-shadow:
			var(--sheen),
			0 1px 3px rgb(0 0 0 / 0.3);
	}
	.toggle button:focus-visible {
		outline: 2px solid var(--focus);
	}
	.cats {
		columns: 2 360px;
		column-gap: 2.5rem;
	}
	.cat {
		break-inside: avoid;
		margin-bottom: 1.25rem;
	}
	h3 {
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--fg-muted);
		margin-bottom: 0.4rem;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.line {
		padding: 0.2rem 0;
		line-height: 1.6;
	}
	.role {
		font-weight: 650;
	}
	.dash {
		color: var(--fg-faint);
		margin: 0 0.25rem;
	}
	.sep {
		margin-right: 0.3rem;
	}
	.who {
		display: inline;
		border-radius: 0;
	}
	.who.off {
		opacity: 0.5;
	}
	.who.off .name {
		text-decoration: line-through;
	}
	.det {
		font-size: 0.9rem;
		margin-left: 0.25em;
	}
	.badge {
		margin-left: 0.35em;
	}
	.src {
		margin-left: 0.4rem;
	}
	.check {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		color: var(--fg-muted);
		cursor: pointer;
	}
	.srcb {
		display: inline-block;
		font-size: 0.75rem;
		font-weight: 700;
		letter-spacing: 0.03em;
		padding: 0 0.35rem;
		margin-right: 0.2rem;
		border-radius: var(--r-xs);
		background: var(--bg-sunken);
		color: var(--fg-muted);
		vertical-align: 0.1em;
	}
	.hide {
		display: inline-grid;
		place-items: center;
		width: 1.6rem;
		margin-left: 0.15rem;
		height: 1.4rem;
		overflow: hidden;
		border: 0;
		background: none;
		color: var(--fg-muted);
		cursor: pointer;
		padding: 0;
		vertical-align: middle;
	}
	.hide:hover {
		color: var(--fg);
	}
	.hide:focus-visible {
		outline: 2px solid var(--focus);
		border-radius: var(--r-xs);
	}
</style>
