<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { MediaQuery } from 'svelte/reactivity';
	import { api, type Category, type ConversationSummary, type Thread } from '#lib/api.ts';
	import { app, categoryNames, classify, createDraft, forwardToSaved, notify, refreshCounts, startDraft } from '#lib/app.svelte.ts';
	import ClassifyButtons from './ClassifyButtons.svelte';
	import MessageCard from './MessageCard.svelte';
	import SenderPicture from './SenderPicture.svelte';
	import DelayMenu from './DelayMenu.svelte';
	import { displayName, returnTime } from '#lib/format.ts';
	import { afterRemoving, listPath, neighbour, placeIn } from '#lib/reading.ts';
	import { rememberSearch, resultPath, runSearch, search } from '#lib/search.svelte.ts';
	import { commands, type Command } from '#lib/commands.svelte.ts';
	import { FRAME_TOUCH, mailAction, type FrameTouch } from '#lib/swipe.ts';

	let thread = $state<Thread | null>(null);
	let error = $state('');
	let changing = $state(false);
	let choosingPicture = $state(false);
	/** Messages that were unread when the thread was opened stay expanded. */
	let unreadAtOpen = $state(new Set<number>());

	let {
		id,
		embedded = false
	}: {
		/** The conversation to show. */
		id: string;
		/** Shown beside a mail list (split view) instead of as a page of its own. */
		embedded?: boolean;
	} = $props();

	const phone = new MediaQuery('max-width: 44rem');
	/** On a page of its own on a phone, the actions are in a bar at the bottom and a sheet above
	 *  it. With the list in view the bottom belongs to the places, and they stay above the mail. */
	const sheet = $derived(phone.current && !embedded);

	// Beside a list, "going somewhere" means changing what the pane shows, on the list's own address.
	const closePane = () => goto(page.url.pathname, { replace: true, reset: false });
	const openInPane = (threadId: string) => goto(`${page.url.pathname}?open=${threadId}`, { replace: true, reset: false });

	/** Set once this conversation was moved to Trash: it no longer exists, so stop reloading it. */
	let leaving = false;

	async function load(firstLoad: boolean) {
		const requested = id;
		// An answer for a conversation the reader has already left must not touch the page.
		const current = () => requested === id && !leaving;
		try {
			const loaded = await api.get<Thread>(`/threads/${requested}`);
			if (!current()) return;
			if (firstLoad) {
				unreadAtOpen = new Set(loaded.messages.filter((m) => !m.seen).map((m) => m.id));
				if (unreadAtOpen.size) {
					// Without the server (mail kept on this device) the mail is read all the same;
					// it stays unseen there.
					await api.post(`/threads/${requested}/seen`).catch(() => {});
					if (!current()) return;
					refreshCounts().catch(() => {});
				}
			}
			thread = loaded;
			error = '';
		} catch (e) {
			if (current()) error = (e as Error).message;
		}
	}

	let loadedId = '';
	$effect(() => {
		app.tick;
		const first = loadedId !== id;
		loadedId = id ?? '';
		if (first) leaving = false;
		if (!leaving) load(first);
	});

	// ---- What the local model said about this conversation ----
	/** The summary shown above the mail, or null when there is none (yet). */
	let summary = $state<ConversationSummary | null>(null);
	let summaryFor = '';

	/**
	 * Asks for the summary of this conversation, which the server keeps apart from the mail so
	 * that the model has time to write it. A summary not there yet is asked for again when the
	 * server says a new summary was written.
	 */
	async function loadSummary() {
		const requested = id;
		try {
			const loaded = await api.get<ConversationSummary>(`/threads/${requested}/summary`);
			if (requested !== id) return;
			summaryFor = requested;
			summary = loaded.found && loaded.text ? loaded : null;
		} catch {
			// No summaries, or the server cannot say: the mail is shown without one.
			if (requested === id) {
				summaryFor = requested;
				summary = null;
			}
		}
	}

	let summaryAsked = 0;
	$effect(() => {
		// The message that opens it also carries the summary; this asks for the ones the server
		// did not have when the view was built, and again when a new one was written.
		app.tick;
		const loaded = thread?.messages.at(-1)?.summary as ConversationSummary | undefined;
		if (loaded && loaded.text && summaryFor !== id) {
			summaryFor = id;
			summary = loaded;
			return;
		}
		// A summary for another conversation, or none yet: ask for this one, once per server event.
		if (summaryFor !== id || !summary) {
			const now = Date.now();
			if (now - summaryAsked < 400) return;
			summaryAsked = now;
			loadSummary();
		}
	});

	async function pick(category: Category) {
		if (!thread?.sender) return;
		await classify(thread.sender.id, category);
		changing = false;
	}

	const last = $derived(thread?.messages.at(-1));

	/** Position in the last search's results, when this conversation was opened from there. */
	const hit = $derived.by(() => {
		const raw = embedded ? null : page.url.searchParams.get('hit');
		const index = raw === null ? -1 : Number(raw);
		const valid = search.hits && Number.isInteger(index) && index >= 0 && index < search.hits.length;
		return valid && String(search.hits![index].thread_id) === id ? index : -1;
	});
	const hitMessage = $derived(hit >= 0 ? search.hits![hit].id : null);

	function toResult(index: number) {
		if (search.hits && index >= 0 && index < search.hits.length) goto(resultPath(index));
	}

	/** The mail before or after this one: in the search results, or in the list it was opened from. */
	function toNeighbour(step: -1 | 1) {
		if (hit >= 0) return toResult(hit + step);
		const next = neighbour(Number(id), step);
		if (next !== undefined) goto(`/thread/${next}`, { replace: true });
	}

	/** Whether there is a mail before or after this one to go to. */
	function hasNeighbour(step: -1 | 1): boolean {
		if (hit >= 0) return hit + step >= 0 && hit + step < (search.hits?.length ?? 0);
		return neighbour(Number(id), step) !== undefined;
	}
	const hasPrevious = $derived(id !== undefined && hasNeighbour(-1));
	const hasNext = $derived(id !== undefined && hasNeighbour(1));
	/** Where this mail is in the list it was opened from, for "Mail 3 of 21". */
	const place = $derived(id === undefined ? null : placeIn(Number(id)));

	// ---- On a phone: a swipe sideways goes to the next (to the left) or previous mail ----
	// Anywhere on the mail, its text included: that lives in a frame of its own, which passes its
	// touches on (MessageBody, FRAME_TOUCH) without holding any back, so scrolling and zooming
	// within it stay as they are.
	let swipe: { x: number; y: number; at: number; dx: number; sideways: boolean | null } | null = null;
	const SWIPE_DISTANCE = 80;

	function swipeArea(target: EventTarget | null): boolean {
		// A phone, or a tablet held in the hand; beside a list in split view the list is there to tap.
		if (embedded || !matchMedia('(max-width: 44rem), (pointer: coarse)').matches) return false;
		// Zoomed in with two fingers: a swipe moves the zoomed page.
		if ((visualViewport?.scale ?? 1) > 1.01) return false;
		const element = target as HTMLElement | null;
		if (!element?.closest) return false;
		// Portier's own bars and fields; a mail's text may have elements of those names too (a
		// newsletter's header), which are only text to read.
		const inMail = element.ownerDocument !== document;
		if (!inMail && element.closest('nav, header, input, textarea, select, dialog, .tools, .scrim, [contenteditable="true"]')) return false;
		// Something in the way that scrolls sideways itself.
		for (let at: HTMLElement | null = element; at && at !== document.body; at = at.parentElement) {
			if (at.scrollWidth > at.clientWidth + 1 && getComputedStyle(at).overflowX !== 'visible') return false;
		}
		// A mail shown in its original layout, wider than its frame, scrolls sideways as a whole.
		const root = element.ownerDocument.documentElement;
		// (A few pixels over are cut off instead, see MessageBody's fit: that does not scroll.)
		if (inMail && root.scrollWidth > root.clientWidth + 1 && root.style.overflowX !== 'hidden') return false;
		return true;
	}

	/** The mail follows the finger a little. Not the whole page: its bars are fixed to the screen. */
	function slide(dx: number) {
		for (const part of document.querySelectorAll<HTMLElement>('main h1, main article, main aside.briefing')) {
			part.style.transform = dx ? `translateX(${dx * 0.35}px)` : '';
			part.style.transition = dx ? 'none' : 'transform 0.2s ease';
		}
	}

	function swipeStart({ count, x, y, target }: Omit<FrameTouch, 'phase'>) {
		// From the very edge the browser's own gesture (back, forward) is meant.
		if (count !== 1 || x < 24 || x > innerWidth - 24 || !swipeArea(target)) {
			swipe = null;
			return;
		}
		swipe = { x, y, at: Date.now(), dx: 0, sideways: null };
	}

	function swipeMove(x: number, y: number) {
		if (!swipe) return;
		const dx = x - swipe.x;
		const dy = y - swipe.y;
		// Decided once, after the finger moved a little: sideways is a swipe, otherwise scrolling.
		if (swipe.sideways === null && Math.hypot(dx, dy) > 10) swipe.sideways = Math.abs(dx) > Math.abs(dy) * 1.5;
		if (!swipe.sideways) return;
		// Nothing to go to that way: it moves only a little, and springs back.
		swipe.dx = dx < 0 ? (hasNext ? dx : dx / 4) : hasPrevious ? dx : dx / 4;
		slide(swipe.dx);
	}

	function touchstart(event: TouchEvent) {
		const touch = event.touches[0];
		swipeStart({ count: event.touches.length, x: touch.clientX, y: touch.clientY, target: event.target });
	}

	function touchmove(event: TouchEvent) {
		const touch = event.touches[0];
		if (touch) swipeMove(touch.clientX, touch.clientY);
	}

	/** A touch on the mail's text, passed on by its frame. */
	function frametouch(event: Event) {
		const touch = (event as CustomEvent<FrameTouch>).detail;
		if (touch.phase === 'start') swipeStart(touch);
		else if (touch.phase === 'move') swipeMove(touch.x, touch.y);
		else touchend();
	}
	$effect(() => {
		addEventListener(FRAME_TOUCH, frametouch);
		return () => removeEventListener(FRAME_TOUCH, frametouch);
	});

	function touchend() {
		if (!swipe) return;
		const { dx, sideways } = swipe;
		swipe = null;
		slide(0);
		if (!sideways || Math.abs(dx) < SWIPE_DISTANCE) return;
		if (dx < 0 && hasNext) toNeighbour(1);
		else if (dx > 0 && hasPrevious) toNeighbour(-1);
	}

	// ---- Your own note on the conversation ----
	/** The text being edited, or null while the note is only shown. */
	let noteDraft = $state<string | null>(null);
	let noteField: HTMLTextAreaElement | undefined = $state();

	function editNote() {
		noteDraft = thread?.note ?? '';
		queueMicrotask(() => noteField?.focus());
	}

	async function saveNote() {
		if (!thread || noteDraft === null) return;
		try {
			const saved = await api.put<{ note: string; undo?: string }>(`/threads/${thread.id}/note`, {
				note: noteDraft
			});
			thread.note = saved.note;
			noteDraft = null;
			notify(saved.note ? 'Note saved' : 'Note removed', saved.undo);
			app.tick += 1;
		} catch (e) {
			notify((e as Error).message);
		}
	}

	function noteKeydown(event: KeyboardEvent) {
		if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
			event.preventDefault();
			saveNote();
		} else if (event.key === 'Escape') {
			event.preventDefault();
			noteDraft = null;
		}
	}

	let replyId = $state<number | null>(null);
	let starting = $state(false);
	let replyArea = $state<HTMLDivElement>();
	let composer: Promise<typeof import('./Composer.svelte')> | undefined = $state.raw();

	async function draft(kind: string) {
		more = false;
		if (!last || starting) return;
		// Keep the existing draft when the reader is resized or the shortcut is pressed again.
		if (kind === 'reply' && replyId !== null) {
			replyArea?.scrollIntoView({ block: 'nearest' });
			replyArea?.querySelector<HTMLElement>('[contenteditable]')?.focus();
			return;
		}
		starting = true;
		try {
			if (kind === 'reply' && !sheet) {
				replyId = await createDraft(kind, last.id);
				composer = import('./Composer.svelte');
				refreshCounts().catch(() => {});
			} else goto(await startDraft(kind, last.id));
		} catch (e) {
			notify((e as Error).message);
		} finally {
			starting = false;
		}
	}

	/** Only received mail has a read state. */
	const hasReceived = $derived(thread?.messages.some((m) => !m.is_outgoing) ?? false);

	/** Marks the conversation unread again and returns to the list, where it shows as new. */
	async function markUnread() {
		if (!thread || !hasReceived || trashing) return;
		try {
			await mailAction('unread', { threadIds: [thread.id] }, 'Marked as unseen: 1 conversation');
		} catch (e) {
			notify((e as Error).message);
			return;
		}
		if (embedded) closePane();
		else if (hit >= 0) goto('/search');
		else goto(listPath(), { replace: true });
	}

	let trashing = $state(false);

	// ---- On a phone: a bar of the main actions at the bottom, the others in a sheet above it ----
	/** The sheet with every action is open. */
	let more = $state(false);
	let tools = $state<HTMLDivElement>();
	let moreButton = $state<HTMLButtonElement>();
	let phoneMore = $state<HTMLButtonElement>();

	function dismiss(event: Event) {
		if (!more) return;
		const target = event.target as Node;
		if (!tools?.contains(target) && !phoneMore?.contains(target)) more = false;
	}
	let mailbarHeight = $state(0);
	$effect(() => {
		// Another conversation: the sheet belonged to the one before.
		id;
		more = false;
	});
	$effect(() => {
		if (embedded) return;
		document.documentElement.style.setProperty('--mailbar', `${mailbarHeight}px`);
		return () => document.documentElement.style.setProperty('--mailbar', '0px');
	});

	// The arrows in a phone's top bar step through the list, as the bar at the bottom once did.
	$effect(() => {
		if (embedded) return;
		app.stepper = {
			previous: () => toNeighbour(-1),
			next: () => toNeighbour(1),
			hasPrevious,
			hasNext
		};
		return () => (app.stepper = null);
	});

	/** Every mail of this conversation's sender, as a search the reader can refine or save. */
	function allFromSender() {
		if (!thread?.sender) return;
		search.query = `from:${thread.sender.address}`;
		runSearch();
		goto('/search');
	}

	/** Back to where the mail was opened from: the search results or its list. */
	function back() {
		goto(hit >= 0 ? '/search' : listPath());
	}

	const trash = () => putAway('trash', 'Moved to Trash: 1 conversation');
	const archive = () => putAway('archive', 'Archived: 1 conversation');
	/** Important and Home are two lists; the key i moves the conversation to the other one. */
	const toggleImportant = () =>
		thread?.important
			? putAway('unimportant', 'Moved to Home: 1 conversation')
			: putAway('important', 'Moved to Important: 1 conversation');
	const delay = (days: number) =>
		putAway('delay', `Delayed for ${days} ${days === 1 ? 'day' : 'days'}: 1 conversation`, { days });
	const undelay = () => putAway('undelay', 'Back in Home: 1 conversation');
	const untrash = () => putAway('untrash', 'Moved back to Home: 1 conversation');
	let delayMenu: DelayMenu | undefined = $state();

	type PutAway = 'trash' | 'untrash' | 'archive' | 'important' | 'unimportant' | 'delay' | 'undelay';

	/** Takes the whole conversation out of the list it is in, then goes on to where the reader came from. */
	async function putAway(action: PutAway, done: string, extra: Record<string, unknown> = {}) {
		if (!thread || trashing) return;
		trashing = true;
		const threadId = thread.id;
		const position = hit;
		try {
			leaving = true;
			await mailAction(action, { threadIds: [threadId] }, done, extra);
		} catch (e) {
			leaving = false;
			notify((e as Error).message);
			trashing = false;
			return;
		}
		trashing = false;
		const gone = action === 'trash';
		if (position >= 0 && search.hits && !gone) {
			// Still findable: stay in the results and move on to the next one.
			goto(position + 1 < search.hits.length ? resultPath(position + 1) : '/search', { replace: true });
		} else if (position >= 0 && search.hits) {
			// Opened from a search: drop its results and show the one that takes its place.
			search.hits = search.hits.filter((h) => h.thread_id !== threadId);
			rememberSearch();
			const next = Math.min(position, search.hits.length - 1);
			goto(next >= 0 ? resultPath(next) : '/search', { replace: true });
		} else {
			// Opened from a list: go straight on to the conversation that followed this one.
			const onward = afterRemoving(threadId);
			if (embedded) {
				if (onward?.startsWith('/thread/')) openInPane(onward.slice('/thread/'.length));
				else closePane();
				// Beside search results: the list is a search, which has to be asked again.
				if (page.url.pathname === '/search') runSearch();
			} else goto(onward ?? listPath(), { replace: true });
		}
	}

	// Commands use the same action handlers and eligibility as the reader toolbar.
	$effect(() => {
		if (!thread || error || trashing) return;
		const items: Command[] = [];
		const add = (label: string, key: string, run: () => void) => items.push({ group: 'Conversation', label, key, run });
		add('Reply', 'R', () => draft('reply'));
		if (last && last.to.length + last.cc.length > 1) add('Reply all', 'Shift R', () => draft('reply_all'));
		add('Forward', 'F', () => draft('forward'));
		if (thread.can_archive) {
			add('Archive conversation', 'A', archive);
			add(thread.important ? 'Move to Home' : 'Move to Important', 'I', toggleImportant);
			if (thread.snoozed_until) add('Return to Home now', '', undelay);
			else for (const days of [1, 2, 3, 7]) add('Delay ' + days + (days === 1 ? ' day' : ' days'), 'Z ' + days, () => delay(days));
		}
		if (hasReceived) add('Mark as unseen', 'U', markUnread);
		if (noteDraft === null) add(thread.note ? 'Edit note' : 'Add note', 'T', editNote);
		if (thread.sender) add('All mail from this sender', '', allFromSender);
		if (thread.can_restore) add('Restore to Home', '', untrash);
		if (thread.can_trash) add('Move conversation to Trash', 'D', trash);
		commands.reader = items;
		return () => { commands.reader = []; };
	});

	function onkeydown(event: KeyboardEvent) {
		const typing = (event.target as HTMLElement).closest('input, textarea, select, [contenteditable="true"], .composer');
		if (typing || event.metaKey || event.ctrlKey || event.altKey) return;
		if (document.querySelector('dialog[open], :popover-open')) return;
		if (event.key === 'Escape' && more) {
			more = false;
			if (moreButton?.offsetParent) moreButton.focus();
			else phoneMore?.focus();
			return;
		}
		if (more) return;
		if (event.key === 'r') draft('reply');
		else if (event.key === 'R') draft('reply_all');
		else if (event.key === 'f') draft('forward');
		else if (event.key === 'F' && last && app.forwardHomeTo) forwardToSaved(last.id);
		else if (event.key === 'd' && thread?.can_trash) trash();
		else if (event.key === 'u') markUnread();
		else if (event.key === 'i' && thread?.can_archive) toggleImportant();
		else if (event.key === 'z' && thread?.can_archive && !thread.snoozed_until) {
			event.preventDefault();
			delayMenu?.show();
		}
		else if (event.key === 'a' && thread?.can_archive) archive();
		// Beside a list the arrows step through the list's rows; the layout does that.
		else if (!embedded && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
			event.preventDefault();
			toNeighbour(event.key === 'ArrowDown' ? 1 : -1);
		}
		else if (event.key === 't') {
			event.preventDefault();
			editNote();
		}
		else if (hit >= 0 && event.key === 'p') toResult(hit - 1);
		else if (hit >= 0 && event.key === 'n') toResult(hit + 1);
	}
