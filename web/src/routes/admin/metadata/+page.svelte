<script lang="ts">
	// Metadata sources (§6.1, SRC-001): switches and status per source, API keys (write
	// only: the page shows where a value comes from, never the value), unmapped roles
	// (CR-003) and the matching runs.
	import BackLink from '#lib/components/BackLink.svelte';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import Icon from '#lib/components/Icon.svelte';
	import { percent, relativeTime, sourceName } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { ask } from '#lib/stores/confirm.svelte.js';

	let data = $state<Schemas['MetadataAdmin'] | null>(null);
	let error = $state<string | null>(null);
	let message = $state<string | null>(null);
	let busy = $state<string | null>(null);
	let secrets = $state<Record<string, string>>({});

	$effect(() => {
		void live.libraryVersion;
		if (session.isAdmin) void load();
	});

	async function load() {
		try {
			data = await call(api.GET('/api/v1/admin/metadata'));
			error = null;
		} catch (e) {
			error =
				e instanceof ApiError && e.status === 403 ? 'Only admins can see this page.' : String(e);
		}
	}

	async function run(label: string, f: () => Promise<string | void>) {
		busy = label;
		message = null;
		try {
			message = (await f()) || null;
		} catch (e) {
			message = String((e as Error).message ?? e);
		} finally {
			busy = null;
		}
	}

	const toggle = (s: Schemas['SourceInfo'], enabled: boolean) =>
		run(`source:${s.source}`, async () => {
			data = await call(
				api.PUT('/api/v1/admin/metadata/sources/{source}', {
					params: { path: { source: s.source } },
					body: { enabled }
				})
			);
		});

	const saveSecret = (e: SubmitEvent, s: Schemas['SecretInfo']) => {
		e.preventDefault();
		const value = secrets[s.name]?.trim();
		if (!value) return;
		return run(`secret:${s.name}`, async () => {
			data = await call(
				api.PUT('/api/v1/admin/metadata/secrets/{name}', {
					params: { path: { name: s.name } },
					body: { value }
				})
			);
			secrets[s.name] = '';
			return `${label(s.name)} saved.`;
		});
	};

	const clearSecret = (s: Schemas['SecretInfo']) =>
		run(`secret:${s.name}`, async () => {
			const go = await ask({
				title: `Remove the ${label(s.name)}?`,
				body: 'Sources that need it stop until a key is added again. Metadata already fetched stays.',
				confirm: 'Remove key',
				danger: true
			});
			if (!go) return;
			data = await call(
				api.PUT('/api/v1/admin/metadata/secrets/{name}', {
					params: { path: { name: s.name } },
					body: { value: null }
				})
			);
			return `${label(s.name)} removed.`;
		});

	const runNow = () =>
		run('run', async () => {
			await call(api.POST('/api/v1/admin/metadata/run'));
			return 'Matching and enrichment started.';
		});

	const rematch = (onlyUnmatched: boolean) =>
		run('rematch', async () => {
			const go = await ask({
				title: onlyUnmatched ? 'Match the unmatched albums again?' : 'Match every album again?',
				body: onlyUnmatched
					? 'Every album without a match goes back to the matcher. Decisions people made stay.'
					: 'Every album goes back to the matcher, which can change what it is matched to. Decisions people made stay. This can take a while.',
				confirm: onlyUnmatched ? 'Match unmatched' : 'Match everything'
			});
			if (!go) return;
			const r = await call(
				api.POST('/api/v1/admin/metadata/rematch', { body: { only_unmatched: onlyUnmatched } })
			);
			return `${r.count} albums queued for matching.`;
		});

	const refreshAll = () =>
		run('refresh', async () => {
			const go = await ask({
				title: 'Refresh every matched album?',
				body: 'Every matched album is fetched again from the sources. Fields edited here are kept. This can take a while and uses the sources’ request limits.',
				confirm: 'Refresh all'
			});
			if (!go) return;
			await call(api.POST('/api/v1/admin/metadata/refresh'));
			return 'Refresh started.';
		});

	const SECRET_LABELS: Record<string, string> = {
		discogs_token: 'Discogs token',
		acoustid_api_key: 'AcoustID API key',
		acoustid_user_key: 'AcoustID user key',
		lastfm_api_key: 'Last.fm API key'
	};
	const label = (name: string) => SECRET_LABELS[name] ?? name.replace(/_/g, ' ');
	const ORIGIN: Record<string, string> = {
		settings: 'Set here',
		config: 'From the config file',
		unset: 'Not set'
	};
</script>

<PageTitle value="Metadata sources" />

