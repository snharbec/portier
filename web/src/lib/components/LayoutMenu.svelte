<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { layout, changeLayout } from '#lib/layout.svelte.ts';

	let { choose }: { choose: (choice: typeof app.split) => void } = $props();
	const densities = ['comfortable', 'standard', 'compact'] as const;
	const panes = [
		{ id: 'off', label: 'List only', path: 'M8 9h8M8 12h8M8 15h8' },
		{ id: 'beside', label: 'Beside', path: 'M10 5v14' },
		{ id: 'below', label: 'Below', path: 'M4 11h16' }
	] as const;
</script>

<button class="trigger" popovertarget="layout-options" aria-label="Layout" title="Layout">
	<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 5h18v14H3zM9 5v14M9 10h12" /></svg>
	<span>Layout</span>
</button>
<div id="layout-options" popover="auto" aria-label="Layout" role="group">
	<fieldset class="panes">
		<legend>Reading pane</legend>
		<div>
			{#each panes as pane}
				<button aria-pressed={app.split === pane.id} onclick={() => choose(pane.id)}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d={'M4 5h16v14H4z' + pane.path} /></svg>
					{pane.label}
				</button>
			{/each}
		</div>
	</fieldset>
	<fieldset>
		<legend>Conversation density</legend>
		{#each densities as density}
			<label><input type="radio" name="density" checked={layout.density === density}
				onchange={() => changeLayout({ density })} />{density}</label>
		{/each}
	</fieldset>
	<label><input type="checkbox" checked={layout.avatars} onchange={() => changeLayout({ avatars: !layout.avatars })} />Sender pictures</label>
</div>

<style>
	button, label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		border-radius: var(--control-radius);
		padding: 0.4rem 0.6rem;
		cursor: pointer;
	}
	button {
		background: none;
		border: 1px solid transparent;
		color: var(--ink-soft);
		font: 600 var(--small) var(--body);
	}
	svg {
		width: 1.25rem;
		height: 1.25rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.7;
		stroke-linejoin: round;
	}
	button:hover, label:hover { background: var(--hover); }
	button[aria-pressed='true'] {
		color: var(--important);
		background: var(--highlight);
		border-color: var(--important);
	}
	[popover] {
		inset: calc(var(--header-height, 57px) + 0.35rem) calc(1rem + env(safe-area-inset-right)) auto auto;
		margin: 0;
		width: min(18rem, 100vw - 2rem);
		max-height: calc(100dvh - var(--header-height, 57px) - 1rem);
		padding: 0.8rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		box-shadow: var(--shadow);
		background: var(--surface);
		color: var(--ink);
		font: 500 var(--ui)/1.5 var(--body);
	}
	fieldset {
		min-width: 0;
		border: 0;
		border-bottom: 1px solid var(--line);
		margin: 0 0 0.5rem;
		padding: 0 0 0.5rem;
	}
	legend { padding: 0.25rem 0.5rem; font-weight: 650; }
	.panes div { display: flex; gap: 0.25rem; }
	.panes button { flex: 1; flex-direction: column; white-space: nowrap; }
	fieldset label { text-transform: capitalize; }
	input { margin: 0; accent-color: var(--important); }
	@media (pointer: coarse) {
		button, label { min-height: 2.75rem; min-width: 2.75rem; }
	}
	@media (max-width: 44rem) {
		.trigger span, .panes { display: none; }
	}
</style>
