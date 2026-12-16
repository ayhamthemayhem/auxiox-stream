<script lang="ts">
	// Lists of tracks (credits, works) know the edition, not the album: this page finds the
	// album and opens it at that edition.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, api, call } from '#lib/api/client.js';

	let error = $state<string | null>(null);
	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void open(id);
	});

	async function open(releaseId: string) {
		try {
			const r = await call(
				api.GET('/api/v1/library/releases/{id}', { params: { path: { id: releaseId } } })
			);
			const hash = page.url.hash;
			await goto(`/albums/${r.album.id}?edition=${r.id}${hash}`, { replace: true });
		} catch (e) {
			error =
				e instanceof ApiError && e.status === 404
					? 'This edition is no longer in the library.'
					: String(e);
		}
	}
</script>

<div class="page">
	<p class="muted">{error ?? 'Opening…'}</p>
</div>
