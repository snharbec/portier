<script lang="ts">
	import type { ThreadSummary } from '#lib/api.ts';
	import { app, notify } from '#lib/app.svelte.ts';
	import { layout } from '#lib/layout.svelte.ts';
	import DelayMenu from './DelayMenu.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { startDrag } from '#lib/drag.ts';
	import { displayName, hue, returnTime, shortDate } from '#lib/format.ts';
	import { startReading } from '#lib/reading.ts';
	import { runSearch, search } from '#lib/search.svelte.ts';
	import type { Selection } from '#lib/selection.svelte.ts';
	import { mailAction, swipeLabel, swipeMail, type SwipeAction } from '#lib/swipe.ts';
	import Avatar from './Avatar.svelte';
	import FolderPicker from './FolderPicker.svelte';
	import Swipeable from './Swipeable.svelte';

	let {
		threads,
		important = page.url.pathname === '/important',
		newsletters = false,
		selection,
		sequence
	}: {
		threads: ThreadSummary[];
		important?: boolean;
		newsletters?: boolean;
		selection?: Selection;
		/** The whole list in reading order, when this is only one section of it. */
		sequence?: number[];
	} = $props();

	/** Opening a conversation remembers the list, so the email view can move on to the next one. */
	/** Where a row leads: beside the list in split view, otherwise to the conversation's own page. */
	const hrefOf = (threadId: number) =>
		app.splitActive ? `${page.url.pathname}?open=${threadId}` : `/thread/${threadId}`;
	const openId = $derived(app.splitActive ? Number(page.url.searchParams.get('open')) : 0);

	const opened = () => startReading(sequence ?? threads.map((t) => t.id), page.url.pathname);

	/** Shows every mail of the row's sender, as a search the reader can refine or save. */
	function allFrom(address: string) {
		search.query = `from:${address}`;
		runSearch();
		goto('/search');
	}

	const accountLabel = (id: number) => app.accounts.find((a) => a.id === id)?.label ?? '';

	let picker: FolderPicker;
	const inbox = $derived(['/', '/important', '/feed'].includes(page.url.pathname));
	let acting = $state<number | null>(null);

	async function quick(thread: ThreadSummary, action: 'archive' | 'trash' | 'important' | 'unimportant' | 'delay', days?: number) {
		if (acting !== null) return;
		acting = thread.id;
		const labels = { archive: 'Archived', trash: 'Moved to Trash', important: 'Moved to Important', unimportant: 'Moved to Home', delay: 'Delayed' };
		try {
			await mailAction(action, { threadIds: [thread.id] }, labels[action] + ': 1 conversation', days ? { days } : {});
			if (openId === thread.id) goto(page.url.pathname, { replace: true, reset: false });
		} catch (e) {
			notify((e as Error).message);
		} finally {
			acting = null;
		}
	}

	/** Dragging a ticked row takes every ticked conversation along; otherwise just that one. */
	function dragged(event: DragEvent, thread: ThreadSummary) {
		const ticked = selection?.has(thread.id) ? selection.all() : [];
		const row = (event.currentTarget as HTMLElement).closest('li') ?? undefined;
		startDrag(event, { threadIds: ticked.length ? ticked : [thread.id], from: page.url.pathname }, row);
	}

	function slide(action: SwipeAction, thread: ThreadSummary) {
		swipeMail(
			action,
			{ threadIds: [thread.id], accountId: thread.account_id, unread: thread.unread > 0, what: '1 conversation' },
			picker.choose
		);
	}
</script>