{#if session.loaded && !session.isAdmin}
	<div class="page narrow">
		<div class="page-head">
			<div>
				<h1>Metadata sources</h1>
				<p class="spec">For the admins of this server</p>
			</div>
		</div>
		<div class="card">
			<h2>Only admins can change metadata sources</h2>
			<p class="muted">Ask an admin of this server to turn a source on or off.</p>
			<a class="btn" href="/">Go to Home</a>
		</div>
	</div>
{:else}
	<div class="page narrow">
		<BackLink href="/admin" label="Administration" />
		<div class="page-head">
			<div>
				<h1>Metadata sources</h1>
				<p class="spec">
					{#if data}
						{data.sources.filter((s) => s.enabled).length} of {data.sources.length} sources active{data.offline
							? ' · offline mode'
							: ''}
					{/if}
				</p>
			</div>
			<a class="btn ghost" href="/review"><Icon name="review" size={18} /> Review matches</a>
		</div>
		{#if error}<p class="error" role="alert">{error}</p>{/if}
		{#if message}<p class="note" role="status">{message}</p>{/if}

		{#if data}
			{@const p = data.progress}
			<section class="section first" aria-labelledby="h-match">
				<h2 id="h-match">Matching</h2>
				<div class="card">
					<div class="row">
						<div>
							<div class="strong">{p.text}</div>
							<div class="small muted">
								{p.review} to review · {p.unmatched} unmatched · {p.not_on_musicbrainz} not on MusicBrainz
								· {p.pending} queued for matching · {p.enrich_pending} being enriched
							</div>
							<div class="small muted">
								Accepted automatically from {percent(data.auto_accept_threshold)}, sent to review
								from {percent(data.review_threshold)}
							</div>
						</div>
					</div>
					<div class="actions">
						<button
							class="btn primary"
							onclick={runNow}
							disabled={!!busy || data.offline}
							aria-describedby={data.offline ? 'offline-why' : undefined}
						>
							<Icon name="search" size={16} /> Match new albums now
						</button>
						<button
							class="btn"
							onclick={() => rematch(true)}
							disabled={!!busy || data.offline}
							aria-describedby={data.offline ? 'offline-why' : undefined}
						>
							<Icon name="review" size={16} /> Rematch unmatched
						</button>
						<button
							class="btn"
							onclick={() => rematch(false)}
							disabled={!!busy || data.offline}
							aria-describedby={data.offline ? 'offline-why' : undefined}
						>
							Rematch all
						</button>
						<button
							class="btn"
							onclick={refreshAll}
							disabled={!!busy || data.offline}
							aria-describedby={data.offline ? 'offline-why' : undefined}
						>
							<Icon name="refresh" size={16} /> Refresh all
						</button>
					</div>
					{#if data.offline}
						<p id="offline-why" class="small muted why">
							Off while the server is in offline mode: matching needs the sources. Set
							<code>offline = false</code> under <code>[metadata]</code> in
							<code>auxiox.toml</code> and restart to turn them back on.
						</p>
					{/if}
				</div>
			</section>

			<section class="section" aria-labelledby="h-sources">
				<h2 id="h-sources">Sources</h2>
				<div class="card tight">
					<table class="list sources">
						<thead>
							<tr>
								<th>Source</th><th>Status</th><th class="num">Requests</th><th class="num">
									Cached
								</th><th>On</th>
							</tr>
						</thead>
						<tbody>
							{#each data.sources as s (s.source)}
								<tr>
									<td class="strong name">{sourceName(s.source)}</td>
									<td class="status">
										{#if s.enabled}
											<span class="badge ok">active</span>
										{:else if s.switched_off}
											<span class="badge">switched off here</span>
										{:else if s.off_in_config}
											<span class="badge">off in the config file</span>
										{:else if s.needs_key}
											<span class="badge">needs a key</span>
										{:else}
											<span class="badge">not available</span>
										{/if}
										{#if s.needs_key && !s.switched_off && !s.off_in_config}
											<div class="small muted">
												<a class="link" href="#h-keys">Add it under API keys</a>
											</div>
										{:else if s.reason}<div class="small muted">{s.reason}</div>{/if}
										{#if s.last_error}
											<div class="small error">
												{s.last_error}{#if s.last_error_at}
													· {relativeTime(s.last_error_at)}{/if}
											</div>
										{/if}
									</td>
									<td class="num tabular" data-label="requests">
										{s.requests.toLocaleString()}
									</td>
									<td class="num tabular" data-label="cached">
										{s.cache_hits.toLocaleString()}
									</td>
									<td class="on">
										<input
											type="checkbox"
											role="switch"
											class="switch"
											checked={!s.switched_off && !s.off_in_config && !s.needs_key}
											disabled={s.off_in_config || s.needs_key || !!busy}
											aria-label="Use {sourceName(s.source)}"
											title={s.off_in_config
												? 'Switched off in the config file'
												: s.needs_key
													? 'Add its key under API keys first'
													: undefined}
											onchange={(e) => toggle(s, e.currentTarget.checked)}
										/>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>

			<section class="section" aria-labelledby="h-keys">
				<h2 id="h-keys">API keys</h2>
				<p class="small muted">
					Keys are stored encrypted and never shown again. A key set here replaces the one in the
					config file; remove it to use the config file's again.
				</p>
				<div class="card keys">
					{#each data.secrets as s (s.name)}
						<form class="key" onsubmit={(e) => saveSecret(e, s)}>
							<div class="kl">
								<label class="strong" for="secret-{s.name}">{label(s.name)}</label>
								<div class="small muted">
									<span class="badge" class:accent={s.origin === 'settings'}>
										{ORIGIN[s.origin] ?? s.origin}
									</span>
									<code>{s.config_key}</code>
									{#if s.updated_at}· changed {relativeTime(s.updated_at)}{/if}
								</div>
							</div>
							<input
								id="secret-{s.name}"
								class="input"
								type="password"
								autocomplete="off"
								placeholder={s.origin === 'unset' ? 'Enter a key' : 'Enter a new key to replace it'}
								bind:value={secrets[s.name]}
							/>
							<button class="btn" type="submit" disabled={!!busy || !secrets[s.name]?.trim()}>
								Save
							</button>
							{#if s.origin === 'settings'}
								<button
									class="btn ghost danger"
									type="button"
									onclick={() => clearSecret(s)}
									disabled={!!busy}
								>
									Remove
								</button>
							{/if}
						</form>
					{/each}
				</div>
			</section>

			<section class="section" aria-labelledby="h-roles">
				<h2 id="h-roles">Unmapped roles</h2>
				<p class="small muted">
					Credit roles the sources use that Auxiox does not know yet. They show as written under
					“Other”.
				</p>
				<div class="card tight">
					<table class="list">
						<thead>
							<tr>
								<th>Role as written</th><th>Source</th><th class="num">Credits</th><th>
									Example
								</th><th>Last seen</th>
							</tr>
						</thead>
						<tbody>
							{#each data.unmapped_roles as r (r.source + r.role_raw)}
								<tr>
									<td class="strong">{r.role_raw}</td>
									<td>{sourceName(r.source)}</td>
									<td class="num tabular">{r.count}</td>
									<td class="small muted">{r.example ?? ''}</td>
									<td class="small muted">{relativeTime(r.last_seen)}</td>
								</tr>
							{:else}
								<tr><td colspan="5" class="muted">Every role is mapped.</td></tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>
		{:else if !error}
			<p class="muted">Loading…</p>
		{/if}
	</div>
{/if}

<style>
	.narrow {
		max-width: 960px;
	}
	.first {
		margin-top: 0;
	}
	.note {
		margin: 0 0 1rem;
	}
	.strong {
		font-weight: 650;
	}
	.row {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: center;
		margin-top: 1rem;
	}
	.why {
		margin: 0.6rem 0 0;
		max-width: 40rem;
	}
	.tight {
		padding: 0.25rem 0.75rem 0.5rem;
		overflow-x: auto;
	}
	.num {
		text-align: right;
	}
	/* Phones: each source is a row of its own (name and switch, status under them, then the
	   counts), not a table that scrolls sideways and hides its switches. */
	@media (max-width: 600px) {
		.sources thead {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
		.sources,
		.sources tbody {
			display: block;
		}
		.sources tr {
			display: flex;
			flex-wrap: wrap;
			align-items: center;
			gap: 0.3rem 0.75rem;
			padding: 0.75rem 0;
			border-bottom: 1px solid var(--rule);
		}
		.sources tr:last-child {
			border-bottom: 0;
		}
		.sources td {
			padding: 0;
			border: 0;
		}
		.sources .name {
			flex: 1;
		}
		.sources .on {
			order: 1;
		}
		.sources .status {
			order: 2;
			flex-basis: 100%;
		}
		.sources .num {
			order: 3;
			font-size: 0.85rem;
			color: var(--fg-muted);
		}
		.sources .num::after {
			content: ' ' attr(data-label);
		}
	}
	.badge.ok {
		color: var(--ok);
	}
	.switch {
		appearance: none;
		width: 2.4rem;
		height: 1.4rem;
		border-radius: var(--r-full);
		background: var(--bg-sunken);
		border: 1px solid var(--border);
		position: relative;
		cursor: pointer;
		transition: background 0.15s;
		margin: 0;
	}
	.switch::after {
		content: '';
		position: absolute;
		top: 2px;
		left: 2px;
		width: calc(1.4rem - 6px);
		height: calc(1.4rem - 6px);
		border-radius: 50%;
		background: var(--fg-muted);
		transition:
			transform 0.15s,
			background-color 0.15s;
	}
	.switch:checked {
		background: var(--fg);
		border-color: var(--fg);
	}
	.switch:checked::after {
		transform: translateX(1rem);
		background: var(--bg);
	}
	.switch:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.switch:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.keys {
		display: grid;
		gap: 1rem;
	}
	.key {
		display: grid;
		grid-template-columns: minmax(12rem, 1fr) minmax(10rem, 1.2fr) auto auto;
		gap: 0.6rem;
		align-items: center;
	}
	.kl .small {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
		margin-top: 0.2rem;
	}
	@media (max-width: 760px) {
		.key {
			grid-template-columns: 1fr auto;
		}
		.kl {
			grid-column: 1 / -1;
		}
	}
</style>