</script>

<svelte:window {onkeydown} onpointerdown={dismiss} onfocusin={dismiss} ontouchstart={touchstart} ontouchmove={touchmove} ontouchend={touchend} ontouchcancel={touchend} />

{#if error}
	<p class="empty"><strong>This conversation cannot be shown</strong>{error}</p>
{:else if !thread}
	<p class="empty" aria-busy="true">Loading</p>
{:else}
	{#if hit >= 0 && search.hits}
		<nav class="results" aria-label="Search results">
			<a class="btn small" href="/search">Back to results</a>
			<span class="muted">Result {hit + 1} of {search.hits.length} for “{search.answered}”</span>
			<button class="btn small" onclick={() => toResult(hit - 1)} disabled={hit === 0}>Previous <span class="key">(p)</span></button>
			<button class="btn small" onclick={() => toResult(hit + 1)} disabled={hit === search.hits.length - 1}>
				Next <span class="key">(n)</span>
			</button>
		</nav>
	{/if}
	{#if hit < 0 && !embedded && place}
		<nav class="results stepper" aria-label="Mail in the list">
			<a class="btn small" href={listPath()}>Back to the list</a>
			<span class="muted">Mail {place.index + 1} of {place.total}</span>
			<button class="btn small" onclick={() => toNeighbour(-1)} disabled={!hasPrevious}>Previous <span class="key">(↑)</span></button>
			<button class="btn small" onclick={() => toNeighbour(1)} disabled={!hasNext}>Next <span class="key">(↓)</span></button>
		</nav>
	{/if}
	<div class="page-head stack reading">
		<h1>{thread.subject || '(no subject)'}</h1>
		{#if thread.snoozed_until}
			<p class="delayed">Delayed. Returns to Home {returnTime(thread.snoozed_until)}.</p>
		{/if}
		{#if thread.sender}
			<p class="sender">
				<span title={thread.sender.address}>{displayName(thread.sender.display_name, thread.sender.address)}</span>
				{#if thread.sender.category}
					<span class="tag {thread.sender.category}">{categoryNames[thread.sender.category]}</span>
				{:else}
					<span class="tag">Not screened yet</span>
				{/if}
			</p>
			{#if choosingPicture}
				<SenderPicture
					senderId={thread.sender.id}
					address={thread.sender.address}
					name={displayName(thread.sender.display_name, thread.sender.address)}
					hasPicture={thread.sender.has_picture}
					onchange={(has) => {
						if (thread?.sender) thread.sender.has_picture = has;
					}}
				/>
			{/if}
			{#if changing}
				<ClassifyButtons small current={thread.sender.category} onpick={pick} />
			{/if}
		{/if}
		{#if noteDraft !== null}
			<div class="note editing">
				<label for="note-{thread.id}">Your note on this conversation</label>
				<textarea
					id="note-{thread.id}"
					bind:this={noteField}
					bind:value={noteDraft}
					onkeydown={noteKeydown}
					rows="3"
					maxlength="2000"
					placeholder="What you want to remember or find again, e.g. tax 2026, warranty until May"
				></textarea>
				<div class="note-tools">
					<button class="btn small primary" onclick={saveNote}>Save note <span class="key">(Ctrl Return)</span></button>
					<button class="btn small quiet" onclick={() => (noteDraft = null)}>Cancel</button>
					<span class="muted">Only you see it. The search finds its words.</span>
				</div>
			</div>
		{:else if thread.note}
			<div class="note">
				<p>{thread.note}</p>
				<button class="btn small quiet" onclick={editNote}>Edit note <span class="key">(t)</span></button>
			</div>
		{/if}
		<div class="tools" class:more class:sheet bind:this={tools}>
			<button class="btn primary" title="Reply (r)" disabled={starting} onclick={() => draft('reply')}>
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 6l-6 6 6 6M4 12h11a5 5 0 0 1 5 5" /></svg>Reply
			</button>
			{#if thread.can_archive}
				<button class="btn small quiet" onclick={archive} disabled={trashing} title="Archive (a)">Archive</button>
				{#if thread.snoozed_until}
					<button class="btn small quiet" onclick={undelay} disabled={trashing}>Back to Home now</button>
				{:else}
					<DelayMenu bind:this={delayMenu} onpick={delay} disabled={trashing} key="z" />
				{/if}
				<button class="btn small quiet" onclick={toggleImportant} disabled={trashing} title="Toggle important (i)">
					{thread.important ? 'Move to Home' : 'Important'}
				</button>
			{/if}
			{#if thread.can_restore}
				<button class="btn small quiet" onclick={untrash} disabled={trashing}>Move back to Home</button>
			{/if}
			{#if thread.can_trash}
				<button class="btn small quiet danger" onclick={trash} disabled={trashing} title="Move to Trash (d)">Trash</button>
			{/if}
			<button class="btn small quiet wide-only" bind:this={moreButton} aria-expanded={more} onclick={() => (more = !more)}>
				More <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
			</button>
			{#if more}
				<div class="secondary" role="group" aria-label="More actions">
					{#if last && last.to.length + last.cc.length > 1}
						<button class="btn" onclick={() => draft('reply_all')}>Reply all <span class="key">Shift R</span></button>
					{/if}
					<button class="btn" onclick={() => draft('forward')}>Forward <span class="key">F</span></button>
					{#if last && app.forwardHomeTo}
						<button class="btn" onclick={() => { more = false; forwardToSaved(last!.id); }}>Forward to {app.forwardHomeTo}</button>
					{/if}
					{#if hasReceived}
						<button class="btn" onclick={markUnread} disabled={trashing}>Mark as unseen <span class="key">U</span></button>
					{/if}
					{#if !thread.note && noteDraft === null}
						<button class="btn" onclick={() => { more = false; editNote(); }}>Add note <span class="key">T</span></button>
					{/if}
					<a class="btn" href={thread.messages.length === 1
						? `/api/export/mail?message=${thread.messages[0].id}`
						: `/api/export/mail?threads=${thread.id}`} download onclick={() => (more = false)}>Save as file</a>
					{#if thread.sender}
						<button class="btn" onclick={() => { changing = !changing; more = false; }}>
							{thread.sender.category ? 'Change where their mail goes' : 'Decide where their mail goes'}
						</button>
						<button class="btn" onclick={() => { choosingPicture = !choosingPicture; more = false; }}>Sender picture</button>
						<button class="btn" onclick={allFromSender}>All mail from this sender</button>
					{/if}
					{#if embedded}<a class="btn" href="/thread/{thread.id}">Open full page</a>{/if}
				</div>
			{/if}
			{#if embedded}
				<button class="btn small quiet close" onclick={closePane} aria-label="Close conversation" title="Close conversation">
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M6 18L18 6" /></svg>
				</button>
			{/if}
		</div>
		{#if !embedded}
			{#if more}
				<button class="scrim" aria-label="Close the actions" onclick={() => (more = false)}></button>
			{/if}
			<nav class="mailbar" aria-label="Actions" bind:offsetHeight={mailbarHeight}>
				<button onclick={back}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
					<span>Back</span>
				</button>
				{#if thread.can_archive}
					<button onclick={archive} disabled={trashing}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h16v4H4zM5.5 9v10h13V9M10 13h4" /></svg>
						<span>Archive</span>
					</button>
				{:else if thread.can_restore}
					<button onclick={untrash} disabled={trashing}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 13.5 6.5 5h11L20 13.5V19H4zM4 13.5h4.5l1 2.5h5l1-2.5H20" /></svg>
						<span>To Home</span>
					</button>
				{/if}
				{#if thread.can_trash}
					<button onclick={trash} disabled={trashing}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 7h14M10 7V4.5h4V7M7 7l.8 12h8.4L17 7M10.5 10.5v5M13.5 10.5v5" /></svg>
						<span>Trash</span>
					</button>
				{/if}
				<button onclick={() => draft('reply')}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 7 4 12l6 5M4 12h10a6 6 0 0 1 6 6" /></svg>
					<span>Reply</span>
				</button>
				<button bind:this={phoneMore} onclick={() => (more = !more)} aria-expanded={more}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h.01M12 12h.01M19 12h.01" /></svg>
					<span>More</span>
				</button>
			</nav>
		{/if}
	</div>

	{#if summary}
		<aside class="briefing" aria-label="What this mail says">
			<strong>Briefing</strong>
			<p>{summary.text}</p>
			{#if summary.attachments.length}
				<ul>
					{#each summary.attachments as file (file.filename)}
						<li><b>{file.filename}</b>{file.text}</li>
					{/each}
				</ul>
			{/if}
			<p class="small">Written by the local model on this server. It can be wrong or incomplete.</p>
		</aside>
	{/if}

	{#each thread.messages as message, index (message.id)}
		<MessageCard
			{message}
			open={index === thread.messages.length - 1 || unreadAtOpen.has(message.id) || message.id === hitMessage}
			actions={index < thread.messages.length - 1}
		/>
	{/each}
	{#if replyId !== null && composer}
		<div bind:this={replyArea}>
			{#await composer}
				<p aria-busy="true">Opening reply…</p>
			{:then { default: Composer }}
				<Composer id={String(replyId)} onclose={() => (replyId = null)} />
			{:catch}
				<a href="/compose/{replyId}">Open reply in the composer</a>
			{/await}
		</div>
	{:else if !sheet}
		<button class="quick-reply" disabled={starting} onclick={() => draft('reply')}>Reply to this conversation…</button>
	{/if}

{/if}

<style>
	/* What the model said about the conversation, above the mail it is about. */
	.briefing {
		/* Long attachment names must not make the page wider than a phone. */
		overflow-wrap: anywhere;
		margin: 0 0 0.9rem;
		padding: 0.9rem 1.1rem;
		background: var(--surface);
		border: 1px solid var(--line);
		border-left: 3px solid var(--important, var(--line));
		border-radius: 12px;
	}
	.briefing strong {
		display: block;
		margin-bottom: 0.25rem;
		font: 600 0.8rem var(--body);
		letter-spacing: 0;
		color: var(--ink-soft);
	}
	.briefing p {
		margin: 0;
	}
	.briefing ul {
		margin: 0.5rem 0 0;
		padding-left: 1.1rem;
	}
	.briefing li {
		margin-top: 0.2rem;
	}
	.briefing b {
		font-weight: 600;
		margin-right: 0.35rem;
	}
	.briefing .small {
		margin-top: 0.5rem;
		font-size: 0.8rem;
		color: var(--ink-soft);
	}
	.results {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-top: 1.25rem;
		padding: 0.5rem 0.6rem;
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: var(--radius);
	}
	/* A phone has these in its bar at the bottom. */
	@media (max-width: 44rem) {
		.stepper {
			display: none;
		}
	}
	.results > span {
		flex: 1;
		min-width: 8rem;
		font-size: 0.9rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sender {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.6rem;
		margin-bottom: 0.6rem;
	}
	.tools {
		position: relative;
		margin: 0.5rem 0 0;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.2rem;
	}
	.tools svg {
		width: 1rem;
		height: 1rem;
		stroke: currentColor;
		fill: none;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.close { margin-left: auto; }
	.mailbar, .scrim { display: none; }
	.quick-reply {
		width: 100%;
		padding: 0.85rem 1rem;
		color: var(--ink-soft);
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: var(--radius);
		text-align: left;
		cursor: pointer;
	}
	.quick-reply:hover { border-color: var(--important); }
	.tools:not(.sheet) .secondary {
		position: absolute;
		top: calc(100% + 0.35rem);
		right: 0;
		width: min(100%, 18rem);
		max-height: 52dvh;
		overflow-y: auto;
		background: var(--surface);
		box-shadow: var(--shadow);
		border: 1px solid var(--line);
		border-radius: var(--radius);
		z-index: var(--z-dropdown);
		padding: 0.35rem;
	}
	.tools:not(.sheet) .secondary .btn {
		width: 100%;
		text-align: left;
		justify-content: space-between;
		border: 0;
		font-weight: 500;
		white-space: normal;
		overflow-wrap: anywhere;
	}
	/* A phone: a smaller subject, and the sender as one quiet line with their tag. Changing where
	   their mail goes, their picture and all their mail are in the sheet behind More. */
	@media (max-width: 44rem) {
		.page-head h1 {
			font-size: 1.45rem;
		}
		.sender {
			gap: 0.5rem;
			margin: 0.35rem 0 0.2rem;
			color: var(--ink-soft);
			font-size: 0.92rem;
		}
		.sheet.more .wide-only { display: none; }
		.sheet .secondary { display: contents; }
	}
	/* A phone: the actions would fill the screen above the mail. The main ones sit in a bar at the
	   bottom, within reach of the thumb; "More" brings up all of them as a sheet above it. */
	@media (max-width: 44rem) {
		.sheet:not(.more) {
			display: none;
		}
		.tools.sheet.more {
			position: fixed;
			left: 0;
			right: 0;
			bottom: var(--mailbar, 0px);
			z-index: var(--z-sheet);
			margin: 0;
			padding: 1rem 1rem 1.1rem;
			border-radius: 18px 18px 0 0;
			background: var(--surface);
			box-shadow: var(--shadow);
		}
		/* The sheet is a plain list of actions, one per line, like the phone's own action sheets. */
		.tools.sheet.more {
			flex-direction: column;
			flex-wrap: nowrap;
			align-items: stretch;
			gap: 0;
			max-height: 72dvh;
			overflow-y: auto;
			overscroll-behavior: contain;
			padding: 0.5rem 0.5rem 0.6rem;
		}
		.tools.sheet.more :global(.btn) {
			justify-content: flex-start;
			width: 100%;
			min-height: 2.9rem;
			padding: 0 0.9rem;
			border: 0;
			border-radius: 10px;
			background: none;
			color: var(--ink);
			font-size: 1rem;
			font-weight: 500;
			white-space: normal;
			text-align: left;
		}
		.tools.sheet.more :global(.btn:active) {
			background: var(--paper);
		}
		.tools.sheet.more :global(.delay) {
			display: block;
		}
		.tools.sheet.more :global(.btn.danger) {
			color: var(--junk);
		}
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: var(--z-scrim);
			border: 0;
			background: var(--scrim);
		}
		.mailbar {
			position: fixed;
			left: 0;
			right: 0;
			bottom: 0;
			z-index: var(--z-bar);
			display: flex;
			padding: 0.2rem calc(0.25rem + env(safe-area-inset-right)) env(safe-area-inset-bottom) calc(0.25rem + env(safe-area-inset-left));
			background: color-mix(in srgb, var(--paper) 92%, transparent);
			backdrop-filter: blur(8px);
			border-top: 1px solid var(--line);
		}
		.mailbar button {
			flex: 1;
			display: grid;
			justify-items: center;
			align-content: center;
			gap: 0.15rem;
			min-height: 3.4rem;
			border: 0;
			border-radius: 12px;
			background: none;
			color: var(--ink-soft);
			font: 600 0.72rem var(--body);
			cursor: pointer;
		}
		.mailbar button[aria-expanded='true'] {
			color: var(--important);
		}
		.mailbar button:disabled {
			opacity: 0.5;
		}
		.mailbar svg {
			width: 1.5rem;
			height: 1.5rem;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.8;
			stroke-linejoin: round;
			stroke-linecap: round;
		}
	}
	/* One slim line where there is the width for it, like the bar of places (+layout.svelte). */
	@media (min-width: 40rem) and (max-width: 44rem) {
		.mailbar {
			padding-top: 0;
			padding-bottom: max(0px, env(safe-area-inset-bottom) - 0.75rem);
		}
		.mailbar button {
			display: flex;
			align-items: center;
			justify-content: center;
			gap: 0.35rem;
			min-height: 2.75rem;
		}
		.mailbar svg {
			width: 1.2rem;
			height: 1.2rem;
		}
	}
	.page-head .delayed {
		color: var(--feed);
		font-weight: 600;
	}
	/* Your own words, set apart from the mail by the signal colour of a sticky note. */
	.note {
		display: flex;
		align-items: flex-start;
		gap: 0.75rem;
		margin: 0.6rem 0 0.2rem;
		padding: 0.55rem 0.8rem;
		border-left: 4px solid var(--signal);
		border-radius: 0 9px 9px 0;
		background: color-mix(in srgb, var(--signal) 16%, var(--surface));
		max-width: 60rem;
	}
	.note p {
		flex: 1;
		margin: 0;
		color: var(--ink);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-width: none;
	}
	.note.editing {
		display: grid;
		gap: 0.4rem;
	}
	.note label {
		font-weight: 600;
		font-size: 0.9rem;
	}
	.note textarea {
		width: 100%;
		padding: 0.5rem 0.65rem;
		border: 1px solid var(--line);
		border-radius: 9px;
		background: var(--surface);
		resize: vertical;
	}
	.note-tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.875rem;
	}
</style>
