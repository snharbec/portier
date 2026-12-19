<script lang="ts">
	import type { Selection } from '#lib/selection.svelte.ts';

	let {
		selection,
		selected,
		total,
		onall,
		onnone
	}: {
		selection: Selection;
		/** How many of the shown mails are ticked, and how many are shown. */
		selected: number;
		total: number;
		onall: () => void;
		onnone: () => void;
	} = $props();

	const all = $derived(total > 0 && selected === total);
	const some = $derived(selected > 0 && selected < total);

	function onkeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && selection.active && !document.querySelector('dialog[open]')) selection.stop();
	}
</script>

<svelte:window {onkeydown} />

<div class="select-all">
	{#if selection.active}
		<label>
			<span class="pick">
				<input
					type="checkbox"
					checked={all}
					indeterminate={some}
					onchange={(event) => (event.currentTarget.checked ? onall() : onnone())}
				/>
			</span>
			{all ? 'Deselect all' : 'Select all'}
			<span class="muted">{selected ? `${selected} of ${total} selected` : `${total} shown`}</span>
		</label>
		<button class="btn small quiet" onclick={selection.stop}>Stop selecting</button>
	{:else}
		<button class="btn small start" onclick={selection.start}>Select</button>
		<span class="muted">{total} shown</span>
	{/if}
</div>

<style>
	.select-all,
	label {
		display: inline-flex;
		align-items: center;
		gap: 0.1rem 0.5rem;
	}
	.select-all {
		flex-wrap: wrap;
		min-height: 2.25rem;
		/* Lines the checkbox up with the row checkboxes inside the list's border. */
		margin: 0 0 0.35rem 1px;
		font-size: var(--small);
	}
	label { flex-wrap: wrap; }
	.start {
		background: transparent;
		border-color: transparent;
		color: var(--important);
		padding-inline: 0.3rem;
	}
	label {
		font-weight: 600;
		cursor: pointer;
	}
	.muted {
		font-weight: 400;
	}
	/* A phone: a thin line above the list, the count on the left and Select on the right, as in
	   the phone's own apps. */
	@media (max-width: 44rem) {
		.select-all {
			display: flex;
			justify-content: space-between;
			width: 100%;
			margin: 0 0 0.2rem;
			font-size: 0.85rem;
		}
		.start {
			order: 2;
			min-height: 0;
			padding: 0.2rem 0.2rem 0.2rem 0.8rem;
			border-color: transparent;
			background: none;
			color: var(--important);
		}
		.select-all > .muted {
			padding-left: 0.2rem;
		}
	}
</style>
