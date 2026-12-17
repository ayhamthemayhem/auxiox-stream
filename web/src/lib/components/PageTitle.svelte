<script lang="ts">
	// Names the page in the browser tab ("Hollow Coast · Auxiox"). Nothing is shown.
	import { title } from '#lib/stores/title.svelte.js';

	let { value }: { value: string | null | undefined } = $props();

	$effect(() => {
		const v = value ?? '';
		title.page = v;
		return () => {
			if (title.page === v) title.page = '';
		};
	});
</script>
