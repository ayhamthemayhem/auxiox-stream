<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Icon from '#lib/components/Icon.svelte';
	import { relativeTime } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { theme, type ThemeChoice } from '#lib/stores/theme.svelte.js';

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

	async function rename(d: Schemas['Device']) {
		const name = prompt('Device name', d.name)?.trim();
		if (!name || name === d.name) return;
		await call(
			api.PATCH('/api/v1/devices/{id}', { params: { path: { id: d.id } }, body: { name } })
		);
		await loadDevices();
	}

	async function revoke(d: Schemas['Device']) {
		if (!confirm(`Sign out "${d.name}"?`)) return;
		await call(api.DELETE('/api/v1/devices/{id}', { params: { path: { id: d.id } } }));
		if (d.current) return signOut();
		await loadDevices();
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

<div class="page narrow">
	<div class="page-head">
		<div>
			<h1>Settings</h1>
			<p class="spec">Signed in as {session.me?.display_name} ({session.me?.username})</p>
		</div>
		<button class="btn" onclick={signOut}><Icon name="logout" size={18} /> Sign out</button>
	</div>

	{#if session.isAdmin}
		<a class="card admin-link" href="/admin">
			<Icon name="admin" />
			<div>
				<div class="strong">Administration</div>
				<div class="small muted">Library, scans, users and updates</div>
			</div>
		</a>
	{/if}

	<section class="section">
		<h2>Appearance</h2>
		<div class="seg" role="radiogroup" aria-label="Theme">
			{#each THEMES as t (t.value)}
				<button
					role="radio"
					aria-checked={theme.choice === t.value}
					class:on={theme.choice === t.value}
					onclick={() => theme.set(t.value)}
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
					<div>
						<div class="strong">
							{d.name}
							{#if d.current}<span class="badge accent">This device</span>{/if}
						</div>
						<div class="small muted">
							Last seen {relativeTime(d.last_seen_at)}{d.last_ip ? ` · ${d.last_ip}` : ''}
						</div>
					</div>
					<div class="actions">
						<button class="btn ghost" onclick={() => rename(d)}>Rename</button>
						<button class="btn ghost danger" onclick={() => revoke(d)}>Sign out</button>
					</div>
				</div>
			{/each}
		</div>
	</section>

	<section class="section">
		<h2>About</h2>
		<p class="muted small">
			Auxiox {live.serverVersion ?? ''} · signed in as {session.me?.username} ({session.me?.role})
		</p>
	</section>
</div>

<style>
	.narrow {
		max-width: 760px;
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
	.actions {
		display: flex;
		gap: 0.25rem;
	}
</style>
