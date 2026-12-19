<script lang="ts">
	import type { Category } from '#lib/api.ts';
	import { categoryNames } from '#lib/app.svelte.ts';

	let {
		current = null,
		onpick,
		small = false,
		shortcuts = false
	}: { current?: Category | null; onpick: (category: Category) => void; small?: boolean; shortcuts?: boolean } = $props();

	const order: Category[] = ['important', 'feed', 'junk'];
	const keys = { important: 'I', feed: 'K', junk: 'J' };
</script>

<div class="choices" class:small>
	{#each order as category}
		<button class={category} aria-pressed={small ? current === category : undefined} onclick={() => onpick(category)}>
			{categoryNames[category]}
			{#if shortcuts}<kbd aria-hidden="true">{keys[category]}</kbd>{/if}
		</button>
	{/each}
</div>

<style>
	.choices {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
	button {
		--c: var(--important);
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 0.75rem;
		padding: 0.6rem 0.85rem;
		border: 1px solid transparent;
		border-radius: var(--control-radius);
		background: color-mix(in srgb, var(--c) 10%, var(--surface));
		color: var(--c);
		font-weight: 700;
		cursor: pointer;
	}
	.choices:not(.small) button { min-height: 2.75rem; }
	kbd {
		padding: 0.1rem 0.3rem;
		font: 550 0.75rem var(--body);
		border: 1px solid color-mix(in srgb, currentColor 45%, transparent);
		border-radius: 4px;
	}
	@media (max-width: 32rem) {
		.choices:not(.small) button { flex: 1 0 auto; font-size: var(--small); padding-inline: 0.5rem; }
		kbd { display: none; }
	}
	.small button {
		padding: 0.2rem 0.7rem;
		font-size: 0.85rem;
		border-color: var(--c);
	}
	button.feed {
		--c: var(--feed);
	}
	button.junk {
		--c: var(--junk);
	}
	button:hover,
	button[aria-pressed='true'] {
		background: var(--c);
		color: var(--surface);
	}
</style>
