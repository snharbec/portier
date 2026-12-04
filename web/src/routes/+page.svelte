<script lang="ts">
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import { api, type BriefingEntry, type ThreadSummary } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import SelectAll from '#lib/components/SelectAll.svelte';
	import SelectionBar from '#lib/components/SelectionBar.svelte';
	import ThreadList from '#lib/components/ThreadList.svelte';
	import { displayName, shortDate } from '#lib/format.ts';
	import { startReading } from '#lib/reading.ts';
	import { createSelection } from '#lib/selection.svelte.ts';

	/** Conversations of Home, and those set apart as Important (flagged). */
	let threads = $state<ThreadSummary[] | null>(null);
	let flagged = $state<ThreadSummary[] | null>(null);
	let error = $state('');
	/** What the local model says about the unseen mail, when summaries are on. */
	let briefing = $state<BriefingEntry[]>([]);
	const selection = createSelection();

	$effect(() => {
		app.tick;
		Promise.all([
			api.get<ThreadSummary[]>('/threads?box=important'),
			api.get<ThreadSummary[]>('/threads?box=flagged')
		])
			.then(([inbox, important]) => {
				threads = inbox;
				flagged = important;
			})
			.catch((e) => (error = e.message));
		// The briefing is an extra: without it the page is complete.
		api.get<{ on: boolean; entries: BriefingEntry[] }>('/briefing')
			.then((answer) => (briefing = answer.entries))
			.catch(() => (briefing = []));
	});

	// In split view, opening an unseen mail makes it seen at once. Mails read this way keep their
	// place in the Unseen area for as long as the mail area stays open, so that the arrow keys go
	// on to the unseen mail after them and the list does not shuffle under the reader. Closing
	// the mail area files them under Seen.
	const openId = $derived(app.splitActive ? Number(page.url.searchParams.get('open')) : 0);
	let held = $state<number[]>([]);
	$effect(() => {
		const id = openId;
		untrack(() => {
			if (!id) held = [];
			else if (!held.includes(id) && threads?.some((t) => t.id === id && t.unread > 0)) held.push(id);
		});
	});

	const unseen = $derived(threads?.filter((t) => t.unread > 0 || held.includes(t.id)) ?? []);
	const seen = $derived(threads?.filter((t) => t.unread === 0 && !held.includes(t.id)) ?? []);
	const areas = $derived([
		{ id: 'unseen', title: 'Unseen', list: unseen, empty: 'No unseen messages. Area is empty.' },
		{ id: 'important', title: 'Important', list: flagged ?? [], empty: 'No flagged messages. Area is empty.' },
		{ id: 'seen', title: 'Seen', list: seen, empty: 'No seen messages. Area is empty.' }
	]);
	const shown = $derived(areas.flatMap((area) => area.list));
	// Reading order follows the page: unseen, important, seen.
	const sequence = $derived(shown.map((t) => t.id));
	const picked = $derived(selection.visible(shown, (t) => t.id));

	/** Where a briefing entry leads: beside the list in split view, else to the mail's page. */
	const mailHref = (threadId: number) => (app.splitActive ? `/?open=${threadId}` : `/thread/${threadId}`);

	// Which areas are folded away; kept in this browser.
	const KEY = 'emscreen.inbox.collapsed';
	let collapsed = $state<Record<string, boolean>>(restore());

	function restore(): Record<string, boolean> {
		try {
			return JSON.parse(localStorage.getItem(KEY) ?? '{}');
		} catch {
			return {};
		}
	}

	function toggled(id: string, open: boolean) {
		collapsed[id] = !open;
		try {
			localStorage.setItem(KEY, JSON.stringify(collapsed));
		} catch {
			// Without storage the areas simply start open next time.
		}
	}
</script>

