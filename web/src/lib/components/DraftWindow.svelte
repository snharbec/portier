<script lang="ts">
	import { tick } from 'svelte';
	import { draftWindow } from '#lib/app.svelte.ts';

	let { id }: { id: string } = $props();
	const loaded = import('./Composer.svelte');
	let subject = $state('');
	let expanded = $state(false);
	let panel: HTMLElement;
	let toggle: HTMLButtonElement;

	function close() {
		draftWindow.id = null;
	}

	function minimize() {
		draftWindow.minimized = !draftWindow.minimized;
		if (draftWindow.minimized) toggle.focus();
	}

	$effect(() => {
		if (!draftWindow.minimized) {
			tick().then(() => panel?.querySelector<HTMLInputElement>('[role="combobox"]')?.focus());
		}
	});
</script>

<section class="dock" class:expanded class:minimized={draftWindow.minimized} bind:this={panel} aria-label="Draft window">
	<div class="titlebar">
		<button class="title" bind:this={toggle} aria-expanded={!draftWindow.minimized} aria-controls="draft-body"
			aria-label="{draftWindow.minimized ? 'Restore draft' : 'Minimize draft'}: {subject.trim() || 'New message'}"
			title={draftWindow.minimized ? 'Restore draft' : 'Minimize draft'} onclick={minimize}>
			<span>{subject.trim() || 'New message'}</span>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d={draftWindow.minimized ? 'M6 15l6-6 6 6' : 'M5 16h14'} /></svg>
		</button>
		{#if !draftWindow.minimized}
			<button class="resize" aria-label={expanded ? 'Reduce draft window' : 'Expand draft window'} onclick={() => (expanded = !expanded)}>
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d={expanded ? 'M9 4v5H4m11 11v-5h5' : 'M5 11V5h6m8 8v6h-6'} /></svg>
			</button>
		{/if}
	</div>
	<div id="draft-body" hidden={draftWindow.minimized}>
		{#await loaded}
			<p class="empty" aria-busy="true">Opening draft…</p>
		{:then { default: Composer }}
			<Composer {id} onclose={close} docked bind:subject />
		{:catch}
			<p class="empty"><a href="/compose/{id}" onclick={close}>Open draft on its own page</a></p>
		{/await}
	</div>
</section>

<style>
	.dock {
		position: fixed;
		z-index: var(--z-fab);
		bottom: 0;
		right: calc(var(--gutter) + env(safe-area-inset-right));
		width: min(36rem, 100vw - 2.5rem);
		max-height: calc(100dvh - 5rem);
		display: flex;
		flex-direction: column;
		background: var(--surface);
		border: 1px solid var(--line);
		border-bottom: 0;
		border-radius: var(--radius) var(--radius) 0 0;
		box-shadow: 0 6px 38px rgb(15 20 48 / 20%);
		--editor-height: 11rem;
	}
	.expanded { width: min(52rem, 100vw - 2.5rem); --editor-height: 35dvh; }
	.minimized { width: min(18rem, 100vw - 2.5rem); }
	.titlebar { display: flex; padding: 0.3rem; background: var(--paper); border-radius: inherit; }
	button {
		display: flex;
		align-items: center;
		justify-content: space-between;
		cursor: pointer;
		border: 0;
		border-radius: var(--control-radius);
		background: none;
		font-weight: 650;
		padding: 0.5rem 0.65rem;
	}
	button:hover { background: var(--hover); }
	.title { flex: 1; min-width: 0; gap: 1rem; }
	.title span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
	svg { flex: none; width: 1.1rem; height: 1.1rem; stroke: currentColor; stroke-width: 1.8; fill: none; }
	#draft-body { overflow-y: auto; overscroll-behavior: contain; }
	@media (max-width: 44rem) {
		.dock { right: 0; width: 100%; bottom: var(--tabs, 0px); max-height: calc(100dvh - var(--tabs, 0px) - 0.5rem); }
		.resize { display: none; }
		.minimized { width: calc(100% - 5.5rem); left: 0.5rem; bottom: calc(var(--tabs, 0px) + 1rem); }
	}
</style>
