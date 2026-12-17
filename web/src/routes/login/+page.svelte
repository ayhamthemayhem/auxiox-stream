<script lang="ts">
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { ApiError } from '#lib/api/client.js';
	import AuthCard from '#lib/components/AuthCard.svelte';
	import { session } from '#lib/stores/session.svelte.js';

	let username = $state('');
	let password = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			await session.login(username.trim(), password);
		} catch (err) {
			error =
				err instanceof ApiError && err.status === 429
					? 'Too many attempts. Wait a minute and try again.'
					: err instanceof ApiError && err.status === 401
						? 'Wrong username or password.'
						: String((err as Error).message);
		} finally {
			busy = false;
		}
	}
</script>

<PageTitle value="Sign in" />

<AuthCard title="Sign in" subtitle="Your music, from your own server.">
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
			Password
			<input
				class="input"
				type="password"
				bind:value={password}
				autocomplete="current-password"
				required
			/>
		</label>
		{#if error}<p class="error" role="alert">{error}</p>{/if}
		<button class="btn primary" type="submit" disabled={busy}>
			{busy ? 'Signing in…' : 'Sign in'}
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
