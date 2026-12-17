<script lang="ts">
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { goto } from '$app/navigation';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Icon from '#lib/components/Icon.svelte';
	import { relativeTime } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { theme, type ThemeChoice } from '#lib/stores/theme.svelte.js';

	const SHORTCUTS: [string[], string][] = [
		[['Space'], 'Play or pause'],
		[['←', '→'], 'Back or forward 10 seconds'],
		[['Shift ←', 'Shift →'], 'Previous or next track'],
		[['M'], 'Mute or unmute'],
		[['/'], 'Search']
	];

	let devices = $state<Schemas['Device'][]>([]);
	let current = $state('');
	let next = $state('');
	let pwMessage = $state<{ ok: boolean; text: string } | null>(null);

	$effect(() => {
		void loadDevices();
	});

	async function loadDevices() {
		devices = await call(api.GET('/api/v1/devices'));
	}

	// Devices rename in place and ask before signing out, inside the page.
	let renaming = $state<string | null>(null);
	let newName = $state('');
	let confirming = $state<string | null>(null);
	let deviceError = $state<string | null>(null);

	function startRename(d: Schemas['Device']) {
		confirming = null;
		renaming = d.id;
		newName = d.name;
	}

	async function rename(e: SubmitEvent, d: Schemas['Device']) {
		e.preventDefault();
		const name = newName.trim();
		deviceError = null;
		try {
			if (name && name !== d.name)
				await call(
					api.PATCH('/api/v1/devices/{id}', { params: { path: { id: d.id } }, body: { name } })
				);
			renaming = null;
			await loadDevices();
		} catch (err) {
			deviceError = String((err as Error).message ?? err);
		}
	}

	async function revoke(d: Schemas['Device']) {
		deviceError = null;
		try {
			await call(api.DELETE('/api/v1/devices/{id}', { params: { path: { id: d.id } } }));
			confirming = null;
			if (d.current) return signOut();
			await loadDevices();
		} catch (err) {
			deviceError = String((err as Error).message ?? err);
		}
	}

	/** Arrow keys move the theme choice, as in any radio group. */
	function onThemeKey(e: KeyboardEvent, i: number) {
		const step =
			e.key === 'ArrowRight' || e.key === 'ArrowDown'
				? 1
				: e.key === 'ArrowLeft' || e.key === 'ArrowUp'
					? -1
					: 0;
		if (!step) return;
		e.preventDefault();
		const next = THEMES[(i + step + THEMES.length) % THEMES.length];
		theme.set(next.value);
		(e.currentTarget as HTMLElement).parentElement
			?.querySelector<HTMLElement>(`[data-theme="${next.value}"]`)
			?.focus();
	}

	async function changePassword(e: SubmitEvent) {
		e.preventDefault();
		pwMessage = null;
		try {
			await call(
				api.POST('/api/v1/auth/password', {
					body: { current_password: current, new_password: next }
				})
			);
			current = next = '';
			pwMessage = { ok: true, text: 'Password changed.' };
		} catch (err) {
			pwMessage = { ok: false, text: String((err as Error).message) };
		}
	}

	async function signOut() {
		await session.logout();
		void goto('/login');
	}

	const THEMES: { value: ThemeChoice; label: string }[] = [
		{ value: 'dark', label: 'Dark' },
		{ value: 'light', label: 'Light' },
		{ value: 'system', label: 'Match system' }
	];
</script>

<PageTitle value="Settings" />

