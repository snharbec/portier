import { goto } from '$app/navigation';
import { fetchAhead, offlineUser } from './offline.svelte.ts';
import type { SwipeAction } from './swipe.ts';
import { api, setRequestToken, setStoredHandler, setUnauthorizedHandler, type Account, type Category, type Counts, type SavedSearch, type User } from './api.ts';

/** Session-wide state. `tick` changes whenever the server reports new or changed mail. */
export const app = $state({
	ready: false,
	user: null as User | null,
	setupNeeded: false,
	openRegistration: false,
	/** Whether the server can turn Office documents into previews (LibreOffice installed). */
	officePreviews: false,
	counts: {
		screener: 0,
		unread_important: 0,
		unread_flagged: 0,
		unread_feed: 0,
		unread_junk: 0,
		unread_delayed: 0,
		unread_archive: 0,
		unread_trash: 0,
		delayed: 0,
		drafts: 0
	} as Counts,
	accounts: [] as Account[],
	/** Searches saved under a name, shown in the side bar. */
	searches: [] as SavedSearch[],
	/** What sliding a mail left or right does; set in Settings. */
	swipe: { left: ['trash'], right: ['read'] } as { left: SwipeAction[]; right: SwipeAction[] },
	/** Weeks after which read Home conversations are archived automatically; 0 is off. */
	autoArchiveWeeks: 0,
	/** A single mail on its own page: stepping to the mail before or after it in its list, for
	 *  the arrows in a phone's top bar. Null on every other page. */
	stepper: null as null | { previous: () => void; next: () => void; hasPrevious: boolean; hasNext: boolean },
	/** Where Home mail is forwarded as it arrives; empty is off. */
	forwardHomeTo: '',
	/** The split view the reader chose: the opened mail beside the mail list, or below it. */
	split: 'off' as 'off' | 'beside' | 'below',
	/** Split view is chosen and possible right now (on a mail list). */
	splitActive: false,
	/** Set while the app shows mail kept on this device because the server cannot be reached: when it was kept. */
	storedSince: null as number | null,
	/** Short message about the last action, shown for a few seconds. */
	notice: '',
	/** Token that takes back the action the notice is about, while that is possible. */
	undo: '',
	tick: 0
});

let events: EventSource | null = null;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;

setStoredHandler((since) => {
	// The oldest of what is shown is what the reader should know about.
	app.storedSince = since === null ? null : Math.min(since, app.storedSince ?? since);
});

setUnauthorizedHandler(() => {
	draftWindow.id = null;
	setRequestToken('');
	offlineUser(null);
	app.user = null;
	events?.close();
	events = null;
});

export async function loadSession() {
	const me = await api.get<{
		user: User | null;
		setup_needed: boolean;
		open_registration: boolean;
		office_previews: boolean;
		token: string | null;
	}>('/me');
	// The token every changing request and every download carries from now on.
	setRequestToken(me.token ?? '');
	app.user = me.user;
	app.setupNeeded = me.setup_needed;
	app.openRegistration = me.open_registration;
	app.officePreviews = me.office_previews;
	app.ready = true;
	// Mail kept on this device is this user's, or nobody's.
	await offlineUser(app.user?.id ?? null);
	if (app.user) {
		await Promise.all([refreshCounts(), refreshAccounts(), refreshSettings()]);
		connectEvents();
		fetchAhead();
	}
}

/** Everything the side bar counts: unread mail, waiting senders, drafts and saved searches. */
export async function refreshCounts() {
	const [counts, searches] = await Promise.all([api.get<Counts>('/counts'), api.get<SavedSearch[]>('/searches')]);
	app.counts = counts;
	app.searches = searches;
}

export async function refreshSettings() {
	const settings = await api.get<{
		swipe_left: SwipeAction[];
		swipe_right: SwipeAction[];
		auto_archive_weeks: number;
		forward_home_to: string;
	}>('/settings');
	app.swipe = { left: settings.swipe_left, right: settings.swipe_right };
	app.autoArchiveWeeks = settings.auto_archive_weeks;
	app.forwardHomeTo = settings.forward_home_to;
}

/**
 * Asks the server for everything: the counts, the accounts, the settings, and — because `tick`
 * changes — whatever list or mail is open. The lists and mails themselves are asked for by the
 * page that shows them, which watches `tick`.
 */
export async function refreshAll() {
	await Promise.all([refreshCounts(), refreshAccounts(), refreshSettings()]);
	app.tick += 1;
}

let noticeTimer: ReturnType<typeof setTimeout> | undefined;

/** How long an action can be undone; the server keeps it a little longer. */
const UNDO_MS = 4000;

/**
 * Says what happened, at the bottom of the window. With `undo`, the token an action came back
 * with, the notice offers to take the action back for as long as that is possible.
 */
