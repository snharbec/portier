<script lang="ts">
	import { beforeNavigate } from '$app/navigation';
	import { onDestroy } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { api, type Category, type ScreenerEntry } from '#lib/api.ts';
	import { app, categoryNames, classify, notify } from '#lib/app.svelte.ts';
	import ScreenerCard from '#lib/components/ScreenerCard.svelte';

	let entries = $state<ScreenerEntry[] | null>(null);
	let loadError = $state('');
	let decisionError = $state('');
	let left = false;
	let retry = $state(0);
	let focused = $state(true);
	const KEY = 'emscreen.screener.mode';
	try {
		focused = localStorage.getItem(KEY) !== 'list';
	} catch {
		// Focus mode is also the default without storage.
	}

	function setMode(focus: boolean) {
		focused = focus;
		try {
			localStorage.setItem(KEY, focus ? 'focus' : 'list');
		} catch {
			// The choice lasts until the page is closed.
		}
	}

	$effect(() => {
		app.tick;
		retry;
		let stale = false;
		api.get<ScreenerEntry[]>('/screener')
			.then((list) => {
				if (stale) return;
				entries = list;
				loadError = '';
			})
			.catch((e) => { if (!stale) loadError = e.message; });
		return () => { stale = true; };
	});

	// Assigning a sender can trigger forwarding or a move on the mail server. Keep the
	// latest choice local during Undo rather than trying to reverse those side effects.
	type Decision = { entry: ScreenerEntry; category: Category };
	let pending = $state<Decision | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	const saving = new SvelteSet<number>();
	let completed = $state(0);
	const waiting = $derived((entries ?? []).filter((entry) => entry.id !== pending?.entry.id && !saving.has(entry.id)));
	const reviewed = $derived(completed + saving.size + Number(!!pending));
	const total = $derived(reviewed + waiting.length);

	async function commit() {
		clearTimeout(timer);
		if (!pending) return;
		const { entry, category } = pending;
		pending = null;
		saving.add(entry.id);
		try {
			await classify(entry.id, category);
			completed++;
			entries = entries?.filter((item) => item.id !== entry.id) ?? null;
		} catch (e) {
			const message = `Could not file ${entry.address}: ${(e as Error).message}`;
			if (left) notify(message);
			else decisionError = message;
		} finally {
			saving.delete(entry.id);
		}
	}

	function decide(entry: ScreenerEntry, category: Category) {
		decisionError = '';
		commit();
		pending = { entry, category };
		timer = setTimeout(commit, 4000);
	}

	function undo() {
		clearTimeout(timer);
		pending = null;
	}

	beforeNavigate(({ willUnload, to, from, cancel }) => {
		if (willUnload && (pending || saving.size)) cancel();
		else if (to?.route.id !== from?.route.id) commit();
	});
	onDestroy(() => {
		left = true;
		clearTimeout(timer);
	});

	const keys: Record<string, Category> = { i: 'important', k: 'feed', j: 'junk' };
	function onkeydown(event: KeyboardEvent) {
		if (event.defaultPrevented || event.isComposing || event.altKey || event.repeat ||
			document.querySelector('dialog[open], :popover-open') ||
			(event.target as Element).closest('input, textarea, select, [contenteditable="true"]')) return;
		if (event.metaKey || event.ctrlKey) {
			if (pending && event.key === 'z' && !event.shiftKey) {
				event.preventDefault();
				undo();
			}
			return;
		}
		if (waiting.length && keys[event.key]) {
			event.preventDefault();
			decide(waiting[0], keys[event.key]);
		}
	}
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="screener" class:focused>
	<div class="page-head">
		<h1>Screener</h1>
		<div class="modes" role="group" aria-label="Review mode">
			<button aria-pressed={focused} onclick={() => setMode(true)}>Focus</button>
			<button aria-pressed={!focused} onclick={() => setMode(false)}>List</button>
		</div>
		<p class="keep">Choose where each sender’s mail belongs. They won’t be notified.</p>
	</div>

	{#if decisionError}<p class="error" role="alert">{decisionError}</p>{/if}
	{#if loadError}
		<p class="error" role="alert">{loadError} <button class="btn small" onclick={() => retry++}>Retry</button></p>
	{/if}
	{#if entries === null}
		{#if !loadError}<p class="empty" aria-busy="true">Loading senders…</p>{/if}
	{:else}
		{#if total}
			<div class="progress">
				<strong aria-live="polite">{waiting.length} waiting</strong>
				<span>{reviewed} of {total} reviewed</span>
				<progress aria-label="Senders reviewed" value={reviewed} max={total}></progress>
			</div>
		{/if}
		{#if !waiting.length}
			<div class="empty sheet">
				<strong>{pending || saving.size ? 'Finishing review…' : 'Nobody is waiting'}</strong>
				{#if !pending && !saving.size}Every sender in your inbox has a place.{/if}
				<p><a class="btn" href="/">Go to Home</a></p>
			</div>
		{:else}
			{#each focused ? waiting.slice(0, 1) : waiting as entry, index (entry.id)}
				{#key entry.message_id}
					<ScreenerCard {entry} {focused} first={index === 0} onpick={(category) => decide(entry, category)} />
				{/key}
			{/each}
		{/if}
		{#if pending}
			<div class="decision" role="status" data-screening-undo>
				<span>{pending.entry.address} → <strong>{categoryNames[pending.category]}</strong></span>
				<button class="btn small" onclick={undo} title="Undo (Ctrl or Cmd + Z)">Undo</button>
			</div>
		{/if}
	{/if}
</div>

<style>
	.screener { max-width: 54rem; margin-inline: auto; }
	.error { overflow-wrap: anywhere; }
	.focused { max-width: 44rem; }
	.modes {
		grid-column: 2;
		grid-row: 1;
		justify-self: end;
		display: flex;
		padding: 0.2rem;
		border-radius: var(--radius);
		border: 1px solid var(--line);
		background: var(--surface);
	}
	.modes button {
		padding: 0.35rem 0.8rem;
		border-radius: var(--control-radius);
		border: 0;
		background: none;
		color: var(--ink-soft);
		font: 600 var(--small) var(--body);
		cursor: pointer;
	}
	.modes button:hover { background: var(--hover); }
	.modes [aria-pressed='true'] { background: var(--highlight); color: var(--important); }
	.progress {
		display: grid;
		grid-template-columns: 1fr auto;
		align-items: baseline;
		gap: 0.45rem;
		margin: 0.55rem 0 1.25rem;
	}
	.progress span { color: var(--ink-soft); font-size: var(--small); }
	progress { grid-column: 1 / -1; width: 100%; height: 0.4rem; accent-color: var(--important); }
	.decision {
		position: fixed;
		bottom: calc(var(--tabs, 0px) + 1rem);
		left: 50%;
		transform: translateX(-50%);
		z-index: var(--z-bar);
		width: max-content;
		max-width: min(34rem, 100vw - 2rem);
		display: flex;
		align-items: center;
		gap: 1rem;
		background: var(--ink);
		color: var(--paper);
		padding: 0.65rem 1rem;
		border-radius: var(--radius);
		box-shadow: var(--shadow);
		overflow-wrap: anywhere;
	}
	.decision button { color: var(--ink); }
	@media (max-width: 44rem) {
		.page-head .modes { flex: none; margin-left: auto; }
		.decision { font-size: var(--small); }
		.screener:has(.decision) { padding-bottom: 2rem; }
	}
	@media (pointer: coarse) { .modes button { min-height: 2.75rem; } }
</style>