<div class="page narrow">
	<div class="page-head">
		<div>
			<h1>Settings</h1>
			<p class="spec">Signed in as {session.me?.display_name} ({session.me?.username})</p>
		</div>
	</div>

	{#if session.isAdmin}
		<div class="tools">
			<a class="card admin-link" href="/admin">
				<Icon name="admin" />
				<div>
					<div class="strong">Administration</div>
					<div class="small muted">Library, scans, users and updates</div>
				</div>
			</a>
			<a class="card admin-link" href="/review">
				<Icon name="review" />
				<div>
					<div class="strong">Review matches</div>
					<div class="small muted">Albums Auxiox wasn’t sure about</div>
				</div>
			</a>
		</div>
	{/if}

	<section class="section">
		<h2>Appearance</h2>
		<div class="seg" role="radiogroup" aria-label="Theme">
			{#each THEMES as t, i (t.value)}
				<button
					role="radio"
					data-theme={t.value}
					aria-checked={theme.choice === t.value}
					tabindex={theme.choice === t.value ? 0 : -1}
					class:on={theme.choice === t.value}
					onclick={() => theme.set(t.value)}
					onkeydown={(e) => onThemeKey(e, i)}
				>
					{t.label}
				</button>
			{/each}
		</div>
	</section>

	<section class="section">
		<h2>Password</h2>
		<form class="card form" onsubmit={changePassword}>
			<label class="field">
				Current password
				<input
					class="input"
					type="password"
					bind:value={current}
					autocomplete="current-password"
					required
				/>
			</label>
			<label class="field">
				New password
				<input
					class="input"
					type="password"
					bind:value={next}
					autocomplete="new-password"
					minlength="8"
					required
				/>
			</label>
			{#if pwMessage}<p class:error={!pwMessage.ok} class:ok={pwMessage.ok}>
					{pwMessage.text}
				</p>{/if}
			<div><button class="btn primary" type="submit">Change password</button></div>
		</form>
	</section>

	<section class="section">
		<h2>Devices</h2>
		<p class="muted small">
			Every browser or app you signed in with. Sign out the ones you no longer use.
		</p>
		<div class="card devices">
			{#each devices as d (d.id)}
				<div class="device">
					{#if renaming === d.id}
						<form class="rename" onsubmit={(e) => rename(e, d)}>
							<label class="sr-only" for="device-{d.id}">Name of this device</label>
							<input
								id="device-{d.id}"
								class="input"
								maxlength="100"
								autocomplete="off"
								bind:value={newName}
							/>
							<button class="btn primary">Save</button>
							<button type="button" class="btn ghost" onclick={() => (renaming = null)}>
								Cancel
							</button>
						</form>
					{:else}
						<div class="who">
							<div class="strong">{d.name}</div>
							<div class="small muted">
								{#if d.current}<span class="badge accent">This device</span>{/if}
								Last seen {relativeTime(d.last_seen_at)}{d.last_ip ? ` · ${d.last_ip}` : ''}
							</div>
						</div>
						<div class="actions">
							{#if confirming === d.id}
								<span class="small">Sign out {d.current ? 'here' : 'there'}?</span>
								<button class="btn danger" onclick={() => revoke(d)}>Sign out</button>
								<button class="btn ghost" onclick={() => (confirming = null)}>Keep</button>
							{:else}
								<button class="btn ghost" onclick={() => startRename(d)}>Rename</button>
								<button
									class="btn ghost danger"
									onclick={() => {
										renaming = null;
										confirming = d.id;
									}}
								>
									Sign out
								</button>
							{/if}
						</div>
					{/if}
				</div>
			{/each}
		</div>
		{#if deviceError}<p class="error small" role="alert">{deviceError}</p>{/if}
	</section>

	<section class="section">
		<h2 id="shortcuts">Keyboard shortcuts</h2>
		<p class="muted small">They work anywhere except while you're typing in a field.</p>
		<dl class="card keys">
			{#each SHORTCUTS as [keys, what] (what)}
				<dt>
					{#each keys as k, i (k)}{#if i}<span class="faint or">or</span>{/if}<kbd>{k}</kbd>{/each}
				</dt>
				<dd>{what}</dd>
			{/each}
		</dl>
	</section>

	<section class="section">
		<h2>About</h2>
		<p class="muted small">
			Auxiox {live.serverVersion ?? ''} · signed in as {session.me?.username} ({session.me?.role})
		</p>
	</section>

	<section class="section">
		<button class="btn" onclick={signOut}><Icon name="logout" size={18} /> Sign out</button>
	</section>
</div>

<style>
	.narrow {
		max-width: 760px;
	}
	.keys {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.6rem 1.5rem;
		margin: 0.75rem 0 0;
	}
	.keys dt {
		white-space: nowrap;
	}
	.keys dd {
		margin: 0;
	}
	.or {
		margin: 0 0.4rem;
	}
	kbd {
		display: inline-block;
		min-width: 1.6rem;
		padding: 0.05rem 0.4rem;
		border: 1px solid var(--fg-faint);
		font: inherit;
		font-size: 0.85rem;
		font-weight: 600;
		text-align: center;
	}
	.strong {
		font-weight: 650;
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.admin-link {
		display: flex;
		align-items: center;
		gap: 1rem;
	}
	.admin-link:hover {
		border-color: var(--fg-faint);
	}
	.seg {
		display: inline-flex;
		padding: 3px;
		border-radius: 0;
		background: var(--bg-sunken);
	}
	.seg button {
		border: 0;
		background: transparent;
		padding: 0.4rem 1rem;
		border-radius: 0;
		cursor: pointer;
		font-weight: 600;
		color: var(--fg-muted);
	}
	.seg button.on {
		background: var(--bg-lift);
		color: var(--fg);
	}
	.form {
		display: grid;
		gap: 0.9rem;
		max-width: 420px;
	}
	.form p {
		margin: 0;
	}
	.ok {
		color: var(--ok);
	}
	.devices {
		padding: 0.25rem 1.25rem;
	}
	.device {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		padding: 0.8rem 0;
		border-bottom: 1px solid var(--border);
	}
	.device:last-child {
		border-bottom: 0;
	}
	.who {
		min-width: 0;
	}
	.who .badge {
		margin-right: 0.35rem;
	}
	.rename {
		display: flex;
		gap: 0.5rem;
		width: 100%;
	}
	.rename .input {
		flex: 1;
		min-width: 0;
	}
	.tools {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
		gap: 0.75rem;
	}
	@media (max-width: 760px) {
		.device {
			flex-wrap: wrap;
		}
	}
	.actions {
		display: flex;
		gap: 0.25rem;
	}
</style>