export function notify(text: string, undo = '') {
	app.notice = text;
	app.undo = undo;
	clearTimeout(noticeTimer);
	noticeTimer = setTimeout(
		() => {
			app.notice = '';
			app.undo = '';
		},
		undo ? UNDO_MS : 5000
	);
}

/** Takes back the action the notice is about. */
export async function undoLast() {
	const token = app.undo;
	if (!token) return;
	app.undo = '';
	try {
		const undone = await api.post<{ draft: number | null }>(`/undo/${token}`);
		notify('Undone');
		app.tick += 1;
		refreshCounts().catch(() => {});
		// A mail that was about to be sent is a draft again: back to writing it.
		if (undone.draft !== null) goto(`/compose/${undone.draft}`);
	} catch (e) {
		notify((e as Error).message);
	}
}

export async function refreshAccounts() {
	app.accounts = await api.get<Account[]>('/accounts');
}

function connectEvents() {
	events?.close();
	events = new EventSource('/api/events');
	events.onmessage = (event) => {
		if (event.data === 'send_failed') {
			notify('A mail could not be sent. It is back in Drafts, with the reason.');
		} else if (event.data === 'forward_failed') {
			notify('A mail could not be forwarded: the mail server did not take it.');
		}
		// A sync batch sends many events; fold them into one reload.
		clearTimeout(refreshTimer);
		refreshTimer = setTimeout(() => {
			app.tick += 1;
			refreshCounts().catch(() => {});
			fetchAhead();
		}, 400);
	};
}

export async function logout() {
	if (draftWindow.id !== null) {
		draftWindow.minimized = false;
		notify('Save and close or discard your open draft before signing out.');
		return;
	}
	await api.post('/logout');
	await offlineUser(null);
	events?.close();
	events = null;
	app.user = null;
}

export async function classify(senderId: number, category: Category | null) {
	await api.post(`/senders/${senderId}/category`, { category });
	app.tick += 1;
	// A count refresh failure must not put a successfully screened sender back in the queue.
	await refreshCounts().catch(() => notify('Could not refresh mailbox counts'));
}

export const categoryNames: Record<Category, string> = {
	important: 'Home',
	feed: 'Nice to know',
	junk: 'Junk'
};

/** Forwards one mail to the address saved under Settings, Forwarding; it can be undone briefly. */
export async function forwardToSaved(messageId: number) {
	try {
		const { to, undo } = await api.post<{ to: string; undo: string }>(`/messages/${messageId}/forward-home`);
		notify(`Forwarded to ${to}`, undo);
	} catch (e) {
		notify((e as Error).message);
	}
}

/** One desktop writing window stays mounted across mailbox navigation. */
export const draftWindow = $state({ id: null as number | null, minimized: false, starting: false });

export async function createDraft(kind: string, sourceMessage?: number, to = '') {
	const { id } = await api.post<{ id: number }>('/drafts', { kind, source_message: sourceMessage, to });
	return id;
}

/** Starts a draft and returns the composer path for it. */
export async function startDraft(kind: string, sourceMessage?: number, to?: string): Promise<string> {
	const id = await createDraft(kind, sourceMessage, to);
	rememberDraftReturn(id);
	return `/compose/${id}`;
}

/** Opens the composer on a new, empty mail; a failure shows as a notice. */
export async function writeNew() {
	if (draftWindow.starting) return;
	if (draftWindow.id !== null) {
		draftWindow.minimized = false;
		return;
	}
	draftWindow.starting = true;
	const user = app.user?.id;
	try {
		if (matchMedia('(max-width: 44rem)').matches) {
			goto(await startDraft('new'));
		} else {
			const id = await createDraft('new');
			if (user !== app.user?.id) return;
			draftWindow.minimized = false;
			draftWindow.id = id;
			refreshCounts().catch(() => notify('Could not refresh mailbox counts'));
		}
	} catch (e) {
		notify((e as Error).message);
	} finally {
		draftWindow.starting = false;
	}
}

/** Notes the page a draft is opened from, for `draftReturnPath`. */
export function rememberDraftReturn(id: number) {
	try {
		sessionStorage.setItem(RETURN_KEY + id, location.pathname + location.search);
	} catch {
		// No storage: the composer leaves to the Drafts list instead.
	}
}

const RETURN_KEY = 'emscreen.compose.from.';

/**
 * The page a draft was started on, to go back to once it is sent or discarded. Named outright
 * instead of stepping back in the browser's history: the frames that show mail bodies can leave
 * entries of their own there, and stepping back then ends up somewhere else.
 */
export function draftReturnPath(id: string | undefined): string {
	try {
		const from = sessionStorage.getItem(RETURN_KEY + id);
		sessionStorage.removeItem(RETURN_KEY + id);
		if (from?.startsWith('/') && !from.startsWith('/compose')) return from;
	} catch {
		// See rememberDraftReturn().
	}
	return '/drafts';
}