{#if app.counts.screener > 0}
	<a class="ticket" href="/screener">
		<span class="number">{app.counts.screener}</span>
		<span>
			<strong>{app.counts.screener === 1 ? 'new sender is' : 'new senders are'} waiting at the door</strong>
			<span>Decide once per sender where their mail goes.</span>
		</span>
		<span class="go">Open the Screener</span>
	</a>
{/if}

<div class="page-head">
	<h1>Home</h1>
	{#if threads?.length}
		<p class="tools"><a class="btn small" href="/read/important">Read all<span class="wide"> on one page</span></a></p>
	{/if}
</div>

{#if error}
	<p class="error" role="alert">{error}</p>
{:else if threads === null}
	<p class="empty" aria-busy="true">Loading</p>
{:else if app.accounts.length === 0}
	<div class="empty sheet">
		<strong>Connect a mail account to begin</strong>
		Portier reads mail from accounts you already have.
		<p><a class="btn primary" href="/settings">Add a mail account</a></p>
	</div>
{:else}
	{#if shown.length}
		<SelectAll
			{selection}
			selected={picked.length}
			total={shown.length}
			onall={() => selection.set(shown.map((t) => t.id))}
			onnone={selection.clear}
		/>
	{/if}
	{#if briefing.length}
		<details class="area briefing" open={!collapsed.briefing} ontoggle={(event) => toggled('briefing', event.currentTarget.open)}>
			<summary>
				<svg viewBox="0 0 12 8" aria-hidden="true"><path d="M1 1.5 6 6.5l5-5" /></svg>
				<h2>Briefing</h2>
				<span class="count">{briefing.length} new {briefing.length === 1 ? 'mail' : 'mails'}</span>
			</summary>
			<ul class="sheet">
				{#each briefing as entry (entry.message_id)}
					<li>
						<a
							href={mailHref(entry.thread_id)}
							data-sveltekit-noscroll={app.splitActive ? '' : undefined}
							onclick={() => startReading(sequence, '/')}
						>
							<span class="who">
								<strong>{displayName(entry.from_name, entry.from_addr)}</strong>
								<span class="about">{entry.subject || '(no subject)'}</span>
								<time>{shortDate(entry.date)}</time>
							</span>
							{#if entry.pending}
								<span class="pending">Being summarized</span>
							{:else}
								<span class="says">{entry.summary}</span>
							{/if}
							{#each entry.attachments as file}
								<span class="file"><span class="name">{file.filename}</span>{file.text}</span>
							{/each}
						</a>
					</li>
				{/each}
			</ul>
		</details>
	{/if}
	{#each areas as area (area.id)}
		<details
			class="area"
			open={!collapsed[area.id]}
			ontoggle={(event) => toggled(area.id, event.currentTarget.open)}
		>
			<summary>
				<svg viewBox="0 0 12 8" aria-hidden="true"><path d="M1 1.5 6 6.5l5-5" /></svg>
				<h2>{area.title}</h2>
				<!-- Mails only kept in place while reading (see `held`) are not counted as unseen. -->
				<span class="count">{area.id === 'unseen' ? area.list.filter((t) => t.unread > 0).length : area.list.length}</span>
			</summary>
			{#if area.list.length}
				<ThreadList threads={area.list} {selection} {sequence} />
			{:else}
				<p class="nothing sheet">{area.empty}</p>
			{/if}
		</details>
	{/each}
{/if}

<SelectionBar
	list="mixed"
	threadIds={picked.map((t) => t.id)}
	accountIds={[...new Set(picked.map((t) => t.account_id))]}
	total={shown.length}
	onselectall={() => selection.set(shown.map((t) => t.id))}
	onclear={selection.clear}
	ondone={selection.stop}
/>

<style>
	.area {
		margin-top: 1.25rem;
	}
	@media (max-width: 44rem) {
		.area {
			margin-top: 0.6rem;
		}
		.area summary {
			margin-bottom: 0.2rem;
		}
		.area h2 {
			font-size: 0.95rem;
		}
	}
	.area summary {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		width: fit-content;
		padding: 0.25rem 0.6rem 0.25rem 0.3rem;
		margin-bottom: 0.4rem;
		border-radius: 999px;
		cursor: pointer;
		list-style: none;
		user-select: none;
	}
	.area summary::-webkit-details-marker {
		display: none;
	}
	.area summary:hover {
		background: var(--surface);
	}
	.area summary svg {
		width: 0.7rem;
		fill: none;
		stroke: var(--ink-soft);
		stroke-width: 2;
		stroke-linecap: round;
		transform: rotate(-90deg);
		transition: transform 0.15s;
	}
	.area[open] summary svg {
		transform: none;
	}
	.area h2 {
		font: 700 1.05rem var(--display);
	}
	.area .count {
		font-size: 0.85rem;
		color: var(--ink-soft);
	}
	/* The briefing: what the unseen mail says, before the list of it. */
	.briefing ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.briefing li + li {
		border-top: 1px solid var(--line);
	}
	.briefing a {
		display: grid;
		/* Long names, addresses and links must not make the entry wider than the screen. */
		grid-template-columns: minmax(0, 1fr);
		gap: 0.2rem;
		padding: 0.7rem 1rem;
		text-decoration: none;
	}
	.briefing a:hover,
	.briefing a:focus-visible {
		background: color-mix(in srgb, var(--important) 6%, transparent);
	}
	.briefing .who {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		min-width: 0;
	}
	.briefing .who strong {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.briefing .about {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--ink-soft);
		font-size: 0.925rem;
	}
	.briefing time {
		margin-left: auto;
		flex: none;
		font-size: 0.85rem;
		color: var(--ink-soft);
	}
	.briefing .says {
		max-width: 80ch;
		overflow-wrap: anywhere;
	}
	.briefing .pending {
		color: var(--ink-soft);
		font-style: italic;
	}
	.briefing .file {
		max-width: 80ch;
		overflow-wrap: anywhere;
		font-size: 0.925rem;
		color: var(--ink-soft);
	}
	.briefing .file .name {
		margin-right: 0.5rem;
		padding: 0 0.45rem;
		border: 1px solid var(--line);
		border-radius: 6px;
		color: var(--ink);
		font-weight: 600;
		font-size: 0.85rem;
	}
	/* A phone: sender and time on the first line, the subject below them in full width. */
	@media (max-width: 44rem) {
		.briefing .who {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 0 0.6rem;
		}
		.briefing .about {
			grid-row: 2;
			grid-column: 1 / -1;
		}
	}
	.nothing {
		margin: 0;
		padding: 1.1rem 1.2rem;
		color: var(--ink-soft);
	}
	.ticket {
		display: flex;
		align-items: center;
		gap: 1rem;
		margin-top: 1.5rem;
		padding: 0.9rem 1.2rem;
		background: var(--signal);
		color: var(--signal-ink);
		border-radius: var(--radius);
		text-decoration: none;
		/* A torn-ticket edge: the one loud object on an otherwise quiet page. */
		mask: radial-gradient(circle 9px at 0 50%, transparent 98%, #000) left / 51% 100% no-repeat,
			radial-gradient(circle 9px at 100% 50%, transparent 98%, #000) right / 51% 100% no-repeat;
	}
	.ticket .number {
		font: 800 2.6rem/1 var(--display);
		padding-left: 0.6rem;
	}
	.ticket strong {
		display: block;
		font: 700 1.1rem var(--display);
	}
	.ticket .go {
		margin-left: auto;
		padding-right: 0.6rem;
		font-weight: 700;
		text-decoration: underline;
		text-underline-offset: 3px;
		white-space: nowrap;
	}
	/* By the width of the column the ticket sits in: a narrow window, or the list in split view.
	   There it is one slim line that leads to the Screener, not a poster above the mail. */
	@container column (max-width: 34rem) {
		.ticket {
			gap: 0.6rem;
			margin-top: 0.75rem;
			padding: 0.5rem 0.9rem 0.5rem 0.5rem;
			mask: none;
			border-radius: 12px;
		}
		.ticket .go,
		.ticket strong + span {
			display: none;
		}
		.ticket .number {
			display: grid;
			place-items: center;
			min-width: 1.8rem;
			height: 1.8rem;
			padding: 0 0.4rem;
			border-radius: 999px;
			background: var(--signal-ink);
			color: var(--signal);
			font: 800 1rem/1 var(--display);
		}
		.ticket strong {
			font: 600 0.95rem var(--body);
		}
		.ticket::after {
			content: '›';
			margin-left: auto;
			font: 700 1.3rem/1 var(--body);
		}
	}
</style>
