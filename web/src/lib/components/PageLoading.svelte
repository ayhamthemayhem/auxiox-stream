<script lang="ts">
	// A detail page on its way: the shape of what is coming (sleeve, title, spec line, rows)
	// in lifted ink, so nothing jumps when it lands. Still bars, no shimmer.
	let {
		label = 'Loading',
		sleeve = true,
		person = false
	}: {
		/** "Loading the album", for screen readers. */
		label?: string;
		/** A cover or portrait beside the title (pages without one pass false). */
		sleeve?: boolean;
		person?: boolean;
	} = $props();
</script>

<div class="loading" aria-busy="true" aria-label={label} role="status">
	<div class="head" class:bare={!sleeve}>
		{#if sleeve}<span class="sleeve" class:person></span>{/if}
		<div class="lines">
			<span class="title"></span>
			<span class="sub"></span>
			<span class="spec"></span>
			<span class="btns"></span>
		</div>
	</div>
	<div class="rows">
		{#each [62, 48, 70, 55, 40, 58] as w (w)}<span style:width="{w}%"></span>{/each}
	</div>
</div>

<style>
	/* Placeholders in the shapes they stand for: rounded bars, a sleeve, a disc for a person,
	   a pill for the buttons. */
	.loading span {
		display: block;
		border-radius: var(--r-xs);
		background: var(--bg-lift);
	}
	.head {
		display: grid;
		grid-template-columns: minmax(180px, 260px) 1fr;
		gap: 2rem;
		align-items: end;
	}
	.head.bare {
		grid-template-columns: 1fr;
	}
	.loading .sleeve {
		aspect-ratio: 1;
		border-radius: clamp(4px, 4.5%, 12px);
	}
	.loading .sleeve.person {
		border-radius: 50%;
	}
	.lines {
		display: grid;
		gap: 0.8rem;
	}
	.title {
		height: 3.2rem;
		width: 60%;
	}
	.sub {
		height: 1.1rem;
		width: 30%;
	}
	.spec {
		height: 0.85rem;
		width: 45%;
	}
	.loading .btns {
		height: 38px;
		width: 14rem;
		margin-top: 0.4rem;
		border-radius: var(--r-full);
	}
	.rows {
		display: grid;
		gap: 1.4rem;
		margin-top: 2.75rem;
	}
	.rows span {
		height: 0.9rem;
	}
	/* Phones: the sleeve row of the album page, cover at about 40% beside the title. */
	@media (max-width: 760px) {
		.head {
			grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
			gap: 1rem;
		}
		.head.bare {
			grid-template-columns: 1fr;
		}
		.title {
			height: 1.75rem;
			width: 90%;
		}
		.btns {
			width: 100%;
		}
	}
</style>
