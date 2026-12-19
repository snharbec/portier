<!-- Stands in for a ThreadList while it loads: the same rows, without words, so nothing jumps
     when the mail arrives. It does not move; a loading list is usually there within a moment. -->
<script lang="ts">
	import { page } from '$app/state';
	import { densityOf, layout } from '#lib/layout.svelte.ts';
	let { rows = 6 }: { rows?: number } = $props();
</script>

<ul class="sheet {densityOf(page.url.pathname)}" aria-busy="true" aria-label="Loading">
	{#each { length: rows }, i (i)}
		<li aria-hidden="true">
			{#if layout.avatars}<span class="avatar"></span>{/if}
			<span class="main">
				<span class="bar who"></span>
				<span class="bar subject"></span>
				<span class="bar snippet"></span>
			</span>
		</li>
	{/each}
</ul>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		/* The same container as ThreadList, so the rows switch to one line at the same width. */
		container: list / inline-size;
	}
	li {
		display: flex;
		gap: 0.9rem;
		align-items: flex-start;
		padding: 0.65rem 1rem;
	}
	.compact li { padding-block: 0.35rem; min-height: 2.25rem; }
	.compact .avatar { width: 24px; height: 24px; }
	.compact .snippet { display: none; }
	.comfortable li { padding-block: 0.95rem; }
	.comfortable .bar { margin-block: 0.32rem; }
	.compact .bar { margin-block: 0.23rem; }
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(20rem, 100%), 1fr));
		gap: 0.8rem;
		border: 0;
		background: none;
	}
	.cards li {
		min-height: 9rem;
		padding: 1rem;
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: var(--radius);
	}
	.cards .avatar { width: 28px; height: 28px; }
	ul:not(.cards) li + li {
		border-top: 1px solid var(--line);
	}
	.avatar {
		flex: none;
		width: 36px;
		height: 36px;
		border-radius: 50%;
		background: var(--line);
	}
	.main {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	/* Each bar sits in a line as tall as a line of text, so a row is as tall as a real one. */
	.bar {
		height: 0.7rem;
		margin-block: 0.27rem;
		border-radius: 999px;
		background: var(--line);
	}
	.who {
		width: 30%;
	}
	.subject {
		width: 65%;
	}
	.snippet {
		width: 85%;
		opacity: 0.6;
	}
	li:nth-child(2n) .who {
		width: 22%;
	}
	li:nth-child(3n) .subject {
		width: 50%;
	}
	/* Wide lists show a conversation on one line: sender, subject, snippet. */
	@container list (min-width: 52rem) {
		li { align-items: center; }
		ul:not(.comfortable, .cards) .main {
			display: flex;
			gap: 0.75rem;
		}
		.who,
		li:nth-child(2n) .who {
			flex: 0 0 13rem;
			width: auto;
		}
		.subject,
		li:nth-child(3n) .subject {
			flex: 0 1 30%;
			width: auto;
		}
		li:nth-child(3n) .subject {
			flex-basis: 22%;
		}
		.snippet {
			flex: 1 1 0;
			width: auto;
		}
	}
</style>
