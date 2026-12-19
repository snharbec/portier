<script lang="ts">
	import { tick } from 'svelte';
	import type { Command } from '#lib/commands.svelte.ts';

	let { items }: { items: Command[] } = $props();
	let dialog: HTMLDialogElement;
	let field: HTMLInputElement;
	let list: HTMLDivElement;
	let open = $state(false);
	let query = $state('');
	let index = $state(0);
	const matches = $derived.by(() => {
		if (!open) return [];
		if (!query.trim()) return items;
		const words = query.toLowerCase().trim().split(/\s+/);
		return items.filter((item) => {
			const text = `${item.label} ${item.group}`.toLowerCase();
			return words.every((word) => text.includes(word));
		});
	});

	export async function show() {
		open = true;
		query = '';
		index = 0;
		await tick();
		dialog.showModal();
		list.scrollTop = 0;
		field.focus();
	}

	function choose(item: Command) {
		dialog.close();
		item.run();
	}

	function onkeydown(event: KeyboardEvent) {
		if (event.isComposing) return;
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
			event.preventDefault();
			event.stopPropagation();
			dialog.close();
			return;
		}
		if (!matches.length) return;
		if (event.key === 'Enter') {
			event.preventDefault();
			if (!event.repeat && matches[index]) choose(matches[index]);
			return;
		}
		if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
		event.preventDefault();
		index = (index + (event.key === 'ArrowUp' ? -1 : 1) + matches.length) % matches.length;
		list.children[index]?.scrollIntoView({ block: 'nearest' });
	}
</script>

<dialog bind:this={dialog} aria-label="Command palette" onclose={() => (open = false)}>
	<div class="input-row">
		<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6l6 6-6 6M13 18h7" /></svg>
		<input bind:this={field} bind:value={query} role="combobox" aria-label="Find a command" placeholder="Find a command"
			aria-autocomplete="list" aria-expanded="true" aria-controls="command-list" aria-activedescendant={matches[index] ? `cmd-${index}` : undefined}
			oninput={() => { index = 0; list.scrollTop = 0; }} {onkeydown} autocomplete="off" spellcheck="false" />
		<button class="btn small quiet" onclick={() => dialog.close()} aria-label="Close command palette">Close</button>
	</div>
	<div bind:this={list} role="listbox" id="command-list" aria-label="Commands">
		{#each matches as item, i}
			<button role="option" id="cmd-{i}" aria-selected={index === i} tabindex="-1" onclick={() => choose(item)}>
				<span class="group">{item.group}</span>
				<span>{item.label}</span>
				{#if item.key}<kbd>{item.key}</kbd>{/if}
			</button>
		{/each}
	</div>
	{#if !matches.length}<p role="status">No matching commands</p>{/if}
	<footer class="keys">↑ ↓ Navigate <span>Enter Choose</span> <span>Esc Close</span></footer>
</dialog>

<style>
	dialog {
		width: min(34rem, 100vw - 1.5rem);
		margin: min(14dvh, 7rem) auto auto;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		box-shadow: var(--shadow);
		background: var(--surface);
		color: var(--ink);
	}
	.input-row, footer { display: flex; align-items: center; gap: 0.65rem; padding: 0.7rem 1rem; }
	.input-row { border-bottom: 1px solid var(--line); }
	.input-row:focus-within { border-color: var(--important); }
	svg { width: 1.3rem; height: 1.3rem; fill: none; stroke: var(--important); stroke-width: 2; stroke-linecap: round; }
	input { min-width: 0; flex: 1; font-size: 1rem; background: none; border: 0; outline: none; }
	[role='listbox'] { padding: 0.45rem; max-height: min(23rem, 60dvh); overflow-y: auto; overscroll-behavior: contain; }
	[role='option'] {
		width: 100%;
		display: grid;
		grid-template-columns: 6.5rem 1fr auto;
		align-items: center;
		gap: 0.65rem;
		padding: 0.6rem 0.75rem;
		text-align: left;
		overflow-wrap: anywhere;
		background: none;
		border: 0;
		border-radius: var(--control-radius);
		cursor: pointer;
		font-weight: 550;
	}
	[role='option']:hover { background: var(--hover); }
	[role='option'][aria-selected='true'] { background: var(--highlight); color: var(--important); }
	.group, kbd, footer, p { font: 500 var(--small) var(--body); color: var(--ink-soft); }
	kbd { padding: 0.12rem 0.35rem; background: var(--surface); border: 1px solid var(--line); border-radius: 4px; }
	footer { border-top: 1px solid var(--line); gap: 1.25rem; }
	p { text-align: center; margin: 1.25rem; }
	@media (max-width: 32rem) {
		[role='option'] { grid-template-columns: 5rem 1fr; min-height: 2.75rem; }
		kbd, footer { display: none; }
	}
</style>