<ul class="sheet" class:newsletters class:portraits={layout.avatars}
	class:comfortable={!newsletters && layout.density === 'comfortable'} class:compact={!newsletters && layout.density === 'compact'}>
	{#each threads as thread (thread.id)}
		{@const who = thread.is_outgoing && thread.sender_address
			? displayName(thread.sender_name, thread.sender_address)
			: displayName(thread.from_name, thread.from_addr)}
		{@const address = thread.is_outgoing && thread.sender_address ? thread.sender_address : thread.from_addr}
		<li>
			<Swipeable
				left={app.swipe.left}
				right={app.swipe.right}
				label={(action) => swipeLabel(action, thread.unread > 0)}
				onaction={(action) => slide(action, thread)}
				tinted={selection?.has(thread.id)}
			>
			<span
				class="grip"
				draggable="true"
				ondragstart={(event) => dragged(event, thread)}
				title="Drag to Home, Important or Archive in the side bar"
				aria-hidden="true"
			>
				<svg viewBox="0 0 10 16"><path d="M2 2h.01M2 8h.01M2 14h.01M8 2h.01M8 8h.01M8 14h.01" /></svg>
			</span>
			{#if selection?.active}
				<label class="pick">
					<input
						type="checkbox"
						checked={selection.has(thread.id)}
						onchange={() => selection.toggle(thread.id)}
						aria-label="Select the conversation {thread.subject || '(no subject)'} with {who}"
					/>
				</label>
			{/if}
			<a
				href={hrefOf(thread.id)}
				class:unread={thread.unread > 0}
				class:open={openId === thread.id}
				aria-current={openId === thread.id ? 'true' : undefined}
				data-row={thread.id}
				data-sveltekit-noscroll={app.splitActive ? '' : undefined}
				data-sveltekit-keepfocus={app.splitActive ? '' : undefined}
				onclick={opened}
			>
				{#if layout.avatars}
					<Avatar name={who} size={newsletters ? 28 : layout.density === 'compact' ? 24 : 34} seed={thread.sender_address ?? thread.from_addr} {address} />
				{/if}
				<span class="main">
					<span class="top">
						<span class="who" title={thread.is_outgoing && thread.sender_address ? thread.sender_address : thread.from_addr}
							>{who}</span
						>
						{#if thread.count > 1}<span class="count">{thread.count}</span>{/if}
						{#if thread.has_attachments}
							<svg class="clip" viewBox="0 0 24 24" role="img" aria-label="Has attachments"><path d="M20 11l-8 8a5 5 0 0 1-7-7l9-9a3.5 3.5 0 0 1 5 5l-9 9a2 2 0 0 1-3-3l8-8" /></svg>
						{/if}
						<time>{shortDate(thread.date)}</time>
					</span>
					<span class="subject">{thread.subject || '(no subject)'}</span>
					{#if thread.snoozed_until}
						<span class="returns">Returns {returnTime(thread.snoozed_until)}</span>
					{/if}
					<span class="snippet">
						{#if thread.is_outgoing}<span class="you">You:</span>{/if}
						{thread.snippet}
					</span>
					{#if thread.note}<span class="note" title="Your note: {thread.note}">{thread.note}</span>{/if}
				</span>
				{#if app.accounts.length > 1}
					<span class="account" style="--h: {hue(String(thread.account_id * 97))}" title={accountLabel(thread.account_id)}
					></span>
				{/if}
			</a>
			{#if !selection?.active}
				<div class="quick" role="group" aria-label="Actions for {thread.subject || who}">
					{#if address}
						<button onclick={() => allFrom(address)} title="All mail from {who}" aria-label="All mail from {who}">
							<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10" cy="10" r="6"/><path d="M15 15l6 6"/></svg>
						</button>
					{/if}
					{#if inbox}
						<button disabled={acting !== null} onclick={() => quick(thread, 'archive')} title="Archive" aria-label="Archive">
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h16v4H4zM6 9v10h12V9M10 13h4" /></svg>
						</button>
						<DelayMenu icon disabled={acting !== null} onpick={(days) => quick(thread, 'delay', days)} />
						<button disabled={acting !== null} onclick={() => quick(thread, important ? 'unimportant' : 'important')}
							title={important ? 'Move to Home' : 'Move to Important'} aria-label={important ? 'Move to Home' : 'Move to Important'}>
							<svg viewBox="0 0 24 24" aria-hidden="true" class:important><path d="M12 3l3 6 6 .8-4.5 4.5 1 6.2L12 17.6l-5.5 2.9 1-6.2L3 9.8 9 9z" /></svg>
						</button>
					{/if}
					{#if page.url.pathname !== '/trash'}
						<button disabled={acting !== null} onclick={() => quick(thread, 'trash')} title="Move to Trash" aria-label="Move to Trash" class="trash">
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16M9 6V3h6v3M6 6l1 14h10l1-14M10 10v6M14 10v6" /></svg>
						</button>
					{/if}
				</div>
			{/if}
			</Swipeable>
		</li>
	{/each}
</ul>

<FolderPicker bind:this={picker} />

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		/* Rows lay themselves out by the list's own width, which is narrow in split view. */
		container: list / inline-size;
	}
	li {
		display: flex;
		position: relative;
	}
	li + li {
		border-top: 1px solid var(--line);
	}
	a {
		display: flex;
		position: relative;
		gap: 0.7rem;
		align-items: center;
		flex: 1;
		min-width: 0;
		padding: 0.65rem 0.8rem 0.65rem 1.15rem;
		font-size: var(--ui);
		line-height: 1.45;
		scroll-margin-top: calc(var(--section-top, var(--top)) + 2.4rem);
		text-decoration: none;
	}
	a:hover {
		background: var(--hover);
	}
	.main {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		min-width: 0;
		flex: 1;
	}
	.top {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
	}
	.who {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.count {
		font-size: 0.8rem;
		color: var(--ink-soft);
		border: 1px solid var(--line);
		border-radius: 999px;
		padding: 0 0.4rem;
	}
	time {
		margin-left: auto;
		flex: none;
		font-size: 0.85rem;
		color: var(--ink-soft);
	}
	.subject,
	.snippet {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.snippet {
		color: var(--ink-soft);
		font-size: var(--small);
	}
	.returns {
		font-size: 0.85rem;
		font-weight: 600;
		color: var(--feed);
	}
	/* Your note on the conversation: a sticky-note strip, cut short. */
	.note {
		justify-self: start;
		max-width: 100%;
		margin-top: 0.15rem;
		padding: 0 0.5rem;
		border-left: 3px solid var(--signal);
		border-radius: 0 6px 6px 0;
		background: color-mix(in srgb, var(--signal) 16%, var(--surface));
		font-size: 0.85rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* Handle for dragging a row to the side bar; only where the side bar and a mouse exist. */
	.grip {
		display: none;
	}
	@media (min-width: 69rem) and (hover: hover) {
		.grip {
			flex: none;
			display: grid;
			place-items: center;
			width: 1.1rem;
			margin-right: -0.3rem;
			z-index: var(--z-raised);
			cursor: grab;
			opacity: 0;
		}
		li:hover .grip {
			opacity: 0.55;
		}
		.grip:hover {
			opacity: 1 !important;
		}
		.grip svg {
			width: 0.6rem;
			fill: none;
			stroke: var(--ink-soft);
			stroke-width: 2.4;
			stroke-linecap: round;
		}
	}
	.clip, .quick svg {
		width: 1rem;
		height: 1rem;
		stroke: currentColor;
		fill: none;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.clip { color: var(--ink-soft); flex: none; align-self: center; }
	.quick {
		position: absolute;
		right: 0.35rem;
		top: 50%;
		transform: translateY(-50%);
		display: none;
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: var(--control-radius);
		box-shadow: var(--shadow);
		opacity: 0;
		pointer-events: none;
	}
	@media (hover: hover) and (pointer: fine) {
		.quick { display: flex; }
		li:hover .quick, .quick:focus-within, a:focus-visible + .quick {
			opacity: 1;
			pointer-events: auto;
		}
	}
	@container list (max-width: 20rem) {
		.quick { display: none; }
	}
	.quick > button {
		border: 0;
		border-radius: 6px;
		background: none;
		display: grid;
		place-items: center;
		width: 1.9rem;
		height: 1.9rem;
		cursor: pointer;
		color: var(--ink-soft);
	}
	.quick button:hover { background: var(--hover); color: var(--important); }
	.quick button.trash:hover { color: var(--junk); }
	.quick svg.important { fill: var(--important); stroke: var(--important); }
	a.open { background: var(--highlight); box-shadow: inset 3px 0 var(--important); }
	a[data-row]:focus-visible { outline-offset: -2px; }
	.you { font-weight: 600; }
	.unread .who, .unread .subject { font-weight: 700; }
	a.unread::before {
		content: '';
		position: absolute;
		left: 0.48rem;
		top: 50%;
		transform: translateY(-50%);
		width: 0.4rem;
		height: 0.4rem;
		border-radius: 50%;
		background: var(--important);
	}
	.comfortable a { padding-block: 0.95rem; font-size: 0.95rem; }
	.comfortable .snippet { font-size: var(--ui); }
	.compact a { padding-block: 0.35rem; font-size: var(--small); min-height: 2.25rem; }
	.compact .snippet { display: none; }
	@container list (min-width: 52rem) {
		ul:not(.comfortable, .newsletters) .main { display: flex; align-items: baseline; gap: 0.75rem; }
		ul:not(.comfortable, .newsletters) .top { display: contents; }
		.who { flex: 0 0 12rem; }
		.subject { flex: 0 1 auto; max-width: 45%; }
		ul.comfortable .subject { max-width: none; }
		.count, .returns { flex: none; }
		.clip { order: 4; }
		time { order: 5; }
		ul:not(.comfortable, .newsletters) .snippet { display: block; flex: 1 1 0; min-width: 0; }
		.note { flex: 0 1 auto; max-width: 12rem; }
	}
	/* Newsletter cards use the same interactive rows, reading order and selection as lists. */
	.newsletters {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(20rem, 100%), 1fr));
		gap: 0.8rem;
		border: 0;
		background: none;
		overflow: visible;
	}
	.newsletters li {
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: var(--radius);
		overflow: hidden;
	}
	.newsletters li:has(.open) { border-color: var(--feed); }
	.newsletters :global(.content) { height: 100%; }
	.newsletters a {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		align-content: start;
		gap: 0.55rem;
		padding: 1rem 1rem 1.2rem 1.25rem;
	}
	.newsletters .main { display: contents; }
	.newsletters .main > span { grid-column: 1 / -1; }
	.newsletters.portraits .top { grid-column: 2; }
	.newsletters .top { align-items: center; min-height: 28px; }
	.newsletters .who { flex: 0 1 auto; color: var(--feed); font-weight: 650; }
	.newsletters .subject, .newsletters .snippet {
		max-width: none;
		white-space: normal;
		overflow-wrap: anywhere;
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 3;
		line-clamp: 3;
	}
	.newsletters .subject { font: 680 1.2rem/1.22 var(--display); letter-spacing: -0.02em; }
	.newsletters .snippet { font-size: var(--ui); line-height: 1.5; }
	.newsletters a.open { background: color-mix(in srgb, var(--feed) 7%, var(--surface)); box-shadow: inset 3px 0 var(--feed); }
	.newsletters a.unread::before { top: calc(1rem + 14px); background: var(--feed); }
	.newsletters .account { position: absolute; bottom: 0.6rem; right: 0.6rem; }
	@media (pointer: coarse) {
		a { min-height: 2.75rem; }
	}
	.account {
		flex: none;
		align-self: center;
		width: 0.6rem;
		height: 0.6rem;
		border-radius: 2px;
		background: hsl(var(--h) 65% 55%);
	}
</style>
