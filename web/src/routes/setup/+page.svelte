<script lang="ts">
	import PageTitle from '#lib/components/PageTitle.svelte';
	import AuthCard from '#lib/components/AuthCard.svelte';
	import { session } from '#lib/stores/session.svelte.js';

	let username = $state('');
	let displayName = $state('');
	let password = $state('');
	let confirm = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		if (password.length < 8) return (error = 'Use at least 8 characters for the password.');
		if (password !== confirm) return (error = 'The passwords do not match.');
		busy = true;
		try {
			await session.setup(username.trim(), password, displayName.trim() || undefined);
		} catch (err) {
			error = String((err as Error).message);
		} finally {
			busy = false;
		}
	}
</script>

<PageTitle value="Set up" />

<AuthCard title="Welcome to Auxiox" subtitle="Create the administrator account to get started.">
	<form onsubmit={submit} class="form">
		<label class="field">
			Username
			<input
				class="input"
				bind:value={username}
				autocomplete="username"
				autocapitalize="none"
				required
			/>
		</label>
		<label class="field">
			<span>Display name <span class="faint">(optional)</span></span>
			<input class="input" bind:value={displayName} autocomplete="name" />
		</label>
		<label class="field">
			Password
			<input
				class="input"
				type="password"
				bind:value={password}
				autocomplete="new-password"
				required
			/>
		</label>
		<label class="field">
			Confirm password
			<input
				class="input"
				type="password"
				bind:value={confirm}
				autocomplete="new-password"
				required
			/>
		</label>
		{#if error}<p class="error" role="alert">{error}</p>{/if}
		<button class="btn primary" type="submit" disabled={busy}>
			{busy ? 'Creating…' : 'Create account'}
		</button>
	</form>
</AuthCard>

<style>
	.form {
		display: grid;
		gap: 0.9rem;
	}
	.btn {
		justify-content: center;
		padding: 0.65rem;
	}
	.error {
		margin: 0;
	}
</style>
