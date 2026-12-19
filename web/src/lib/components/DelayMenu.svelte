<script lang="ts">
	let {
		onpick, disabled = false, up = false, key = '', icon = false
	}: {
		onpick: (days: number) => void;
		disabled?: boolean;
		up?: boolean;
		key?: string;
		icon?: boolean;
	} = $props();

	const id = $props.id();
	const choices = [1, 2, 3, 7];
	let menu: HTMLDivElement;
	let trigger: HTMLButtonElement;
	let open = $state(false);

	// The browser's top layer escapes both the scrolling pane and transformed swipe rows.
	function position() {
		const box = trigger.getBoundingClientRect();
		const room = window.innerHeight - box.bottom;
		const above = (up || room < 230) && box.top > room;
		menu.style.left = `${Math.max(8, Math.min(box.left, window.innerWidth - 232))}px`;
		menu.style.top = above ? 'auto' : `${Math.max(8, box.bottom + 5)}px`;
		menu.style.bottom = above ? `${Math.max(8, window.innerHeight - box.top + 5)}px` : 'auto';
		menu.style.maxHeight = `${Math.max(100, (above ? box.top : room) - 12)}px`;
	}

	export function show() {
		if (!disabled) menu.showPopover();
	}

	function pick(days: number) {
		menu.hidePopover();
		onpick(days);
	}

	// A digit may arrive before the browser dispatches toggle and moves focus into the menu.
	$effect(() => {
		if (!open) return;
		window.addEventListener('keydown', onkeydown, true);
		return () => window.removeEventListener('keydown', onkeydown, true);
	});

	function onkeydown(event: KeyboardEvent) {
		if (event.ctrlKey || event.metaKey || event.altKey) return;
		const days = Number(event.key);
		if (choices.includes(days)) {
			event.preventDefault();
			event.stopPropagation();
			pick(days);
		}
	}
</script>

<div class="delay">
	<button class="btn small" class:icon bind:this={trigger} {disabled} popovertarget={id}
		title={key ? `Delay (${key})` : 'Delay'} aria-label="Delay" aria-expanded={open}>
		{#if icon}
			<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8"/><path d="M12 7v5l3 2" /></svg>
		{:else}Delay{/if}
	</button>
	<div {id} popover="auto" role="group" aria-label="Return to Home, unseen, at 7:00 in" bind:this={menu}
		onbeforetoggle={(event) => {
			open = event.newState === 'open';
			if (open) position();
		}}
		ontoggle={() => { if (open) menu.querySelector('button')?.focus(); }}>
		{#if open}
			<span>Back in Home, unseen, at 7:00 in</span>
			{#each choices as days}
				<button onclick={() => pick(days)}>{days} {days === 1 ? 'day' : 'days'}</button>
			{/each}
		{/if}
	</div>
</div>

<style>
	.delay { display: inline-flex; }
	.icon {
		justify-content: center;
		width: 1.9rem;
		height: 1.9rem;
		padding: 0;
		color: var(--ink-soft);
		border: 0;
	}
	svg { width: 1rem; height: 1rem; fill: none; stroke: currentColor; stroke-width: 1.8; }
	[popover] {
		inset: auto;
		margin: 0;
		width: 14rem;
		padding: 0.35rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		box-shadow: var(--shadow);
	}
	[popover] span {
		display: block;
		padding: 0.3rem 0.6rem 0.4rem;
		font-size: var(--small);
		color: var(--ink-soft);
	}
	[popover] button {
		display: block;
		width: 100%;
		padding: 0.5rem 0.6rem;
		border: 0;
		border-radius: var(--control-radius);
		background: none;
		text-align: left;
		font-weight: 600;
		cursor: pointer;
	}
	[popover] button:hover, [popover] button:focus-visible { background: var(--paper); }
</style>
