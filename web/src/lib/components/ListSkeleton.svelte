<!-- Stands in for a ThreadList while it loads: the same rows, without words, so nothing jumps
     when the mail arrives. It does not move; a loading list is usually there within a moment. -->
<script lang="ts">
	let { rows = 6 }: { rows?: number } = $props();
</script>

<ul class="sheet" aria-busy="true" aria-label="Loading">
	{#each { length: rows }, i (i)}
		<li aria-hidden="true">
			<span class="avatar"></span>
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
	}
	li {
		display: flex;
		gap: 0.9rem;
		align-items: flex-start;
		padding: 0.85rem 1rem;
	}
	li + li {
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
		gap: 0.45rem;
		flex: 1;
		padding-top: 0.2rem;
	}
	.bar {
		height: 0.7rem;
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
</style>
