<script lang="ts">
	import '../app.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { app, draftWindow, loadSession, logout, notify, refreshAll, writeNew, undoLast } from '#lib/app.svelte.ts';
	import DraftWindow from '#lib/components/DraftWindow.svelte';
	import type { SavedSearch } from '#lib/api.ts';
	import KeyHelp from '#lib/components/KeyHelp.svelte';
	import CommandPalette from '#lib/components/CommandPalette.svelte';
	import { commands, type Command } from '#lib/commands.svelte.ts';
	import Login from '#lib/components/Login.svelte';
	import LayoutMenu from '#lib/components/LayoutMenu.svelte';
	import { changeLayout, layout } from '#lib/layout.svelte.ts';
	import ThreadView from '#lib/components/ThreadView.svelte';
	import { carriesMail, dropOn, dropTargets } from '#lib/drag.ts';
	import { fullDate } from '#lib/format.ts';
	import { runSearch, scheduleSearch, search } from '#lib/search.svelte.ts';
	import SearchFilters from '#lib/components/SearchFilters.svelte';
	import { onMount, tick } from 'svelte';

	let { children } = $props();
	let menuOpen = $state(false);
	/** On a phone the search field shows only when asked for (or on the results page). */
	let searchOpen = $state(false);
	/** Height of the bar of places at the bottom of a phone screen; 0 where there is none. */
	let tabsHeight = $state(0);
	let loadError = $state('');
	/** The page is scrolled past its big title: a phone shows the title in the top bar instead. */
	let scrolled = $state(false);

	let offline = $state(false);

	onMount(() => {
		let again: ReturnType<typeof setTimeout> | undefined;
		// The app itself is stored on the device and opens without the server. Until the server
		// answers (no connection, or the VPN to it is off), it keeps trying by itself.
		const start = () => {
			clearTimeout(again);
			loadSession()
				.then(() => (loadError = ''))
				.catch((e) => {
					loadError = e.message;
					again = setTimeout(start, 5000);
				});
		};
		offline = !navigator.onLine;
		start();
		const online = () => {
			offline = false;
			if (!app.ready) start();
			// Back on the network: what is shown from this device is read anew.
			else app.tick += 1;
		};
		const gone = () => (offline = true);
		window.addEventListener('online', online);
		window.addEventListener('offline', gone);
		return () => {
			clearTimeout(again);
			window.removeEventListener('online', online);
			window.removeEventListener('offline', gone);
		};
	});

	// `badge` is the number of unseen conversations (for the Screener waiting senders, for Drafts
	// the drafts). `quiet` lists show it without the signal colour: they do not ask for attention.
	const places = $derived([
		{ group: 1, href: '/', icon: 'M4 13.5 6.5 5h11L20 13.5V19H4zM4 13.5h4.5l1 2.5h5l1-2.5H20', label: 'Home', hint: 'Mail from people you let in', key: 'H', badge: app.counts.unread_important },
		{ group: 1, href: '/important', icon: 'M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8L3.5 9.7l5.9-.9z', label: 'Important', hint: 'Conversations you set apart', key: 'I', badge: app.counts.unread_flagged },
		{ group: 1, href: '/delayed', icon: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4.5l3 2', label: 'Delayed', hint: 'Waiting to return to Home', key: 'D', badge: app.counts.unread_delayed, quiet: true },
		{ group: 1, href: '/feed', icon: 'M5 5h11v14H7a2 2 0 0 1-2-2zM16 9h3v8a2 2 0 0 1-2 2M8 9h5M8 12.5h5M8 16h3', label: 'Nice to know', hint: 'Newsletters and updates, ready to read', key: 'N', badge: app.counts.unread_feed, quiet: true },
		{ group: 2, href: '/screener', icon: 'M4 5h16l-6 7.5V19l-4-2v-4.5z', label: 'Screener', hint: 'New senders waiting for your decision', key: '2', badge: app.counts.screener },
		{ group: 3, href: '/files', icon: 'M20 11.5l-8.1 8.1a5 5 0 0 1-7.1-7.1l8.5-8.5a3.3 3.3 0 0 1 4.7 4.7l-8.5 8.5a1.7 1.7 0 0 1-2.4-2.4l7.8-7.8', label: 'Attachments', hint: 'Files from the last four weeks', key: '4', badge: 0 },
		{ group: 4, href: '/archive', icon: 'M4 5h16v4H4zM5.5 9v10h13V9M10 13h4', label: 'Archive', hint: 'Mail you filed away', key: '', badge: app.counts.unread_archive, quiet: true },
		{ group: 4, href: '/sent', icon: 'M21 3L10.5 13.5M21 3l-6.5 18-4-7.5-7.5-4z', label: 'Sent', hint: '', key: '', badge: 0 },
		{ group: 4, href: '/drafts', icon: 'M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 3L8 18.5zM14.5 6l3 3', label: 'Drafts', hint: '', key: '', badge: app.counts.drafts },
		{ group: 4, href: '/junk', icon: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM5.7 5.7l12.6 12.6', label: 'Junk', hint: 'Senders you turned away', key: '', badge: app.counts.unread_junk, quiet: true },
		{ group: 4, href: '/trash', icon: 'M5 7h14M10 7V4.5h4V7M7 7l.8 12h8.4L17 7M10.5 10.5v5M13.5 10.5v5', label: 'Trash', hint: 'Mail you deleted', key: '', badge: app.counts.unread_trash, quiet: true },
		{ group: 5, href: '/settings', icon: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5', label: 'Settings', hint: 'Mail accounts, senders, users', key: '', badge: 0 }
	]);
	// What each group holds: reading lists, the Screener, attachments, put-away mail, settings.
	/** A capital letter is typed with Shift. */
	const keyLabel = (key: string) => (/^[A-Z]$/.test(key) ? `Shift ${key}` : key);
	let keyHelp: KeyHelp | undefined = $state();
	const startsGroup = (index: number) => index > 0 && places[index].group !== places[index - 1].group;
	const here = $derived(
		places.find((p) => p.href === page.url.pathname)?.label ??
			(page.url.pathname.startsWith('/thread/')
				? 'Mail'
				: page.url.pathname.startsWith('/compose/')
					? 'Writing'
					: page.url.pathname === '/search'
						? 'Search'
						: 'Portier')
	);
	/** The places in the bar at the bottom of a window too narrow for the side bar; everything
	 *  else is under "More". A phone has room for the first four only: the rest are marked
	 *  `extra` and shown where the bar is wider (a tablet, a browser window). */
	const tabs = $derived(
		['/', '/important', '/feed', '/screener', '/delayed', '/archive', '/sent'].map((href, index) => ({
			...places.find((p) => p.href === href)!,
			extra: index >= 4,
		})),
	);
	/** A single mail has its own bar there, and writing needs the room for the keyboard. */
	const tabsShown = $derived(!page.url.pathname.startsWith('/thread/') && !page.url.pathname.startsWith('/compose/'));
	const searching = $derived(searchOpen || page.url.pathname === '/search');

	// Whatever sits at the bottom of the window (the toast, the selection bar) keeps clear of the bar.
	$effect(() => {
		document.documentElement.style.setProperty('--tabs', `${tabsShown ? tabsHeight : 0}px`);
	});

	async function focusSearch(withFilters = false) {
		if (phone || edge) searchOpen = true;
		await tick();
		if (withFilters) filters?.show();
		else {
			searchField?.focus();
			searchField?.select();
		}
	}

	function toggleSearch() {
		if (searchOpen && page.url.pathname !== '/search') searchOpen = false;
		else focusSearch();
	}

	let searchField: HTMLInputElement | undefined = $state();
	let filters = $state<ReturnType<typeof SearchFilters>>();

	/** Typing searches after a short pause and shows the results page. */
	function searchTyped() {
		scheduleSearch();
		if (page.url.pathname !== '/search' || page.url.search) goto('/search', { reset: false });
	}

	function applySearch(query: string) {
		searchOpen = false;
		search.query = query;
		runSearch();
		if (page.url.pathname !== '/search' || page.url.search) goto('/search', { reset: false });
	}

	const searchIcon = 'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20';

	/** Whether the refresh button is asking the server right now. */
	let reloading = $state(false);

	/** A saved search is the one being shown when its query is what the results answer. */
	const showing = (saved: SavedSearch) => page.url.pathname === '/search' && search.answered.trim() === saved.query;

	function openSaved(saved: SavedSearch) {
		menuOpen = false;
		search.query = saved.query;
		runSearch();
	}

	// ---- Split view: the opened mail beside the mail list, or below it ----
	const SPLIT_KEY = 'emscreen.split';
	const listPages = ['/', '/important', '/delayed', '/feed', '/archive', '/sent', '/junk', '/trash', '/search'];
	let roomy = $state(false);
	let phone = $state(false);
	/** Too small for a list and a mail at once: mail opens on its own page. */
	let tiny = $state(false);
	let explicitSplit = false;
	/** Height of the top bar, which differs between wide and narrow windows. */
	let headerHeight = $state(57);
	/** An iPhone Duo keeps a strip of its right edge for the clock, the battery and the camera,
	 *  closed as well as opened and held sideways. They take only the top of it: the buttons of
	 *  the top bar stand below them, and the page begins at the top of the screen. */
	let edge = $state(false);
	let storedHeight = $state(0);
	let searchHeight = $state(0);
	/** What the page has to stay below. With the buttons at the edge, only the search field while
	 *  it is open, and the notice that the server is away. */
	const barHeight = $derived(edge ? (app.storedSince ? storedHeight : 0) + (searching ? searchHeight : 0) : headerHeight);

	onMount(() => {
		// The safe areas are known to style sheets only; an unseen element takes them as padding.
		const probe = document.createElement('div');
		probe.style.cssText =
			'position:fixed;visibility:hidden;pointer-events:none;padding:0 env(safe-area-inset-right) 0 env(safe-area-inset-left)';
		document.body.append(probe);
		const measure = () => {
			const { paddingLeft, paddingRight } = getComputedStyle(probe);
			// A notch counts at both sides alike; a strip wide enough for buttons is at one only.
			edge = parseFloat(paddingRight) - parseFloat(paddingLeft) >= 60 && matchMedia('(max-width: 68.99rem)').matches;
		};
		measure();
		const observer = new ResizeObserver(measure);
		observer.observe(probe, { box: 'border-box' });
		window.addEventListener('resize', measure);
		return () => {
			observer.disconnect();
			window.removeEventListener('resize', measure);
			probe.remove();
		};
	});

	onMount(() => {
		try {
			const stored = localStorage.getItem(SPLIT_KEY);
			// '1' is what earlier versions stored for the only split there was.
			app.split = stored === 'below' ? 'below' : stored === 'beside' || stored === '1' ? 'beside' : 'off';
			explicitSplit = stored !== null;
		} catch {
			// No storage: the choice lasts until the page is reloaded.
		}
		// A list and a mail side by side need about 900 px; a narrower window stacks them instead.
		const wide = window.matchMedia('(min-width: 56rem)');
		const narrow = window.matchMedia('(max-width: 44rem)');
		const small = window.matchMedia('(max-width: 39.99rem)');
		// A foldable phone opened and held upright: the mail goes below the list.
		const unfolded = window.matchMedia('(min-width: 40rem) and (max-width: 44rem) and (min-height: 40rem) and (pointer: coarse)');
		const update = () => {
			roomy = wide.matches;
			tiny = small.matches;
			phone = narrow.matches;
			if (!explicitSplit) app.split = roomy ? 'beside' : unfolded.matches ? 'below' : 'off';
		};
		update();
		const queries = [wide, narrow, small, unfolded];
		for (const query of queries) query.addEventListener('change', update);
		return () => {
			for (const query of queries) query.removeEventListener('change', update);
		};
	});

	const onList = $derived(listPages.includes(page.url.pathname));
	$effect(() => {
		app.splitActive = !tiny && app.split !== 'off' && onList;
		const opened = page.url.searchParams.get('open');
		if (onList && (tiny || (!roomy && !explicitSplit && app.split === 'off')) && opened && /^\d+$/.test(opened)) {
			goto(`/thread/${opened}`, { replace: true });
		}
	});
	const stacked = $derived(app.split === 'below' || !roomy);
	const openId = $derived(app.splitActive ? page.url.searchParams.get('open') : null);
	let pane: HTMLElement | undefined = $state();

	// Keep the desktop list stable when opening or closing mail. Never auto-open an unseen message.
	const showPane = $derived(app.splitActive && (openId !== null || (!stacked && app.accounts.length > 0 && page.url.pathname !== '/search')));

	// Another mail starts at its top, and its row stays in view when the list gives up room for it.
	$effect(() => {
		if (!openId) return;
		if (pane) pane.scrollTop = 0;
		// After the list has taken its new size and marked the row.
		requestAnimationFrame(() => document.querySelector('main a[data-row].open')?.scrollIntoView({ block: 'nearest' }));
	});

	/**
	 * Arrow keys on a mail list: in split view they open the row after or before the opened one,
	 * otherwise they move the focus from row to row (Enter opens). False when there is no list.
	 */
	function stepRow(step: -1 | 1): boolean {
		const rows = [...document.querySelectorAll<HTMLElement>('main a[data-row]')].filter((row) => row.offsetParent);
		if (!rows.length) return false;
		const at = app.splitActive
			? rows.findIndex((row) => row.classList.contains('open'))
			: rows.indexOf(document.activeElement as HTMLElement);
		const next = at < 0 ? rows[0] : rows[at + step];
		if (!next) return true;
		if (app.splitActive) next.click();
		else next.focus();
		next.scrollIntoView({ block: 'nearest' });
		return true;
	}

	/** Space and Backspace page through the mail: its pane in split view, otherwise the window. */
	function pageMail(step: -1 | 1) {
		if (showPane) pane?.scrollBy({ top: step * pane.clientHeight * 0.9 });
		else window.scrollBy({ top: step * (window.innerHeight - barHeight) * 0.9 });
	}

	function chooseSplit(choice: typeof app.split) {
		explicitSplit = true;
		app.split = choice;
		if (choice === 'off' && openId) goto(page.url.pathname, { replace: true, reset: false });
		try {
			localStorage.setItem(SPLIT_KEY, app.split);
		} catch {
			// See above.
		}
	}

	// ---- The divider between list and mail, dragged to give either more room ----
	const SIZE_KEY = 'emscreen.split.size';
	const DEFAULT_SIZE = { width: 390, share: 0.4 };
	/** Width of the list beside the mail in pixels; share of the height it takes above the mail. */
	let size = $state({ ...DEFAULT_SIZE });
	let mainElement: HTMLElement | undefined = $state();
	let dragging = $state(false);
	/** Room the two parts share, as measured. The tracks are given in whole pixels worked out
	    here, not as percentages for the browser to resolve: the divider then sits at the same
	    place on every page and in every browser, whatever the list holds. */
	let mainWidth = $state(1200);
	let mainHeight = $state(700);
	const listWidth = $derived(Math.round(Math.min(Math.max(size.width, 256), Math.max(256, mainWidth - 336))));
	const listHeight = $derived(Math.round(Math.min(Math.max(size.share, 0.15), 0.8) * mainHeight));
	/** Where on the divider it was grabbed, so it does not jump under the pointer. */
	let grab = 0;

	onMount(() => {
		try {
			const stored = JSON.parse(localStorage.getItem(SIZE_KEY) ?? '{}');
			if (Number.isFinite(stored.width)) size.width = stored.width;
			if (Number.isFinite(stored.share)) size.share = stored.share;
		} catch {
			// No storage, or nothing usable in it: the default sizes.
		}
	});

	const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), Math.max(low, high));

	/** Both parts keep enough room to stay usable. */
	function resize(width: number, share: number) {
		const room = mainElement?.clientWidth ?? 1200;
		size.width = Math.round(clamp(width, 256, room - 336));
		size.share = Math.round(clamp(share, 0.15, 0.8) * 1000) / 1000;
	}

	function saveSize() {
		try {
			localStorage.setItem(SIZE_KEY, JSON.stringify(size));
		} catch {
			// See above.
		}
	}

	function dividerDown(event: PointerEvent) {
		if (event.button !== 0) return;
		event.preventDefault();
		const divider = event.currentTarget as HTMLElement;
		divider.setPointerCapture(event.pointerId);
		const edge = divider.getBoundingClientRect();
		grab = stacked ? event.clientY - edge.top : event.clientX - edge.left;
		dragging = true;
	}

	function dividerMove(event: PointerEvent) {
		if (!dragging || !mainElement) return;
		const box = mainElement.getBoundingClientRect();
		if (stacked) resize(size.width, (event.clientY - grab - box.top) / box.height);
		else resize(event.clientX - grab - box.left, size.share);
	}

	function dividerUp() {
		if (!dragging) return;
		dragging = false;
		saveSize();
	}

	function dividerKey(event: KeyboardEvent) {
		const step = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
		if (!step) return;
		event.preventDefault();
		if (stacked) resize(size.width, size.share + step * 0.04);
		else resize(size.width + step * 32, size.share);
		saveSize();
	}

	function dividerReset() {
		if (stacked) size.share = DEFAULT_SIZE.share;
		else size.width = DEFAULT_SIZE.width;
		saveSize();
	}

	/** Side bar entry a dragged conversation is over, for highlighting. */
	let dropAt = $state<string | null>(null);

	function dragover(event: DragEvent, href: string) {
		if (!dropTargets[href] || !carriesMail(event)) return;
		event.preventDefault();
		event.dataTransfer!.dropEffect = 'move';
		dropAt = href;
	}

	function drop(event: DragEvent, href: string) {
		if (!dropTargets[href] || !carriesMail(event)) return;
		event.preventDefault();
		dropAt = null;
		dropOn(href, event);
	}

	const writeLabel = $derived(draftWindow.id === null ? 'New mail' : 'Resume draft');

	/** Asks the server for everything again: counts, accounts, settings, and the open view. */
	async function reload() {
		if (reloading) return;
		reloading = true;
		try {
			await refreshAll();
		} catch (e) {
			notify(`Could not reload from the server: ${(e as Error).message}`);
		} finally {
			reloading = false;
		}
	}

	let palette = $state<ReturnType<typeof CommandPalette>>();
	const paletteItems = $derived.by((): Command[] => [
		{ group: 'Mail', label: writeLabel, key: 'C', run: writeNew },
		{ group: 'Mail', label: 'Search mail', key: '/', run: () => focusSearch() },
		{ group: 'Mail', label: 'Add search filters', run: () => focusSearch(true) },
		...commands.reader,
		...(app.undo ? [{ group: 'Mail', label: 'Undo last action', key: 'Ctrl Z', run: undoLast }] : []),
		...places.map((p) => ({ group: 'Go to', label: p.label, key: keyLabel(p.key), run: () => goto(p.href) })),
		...app.searches.map((saved) => ({ group: 'Saved search', label: saved.name, run: () => applySearch(saved.query) })),
		...[
			['Mail accounts', 'accounts'], ['Senders and groups', 'senders'], ['Templates', 'templates'],
			['Appearance and themes', 'look'], ['Forwarding', 'forward'], ['Offline mail', 'device'], ['Password', 'password']
		].map(([label, section]) => ({ group: 'Settings', label, run: () => goto('/settings#' + section) })),
		{ group: 'Help', label: 'Keyboard shortcuts', key: '?', run: () => keyHelp?.toggle() }
	]);

	function openPalette() {
		menuOpen = false;
		palette?.show();
	}

	function onkeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement;
		const typing = target.closest('input, textarea, select, [contenteditable="true"]');
		if (event.defaultPrevented || event.isComposing) return;
		// Dialogs, open popovers and the inline composer own their keyboard input.
		if (document.querySelector('dialog[open], :popover-open') || target.closest('.composer, .tools.more')) return;
		if (app.user && (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey &&
			event.key.toLowerCase() === 'k' && (!typing || target === searchField)) {
			event.preventDefault();
			if (!event.repeat) openPalette();
			return;
		}
		if (event.key === 'Escape') menuOpen = searchOpen = false;
		// From the search field, the arrows step into the results below it.
		if (target === searchField && (event.key === 'ArrowDown' || event.key === 'ArrowUp') && app.user) {
			if (!event.metaKey && !event.ctrlKey && !event.altKey && stepRow(event.key === 'ArrowDown' ? 1 : -1)) {
				event.preventDefault();
			}
			return;
		}
		if (typing || !app.user) return;
		// Ctrl with an arrow pages through the mail, like Space and Backspace.
		const arrow = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
		if (arrow && event.ctrlKey && !event.metaKey && !event.altKey) {
			event.preventDefault();
			pageMail(arrow);
			return;
		}
		// Ctrl+Z (Cmd+Z) takes back the action the notice at the bottom is about.
		if (event.key === 'z' && (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && app.undo) {
			event.preventDefault();
			undoLast();
			return;
		}
		if (event.metaKey || event.ctrlKey || event.altKey) return;
		const place = places.find((p) => p.key === event.key);
		if (place) goto(place.href);
		// Home and Nice to know keep the digits they had before their letters.
		else if (event.key === '1') goto('/');
		else if (event.key === '3') goto('/feed');
		else if (event.key === '?') keyHelp?.toggle();
		else if (event.key === 'c') writeNew();
		else if (event.key === '/') {
			event.preventDefault();
			focusSearch();
		} else if (event.key === 'm') menuOpen = !menuOpen;
		else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			// The divider of the split view uses the arrows itself.
			if (target.closest('[role="separator"]')) return;
			if (stepRow(event.key === 'ArrowDown' ? 1 : -1)) event.preventDefault();
		} else if (event.key === ' ' || event.key === 'Backspace') {
			// Space on a button presses it.
			if (target.closest('button, summary')) return;
			event.preventDefault();
			pageMail(event.key === ' ' && !event.shiftKey ? 1 : -1);
		}
	}
</script>

<svelte:window {onkeydown} onscroll={() => (scrolled = window.scrollY > 44)} />

{#if loadError && !app.ready}
	<p class="empty">
		{#if offline}
			<strong>You are offline</strong>Your mail is on the Portier server, which cannot be reached without a
			connection.
		{:else}
			<strong>Portier cannot be reached</strong>{loadError} If the server is only reachable through a VPN,
			check that it is on.
		{/if}
		<span class="retry">Trying again by itself.</span>
	</p>
{:else if !app.ready}
	<p class="empty" aria-busy="true">Loading</p>
{:else if !app.user}
	<Login />
{:else}
	<button class="skip" onclick={() => mainElement?.focus()}>Skip to main content</button>
	<header bind:offsetHeight={headerHeight} class:edge class:collapsed={layout.collapsed} style:--header-height="{barHeight}px">
		{#if app.storedSince}
			<p class="stored" role="status" bind:offsetHeight={storedHeight}>
				<strong>The server cannot be reached.</strong>
				You are reading mail kept on this device, as of {fullDate(app.storedSince / 1000)}. Changing anything
				needs a connection.
			</p>
		{/if}
		<div class="bar column" class:scrolled>
			<div class="brand">
				<a href="/"><img src="/favicon.svg" alt="" width="28" height="28" />Portier</a>
				<button class="toggle" aria-label={layout.collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
					aria-expanded={!layout.collapsed} aria-controls="sidebar" onclick={() => changeLayout({ collapsed: !layout.collapsed })}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 5h18v14H3zM10 5v14M6 9h1M6 12h1" /></svg>
				</button>
			</div>
			<button class="btn primary write" onclick={writeNew} disabled={draftWindow.starting} aria-label={writeLabel}>
				{#if edge}
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 3L8 18.5zM14.5 6l3 3" /></svg>
				{:else}
					{writeLabel}
				{/if}
			</button>
			<button class="place" onclick={() => (menuOpen = !menuOpen)} aria-expanded={menuOpen} aria-controls="places">
				<span class="current">{here}</span>
				<span class="wordmark"><img src="/favicon.svg" alt="" width="24" height="24" />Portier</span>
				<svg width="12" height="8" viewBox="0 0 12 8" aria-hidden="true"
					><path d="M1 1.5 6 6.5l5-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" /></svg
				>
			</button>
			<div class="search" class:open={searching} bind:offsetHeight={searchHeight} style:--stored="{app.storedSince ? storedHeight : 0}px">
				<form role="search" onsubmit={(event) => { event.preventDefault(); applySearch(search.query); }}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d={searchIcon} /></svg>
					<input type="search" bind:this={searchField} bind:value={search.query} oninput={searchTyped}
						placeholder="Search mail" aria-label="Search mail" autocomplete="off" spellcheck="false" />
					{#if !search.query}<kbd>/</kbd>{/if}
				</form>
				<SearchFilters bind:this={filters} apply={applySearch} />
			</div>
			<div class="view" role="group" aria-label="Mail controls">
				{#if app.stepper}
					<button class="step" onclick={app.stepper.previous} disabled={!app.stepper.hasPrevious} aria-label="Previous mail">
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 15l6-6 6 6" /></svg>
					</button>
					<button class="step" onclick={app.stepper.next} disabled={!app.stepper.hasNext} aria-label="Next mail">
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
					</button>
				{/if}
				<button class="commands" onclick={openPalette} aria-label="Command palette" aria-haspopup="dialog" title="Command palette (Ctrl or Cmd + K)">
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6l6 6-6 6M13 18h7" /></svg>
				</button>
				<button class="find" onclick={toggleSearch} aria-expanded={searching} aria-label="Search mail">
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d={searchIcon} /></svg>
				</button>
				<button
					class="again"
					onclick={reload}
					disabled={reloading || offline}
					title="Reload the list, the counts and the mail from the server"
					aria-label="Reload from the server"
				>
					<svg viewBox="0 0 24 24" aria-hidden="true" class:spinning={reloading}
						><path d="M23 4v6h-6M20.49 15a9 9 0 1 1-2.12-9.36L23 10" /></svg
					>
				</button>
				{#if onList && !(tiny && page.url.pathname === '/search')}<LayoutMenu choose={chooseSplit} list={here} />{/if}
			</div>
		</div>
	</header>
	{#if menuOpen}
		<button class="scrim" aria-label="Close menu" onclick={() => (menuOpen = false)}></button>
		<nav id="places" class="column" style="--bar: {barHeight}px" aria-label="All places">
			<ul class="sheet">
				<li class="sheet-head">
					<strong>Go to</strong>
					<button class="btn small quiet" onclick={() => (menuOpen = false)}>Close</button>
				</li>
				{#each places as place, index}
					<li class:gap={startsGroup(index)}>
						<a
							href={place.href}
							aria-current={place.href === page.url.pathname ? 'page' : undefined}
							onclick={() => (menuOpen = false)}
						>
							<span class="label">{place.label}</span>
							<span class="hint">{place.hint}</span>
							{#if place.badge}<span class="badge" class:quiet={'quiet' in place}>{place.badge}</span>{/if}
							{#if place.key}<kbd>{keyLabel(place.key)}</kbd>{/if}
						</a>
					</li>
				{/each}
				{#each app.searches as saved (saved.id)}
					<li>
						<a href="/search" aria-current={showing(saved) ? 'page' : undefined} onclick={() => openSaved(saved)}>
							<span class="label">{saved.name}</span>
							<span class="hint">Saved search</span>
							{#if saved.unread}<span class="badge">{saved.unread}</span>{/if}
						</a>
					</li>
				{/each}
				<li class="foot">
					<span class="muted">{app.user.email}</span>
					<button class="btn small reload" onclick={reload} disabled={reloading || offline}>Reload</button>
					<button class="btn small" onclick={logout}>Sign out</button>
				</li>
			</ul>
		</nav>
	{/if}
	{#if tabsShown && !page.url.pathname.startsWith('/settings')}
		<button class="fab" onclick={writeNew} disabled={draftWindow.starting} aria-label={writeLabel}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 3L8 18.5zM14.5 6l3 3" /></svg>
		</button>
	{/if}
	{#if tabsShown}
		<nav class="tabs" class:edge aria-label="Places" bind:offsetHeight={tabsHeight}>
			{#each tabs as place (place.href)}
				<a
					href={place.href}
					class:extra={place.extra}
					aria-current={place.href === page.url.pathname ? 'page' : undefined}
					onclick={() => (menuOpen = false)}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d={place.icon} /></svg>
					<span>{place.label}</span>
					{#if place.badge}<b class:quiet={'quiet' in place}>{place.badge}</b>{/if}
				</a>
			{/each}
			<button onclick={() => (menuOpen = !menuOpen)} aria-expanded={menuOpen} aria-controls="places">
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16" /></svg>
				<span>More</span>
			</button>
		</nav>
	{/if}
	<nav class="rail" id="sidebar" class:collapsed={layout.collapsed} aria-label="Places" style="--bar: {barHeight}px">
		<button class="btn primary compose" onclick={writeNew} disabled={draftWindow.starting} aria-label={writeLabel} title="{writeLabel} (c)">
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
			<span>{writeLabel}</span><kbd>c</kbd>
		</button>
		<ul>
			{#each places as place, index}
				<li class:gap={startsGroup(index) && place.group >= 4}>
					<a
						href={place.href}
						aria-current={place.href === page.url.pathname ? 'page' : undefined}
						title={place.label}
						aria-label={layout.collapsed ? place.label : undefined}
						class:drop={dropAt === place.href}
						ondragover={(event) => dragover(event, place.href)}
						ondragleave={() => (dropAt = null)}
						ondrop={(event) => drop(event, place.href)}
					>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d={place.icon} /></svg>
						<span class="name">{place.label}</span>
						{#if place.badge}<span class="badge" class:quiet={'quiet' in place}>{place.badge}</span>{/if}
					</a>
				</li>
			{/each}
		</ul>
		{#if app.searches.length}
			<h2>Saved searches</h2>
			<ul>
				{#each app.searches as saved (saved.id)}
					<li>
						<a
							href="/search"
							title={layout.collapsed ? saved.name : saved.query}
							aria-label={layout.collapsed ? saved.name : undefined}
							aria-current={showing(saved) ? 'page' : undefined}
							onclick={() => openSaved(saved)}
						>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d={searchIcon} /></svg>
							<span class="name">{saved.name}</span>
							{#if saved.unread}<span class="badge">{saved.unread}</span>{/if}
						</a>
					</li>
				{/each}
			</ul>
		{/if}
		<p class="who">
			<span title={app.user.email}>{app.user.email}</span>
			<button class="btn small quiet" onclick={logout}>Sign out</button>
			<button class="btn small quiet keys" onclick={() => keyHelp?.toggle()}>Keyboard shortcuts <kbd>?</kbd></button>
		</p>
	</nav>
	<main tabindex="-1" class="column" class:edge class:split={showPane} class:stacked={showPane && stacked}
		class:dragging
		bind:this={mainElement}
		bind:clientWidth={mainWidth}
		bind:clientHeight={mainHeight}
		style="--top: {barHeight}px; --list: {listWidth}px; --above: {listHeight}px"
	>
		{#if app.splitActive}
			<div class="list">{@render children()}</div>
		{/if}
		{#if showPane}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
			<div
				class="divider"
				role="separator"
				tabindex="0"
				aria-label="Size of the mail area"
				aria-orientation={stacked ? 'horizontal' : 'vertical'}
				aria-valuenow={stacked ? Math.round(size.share * 100) : size.width}
				title="Drag to resize; double-click for the usual size"
				onpointerdown={dividerDown}
				onpointermove={dividerMove}
				onpointerup={dividerUp}
				onpointercancel={dividerUp}
				onkeydown={dividerKey}
				ondblclick={dividerReset}
			><span class="handle"></span></div>
			<div class="pane" bind:this={pane}>
				{#if openId}
					{#key openId}
						<ThreadView id={openId} embedded />
					{/key}
				{:else}
					<div class="welcome">
						<svg viewBox="0 0 48 48" aria-hidden="true"><path d="M6 12h36v25H6zM6 13l18 14 18-14" /></svg>
						<h2>Select a conversation</h2>
						<p class="keys">Use <kbd>↑</kbd> <kbd>↓</kbd> to read your mail or <kbd>?</kbd> for shortcuts.</p>
					</div>
				{/if}
			</div>
		{/if}
		{#if !app.splitActive}
			{@render children()}
		{/if}
	</main>
	{#if draftWindow.id !== null}
		{#key draftWindow.id}<DraftWindow id={String(draftWindow.id)} />{/key}
	{/if}
	<KeyHelp bind:this={keyHelp} />
	<CommandPalette bind:this={palette} items={paletteItems} />
	{#if app.notice}
		<div class="toast" role="status">
			{app.notice}
			{#if app.undo}
				<button class="undo" onclick={undoLast}>Undo <span class="key">(Ctrl Z)</span></button>
			{/if}
		</div>
	{/if}
{/if}

<style>
	.skip {
		position: fixed;
		top: calc(0.5rem + env(safe-area-inset-top));
		left: 0.75rem;
		transform: translateY(calc(-200% - env(safe-area-inset-top)));
		z-index: var(--z-popover);
		padding: 0.65rem 1rem;
		background: var(--surface);
		color: var(--important);
		border-radius: var(--control-radius);
	}
	.skip:focus { transform: none; }
	main:focus-visible { outline-offset: -2px; }
	.stored {
		margin: 0;
		padding: 0.45rem 1rem;
		background: var(--signal);
		color: var(--signal-ink);
		font-size: 0.925rem;
		text-align: center;
	}
	.stored strong {
		margin-right: 0.4rem;
	}
	.retry {
		display: block;
		margin-top: 0.4rem;
		font-size: 0.9rem;
	}
	header {
		position: sticky;
		top: 0;
		z-index: var(--z-header);
		/* Below the status bar of a phone, whose colour this bar gives (see app.html). */
		padding-top: env(safe-area-inset-top);
		background: var(--surface);
		border-bottom: 1px solid var(--line);
	}
	.bar {
		display: grid;
		/* Write, the menu, the search field, and the Split view buttons. */
		grid-template-columns: auto 1fr auto auto;
		column-gap: 0.75rem;
		align-items: center;
		padding: 0.6rem 0;
	}
	.bar > :first-child {
		justify-self: start;
	}
	.bar .place {
		justify-self: center;
	}
	.bar > :last-child {
		justify-self: end;
	}
	.brand, .wordmark { display: none; }
	.brand a, .toggle {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		text-decoration: none;
		font: 750 1.28rem var(--display);
		letter-spacing: -0.04em;
	}
	.toggle {
		background: none;
		border: 0;
		cursor: pointer;
		border-radius: var(--control-radius);
		padding: 0.4rem;
	}
	.toggle:hover { background: var(--hover); }
	.toggle svg, .search svg {
		width: 1.2rem;
		height: 1.2rem;
		stroke: var(--ink-soft);
		stroke-width: 1.7;
		stroke-linejoin: round;
		fill: none;
	}
	.search {
		position: relative;
		width: min(24rem, 35vw);
	}
	.search svg, .search kbd {
		position: absolute;
		top: 50%;
		transform: translateY(-50%);
		pointer-events: none;
	}
	.search svg { left: 0.7rem; }
	.search kbd { right: 2.55rem; background: var(--surface); }
	@media (min-width: 69rem) {
		.bar { grid-template-columns: 13.25rem 1fr auto; }
		.brand { display: flex; justify-content: space-between; width: calc(100% - 1rem); }
		.bar .place, .bar .write, .collapsed .brand a { display: none; }
		.collapsed .bar { grid-template-columns: 3.25rem 1fr auto; }
		.bar .search { width: min(38rem, 100%); }
	}
	.search input {
		width: 100%;
		padding: 0.45rem 2.35rem;
		border: 1px solid var(--line);
		border-radius: var(--control-radius);
		background: var(--paper);
	}
	.search input:focus { background: var(--surface); }
	.view button.find,
	.view button.step,
	.fab,
	.foot .reload {
		display: none;
	}
	/* A phone: one row at the top (Write, where you are, search, reload); the places sit in a bar at
	   the bottom where the thumb is, the full list of them comes up from there as a sheet. */
	@media (max-width: 44rem) {
		.bar {
			row-gap: 0.5rem;
			padding: 0.45rem 0;
		}
		.bar .place {
			justify-self: start;
			min-width: 0;
			padding-inline: 0.5rem;
			font-size: 1.1rem;
		}
		.search {
			display: none;
			grid-column: 1 / -1;
			grid-row: 2;
			width: 100%;
		}
		.search.open {
			display: block;
		}
		/* The current page replaces the wordmark as its heading scrolls out of view. */
		.bar .write {
			display: none;
		}
		.bar {
			grid-template-columns: minmax(0, 1fr) auto;
			min-height: 3.1rem;
		}
		.bar .place {
			padding-inline: 0;
			font-size: 1.05rem;
		}
		.bar:not(.scrolled) .current { display: none; }
		.bar:not(.scrolled) .wordmark {
			display: flex;
			align-items: center;
			gap: 0.5rem;
			font: 750 1.2rem var(--display);
		}
		.bar .place svg {
			display: none;
		}
		.view button.again {
			display: none;
		}
		.bar .view button {
			border-color: transparent;
			background: none;
		}
		.bar .view svg {
			width: 1.35rem;
			height: 1.35rem;
		}
		header {
			background: color-mix(in srgb, var(--paper) 97%, transparent);
		}
		.view button.step:disabled {
			opacity: 0.35;
		}
		.search input { font-size: 1rem; }
		.bar .view { gap: 0; }
		.bar .view button { width: 2.4rem; }
		.view button.find {
			display: grid;
		}
		.view button.find[aria-expanded='true'] {
			background: var(--ink);
			border-color: var(--ink);
			color: var(--paper);
		}
		/* Right above the bar it was opened from, which stays in view: More closes it again. */
		#places {
			bottom: calc(var(--tabs, 0px) + var(--mailbar, 0px));
		}
		/* More specific than the rule for wider windows, which comes later in this file. */
		#places > ul.sheet {
			max-width: none;
			box-sizing: border-box;
			max-height: min(85dvh, calc(100dvh - var(--bar, 57px) - var(--tabs, 0px) - var(--mailbar, 0px) - 0.5rem));
			margin: 0;
			padding: 0.3rem 0.5rem 0.6rem;
			border-radius: 18px 18px 0 0;
			border-bottom: 0;
			box-shadow: var(--shadow);
		}
		.sheet-head {
			display: flex;
			justify-content: space-between;
			align-items: center;
			position: sticky;
			top: -0.3rem;
			z-index: var(--z-raised);
			padding: 0.5rem 0.4rem 0.4rem 0.8rem;
			background: var(--surface);
		}
		#places a {
			min-height: 3rem;
		}
		/* The words under each place would make the list twice as long. */
		#places .hint,
		#places kbd {
			display: none;
		}
	}
	.tabs {
		display: none;
	}
	@media (max-width: 44rem) {
		.view button.step,
		.foot .reload {
			display: grid;
		}
		.foot .reload {
			display: inline-flex;
			margin-left: auto;
		}
		.fab {
			position: fixed;
			right: calc(1rem + env(safe-area-inset-right));
			bottom: calc(var(--tabs, 0px) + 1rem);
			z-index: var(--z-fab);
			display: grid;
			place-items: center;
			width: 3.5rem;
			height: 3.5rem;
			border: 0;
			border-radius: 50%;
			background: var(--important);
			color: var(--on-accent);
			box-shadow: 0 10px 24px -8px color-mix(in srgb, var(--important) 70%, transparent);
			cursor: pointer;
		}
		.fab svg {
			width: 1.45rem;
			height: 1.45rem;
			fill: none;
			stroke: currentColor;
			stroke-width: 2;
			stroke-linejoin: round;
			stroke-linecap: round;
		}
		/* Selecting mail brings its own bar to the bottom; the button would sit on it. */
		:global(html:has(.bar[role='toolbar'], [data-screening-undo])) .fab {
			display: none;
		}
	}
	/* The bar of places at the bottom: wherever the window is too narrow for the side bar (a
	   phone, an iPad upright, a narrow browser window), which would otherwise only have the
	   menu at the top. */
	@media (max-width: 69rem) {
		.tabs {
			position: fixed;
			left: 0;
			right: 0;
			bottom: 0;
			/* Above the shade of an open menu, so that More can close it. */
			z-index: var(--z-bar);
			display: grid;
			/* One column for each place shown, and one for More. */
			grid-auto-flow: column;
			grid-auto-columns: 1fr;
			padding: 0.2rem calc(0.25rem + env(safe-area-inset-right)) env(safe-area-inset-bottom) calc(0.25rem + env(safe-area-inset-left));
			background: color-mix(in srgb, var(--paper) 92%, transparent);
			backdrop-filter: blur(8px);
			border-top: 1px solid var(--line);
		}
		.tabs a,
		.tabs button {
			position: relative;
			display: grid;
			justify-items: center;
			align-content: center;
			gap: 0.15rem;
			min-height: 3.4rem;
			padding: 0.25rem 0.1rem;
			border: 0;
			border-radius: 12px;
			background: none;
			color: var(--ink-soft);
			font: 600 0.72rem var(--body);
			text-decoration: none;
			cursor: pointer;
		}
		.tabs span {
			max-width: 100%;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
		}
		.tabs a[aria-current='page'],
		.tabs button[aria-expanded='true'] {
			color: var(--important);
		}
		.tabs a[aria-current='page'] svg {
			stroke-width: 2.2;
		}
		.tabs svg {
			width: 1.5rem;
			height: 1.5rem;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.8;
			stroke-linejoin: round;
			stroke-linecap: round;
		}
		.tabs b {
			position: absolute;
			top: 0.2rem;
			left: calc(50% + 0.45rem);
			min-width: 1.15rem;
			padding: 0 0.3rem;
			border-radius: 999px;
			background: var(--signal);
			color: var(--signal-ink);
			font-size: 0.7rem;
			line-height: 1.15rem;
			text-align: center;
		}
		.tabs b.quiet {
			background: var(--line);
			color: var(--ink);
		}
		/* The list of all places opens right above the bar it was opened from (More), as on a
		   phone. More specific than the rule for wider windows further down, which puts it below
		   the top bar and leaves out its heading. */
		nav#places {
			top: auto;
			bottom: calc(var(--tabs, 0px) + var(--mailbar, 0px));
		}
		nav#places > ul.sheet {
			max-height: min(85dvh, calc(100dvh - var(--bar, 57px) - var(--tabs, 0px) - var(--mailbar, 0px) - 0.5rem));
		}
		#places .sheet-head {
			display: flex;
			justify-content: space-between;
			align-items: center;
			padding: 0.5rem 0.4rem 0.4rem 0.8rem;
		}
	}
	/* A phone has room for four places beside More. */
	@media (max-width: 44rem) {
		.tabs .extra {
			display: none;
		}
	}
	/* Where each place has the width for it, its name stands beside the icon instead of under it:
	   one slim line, for screens that are wide but not tall (a foldable phone opened, a tablet).
	   Between the two ranges all eight places show and are too narrow for that. The line also
	   reaches a little into the strip kept for the phone's home indicator. */
	@media (min-width: 40rem) and (max-width: 44rem), (min-width: 54rem) and (max-width: 69rem) {
		.tabs {
			/* Wider where there is more to say: a long name, a count. */
			grid-auto-columns: auto;
			padding-top: 0;
			padding-bottom: max(0px, env(safe-area-inset-bottom) - 0.75rem);
		}
		.tabs a,
		.tabs button {
			display: flex;
			align-items: center;
			justify-content: center;
			gap: 0.35rem;
			min-width: 0;
			min-height: 2.75rem;
			padding-block: 0;
		}
		.tabs svg {
			flex: none;
			width: 1.2rem;
			height: 1.2rem;
		}
		.tabs b {
			position: static;
			flex: none;
		}
	}
	.place {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		border: 0;
		background: none;
		font: 700 1.2rem var(--display);
		letter-spacing: -0.02em;
		padding: 0.3rem 0.8rem;
		border-radius: 999px;
		cursor: pointer;
	}
	.place:hover {
		background: var(--surface);
	}
	.scrim {
		position: fixed;
		inset: 0;
		z-index: var(--z-scrim);
		border: 0;
		background: var(--scrim);
	}
	/* Below the top bar, and never longer than the window: what does not fit scrolls inside it. */
	#places {
		position: fixed;
		left: 0;
		right: 0;
		z-index: var(--z-sheet);
		pointer-events: none;
	}
	#places ul {
		list-style: none;
		margin: 0.5rem auto 0;
		padding: 0.4rem;
		max-width: 26rem;
		max-height: calc(100dvh - var(--bar, 57px) - 1rem);
		overflow-y: auto;
		overscroll-behavior: contain;
		pointer-events: auto;
		box-shadow: var(--shadow);
	}
	/* The heading with its Close button belongs to the sheet of a phone. */
	@media (min-width: 44.01rem) {
		#places {
			top: var(--bar, 57px);
		}
		.sheet-head {
			display: none;
		}
	}
	#places a {
		display: grid;
		grid-template-columns: 1fr auto auto;
		column-gap: 0.6rem;
		align-items: center;
		padding: 0.55rem 0.8rem;
		border-radius: 10px;
		text-decoration: none;
	}
	#places a:hover,
	#places a[aria-current='page'] {
		background: var(--paper);
	}
	.label {
		font-weight: 700;
	}
	.hint {
		grid-column: 1;
		grid-row: 2;
		font-size: 0.85rem;
		color: var(--ink-soft);
	}
	.hint:empty {
		display: none;
	}
	.badge {
		grid-column: 2;
		grid-row: 1;
		background: var(--signal);
		color: var(--signal-ink);
		font-weight: 700;
		font-size: 0.8rem;
		border-radius: 999px;
		padding: 0 0.5rem;
	}
	.badge.quiet {
		background: none;
		color: var(--ink-soft);
		font-weight: 600;
		padding: 0 0.3rem;
	}
	kbd {
		grid-column: 3;
		grid-row: 1;
		font: 600 0.75rem var(--body);
		color: var(--ink-soft);
		border: 1px solid var(--line);
		border-radius: 5px;
		padding: 0 0.35rem;
	}
	.foot {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		padding: 0.7rem 0.8rem 0.4rem;
		margin-top: 0.4rem;
		border-top: 1px solid var(--line);
		font-size: 0.9rem;
	}
	/* The same places as the menu, always in view down the left edge where the window is wide enough. */
	.rail {
		display: none;
	}
	@media (min-width: 69rem) {
		.rail {
			display: flex;
			flex-direction: column;
			position: fixed;
			inset: var(--bar) auto 0 0;
			width: 14rem;
			padding: 1rem 0.75rem;
			border-right: 1px solid var(--line);
			overflow-y: auto;
		}
		.rail .compose {
			min-height: 2.375rem;
			padding-inline: 0.65rem;
			gap: 0.6rem;
			margin-bottom: 1rem;
		}
		.compose kbd { margin-left: auto; color: inherit; border-color: currentColor; }
		.rail.collapsed { width: 4rem; padding-inline: 0.55rem; }
		.rail.collapsed :is(.name, .badge, .who, h2, .compose span, kbd) { display: none; }
		.rail.collapsed a, .rail.collapsed .compose { padding-inline: 0; justify-content: center; }
		main { width: auto; margin: 0 var(--gutter) 0 calc(14rem + var(--gutter)); }
		.rail.collapsed + main { margin-left: calc(4rem + var(--gutter)); }
		main.split { margin: 0 0 0 14rem; }
		.rail.collapsed + main.split { margin-left: 4rem; }
		main.split .list { padding-left: 1rem; }
	}
	.rail h2 {
		margin: 1.1rem 0 0.3rem 0.75rem;
		font: 600 0.8rem var(--body);
		letter-spacing: 0;
		color: var(--ink-soft);
	}
	.rail .name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.rail li.gap,
	#places li.gap {
		margin-top: 0.7rem;
		padding-top: 0.7rem;
		border-top: 1px solid var(--line);
	}
	.rail .who {
		display: grid;
		gap: 0.2rem;
		margin: auto 0 0;
		padding: 1rem 0.75rem 0;
		border-top: 1px solid var(--line);
		font-size: 0.85rem;
		color: var(--ink-soft);
	}
	.rail .who span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.rail .who .btn {
		justify-self: start;
		margin-left: -0.7rem;
	}
	.rail ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.15rem;
	}
	.rail a {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.45rem 0.75rem;
		border-radius: var(--control-radius);
		text-decoration: none;
		font-weight: 520;
		color: var(--ink);
	}
	.rail svg {
		flex: none;
		width: 1.2rem;
		height: 1.2rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.rail .name {
		flex: 1;
	}
	.rail a:hover {
		color: var(--ink);
		background: var(--surface);
	}
	.rail a.drop {
		color: var(--ink);
		background: var(--signal);
		box-shadow: none;
	}
	.rail a[aria-current='page'] {
		color: var(--important);
		background: var(--highlight);
		font-weight: 700;
	}
	.rail .badge:not(.quiet) { background: none; color: var(--important); padding: 0; }
	.rail ul { margin-bottom: 0.85rem; }
	main {
		padding-bottom: calc(5rem + var(--tabs, 0px));
	}
	/* Split view: the list and the opened mail each scroll on their own, below the top bar. */
	main.split {
		display: grid;
		/* The list as wide as the divider was dragged (see listWidth). */
		grid-template-columns: var(--list) auto minmax(0, 1fr);
		/* Exactly the window below the top bar, so only the two columns scroll. */
		/* Less the bar of places at the bottom, where the window is too narrow for the side bar. */
		height: calc(100dvh - var(--top) - var(--tabs, 0px));
		padding-bottom: 0;
	}
	main.split .list,
	main.split .pane {
		min-width: 0;
		min-height: 0;
		overflow-y: auto;
		padding-bottom: 2rem;
	}
	main.split .pane {
		background: var(--surface);
		padding-inline: clamp(1rem, 2vw, 2rem);
		container: reader / inline-size;
	}
	.welcome {
		display: grid;
		justify-items: center;
		align-content: center;
		min-height: 100%;
		text-align: center;
		color: var(--ink-soft);
	}
	.welcome svg {
		width: 3rem;
		padding: 0.6rem;
		border-radius: 14px;
		background: var(--highlight);
		color: var(--important);
		fill: none;
		stroke: currentColor;
		stroke-width: 2.5;
		stroke-linejoin: round;
		margin-bottom: 1rem;
	}
	.welcome h2 { color: var(--ink); }
	main.split .list {
		--section-top: 0px;
		padding-right: 0.25rem;
		/* Page parts measure this column now, not the whole window. */
		container: column / inline-size;
	}
	/* The line between the two parts; dragging it resizes them. */
	.divider {
		position: relative;
		width: 1rem;
		background: linear-gradient(to right, transparent 50%, var(--surface) 50%);
		cursor: col-resize;
		touch-action: none;
	}
	.divider::before {
		content: '';
		position: absolute;
		inset: 0 calc(50% - 0.5px);
		background: var(--line);
	}
	.divider:hover::before,
	.divider:focus-visible::before,
	main.dragging .divider::before {
		inset: 0 calc(50% - 1.5px);
		background: var(--important);
	}
	.divider:focus-visible {
		outline: none;
	}
	.handle {
		display: none;
	}
	/* A finger needs to see where to take hold, and more room to do so than the line gives. */
	@media (pointer: coarse) {
		.divider {
			z-index: var(--z-raised);
		}
		.divider::after {
			content: '';
			position: absolute;
			inset: 0 calc(50% - 1.375rem);
		}
		.handle {
			display: block;
			position: absolute;
			top: 50%;
			left: 50%;
			width: 0.35rem;
			height: 3rem;
			transform: translate(-50%, -50%);
			border-radius: 999px;
			background: var(--ink-soft);
			box-shadow: 0 0 0 3px var(--surface);
		}
		main.dragging .handle {
			background: var(--important);
		}
		main.split.stacked .divider::after {
			inset: calc(50% - 1.375rem) 0;
		}
		main.split.stacked .handle {
			width: 3rem;
			height: 0.35rem;
		}
	}
	/* While dragging, nothing gets selected and the mail's frame does not swallow the pointer. */
	main.dragging {
		user-select: none;
		cursor: col-resize;
	}
	main.dragging.stacked {
		cursor: row-resize;
	}
	main.dragging .pane {
		pointer-events: none;
	}
	/* Mail below the list: the same two parts, stacked. */
	main.split.stacked {
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: var(--above) auto minmax(0, 1fr);
	}
	main.split.stacked .list {
		padding-bottom: 1rem;
	}
	/* The end of a mail can be scrolled clear of the round Write button. */
	@media (max-width: 44rem) {
		main.split .pane {
			padding-bottom: 5.5rem;
		}
	}
	main.split.stacked .divider {
		width: auto;
		height: 1.25rem;
		background: linear-gradient(transparent 50%, var(--surface) 50%);
		cursor: row-resize;
	}
	main.split.stacked .divider::before {
		inset: calc(50% - 0.5px) 0;
	}
	main.split.stacked .divider:hover::before,
	main.split.stacked .divider:focus-visible::before,
	main.dragging.stacked .divider::before {
		inset: calc(50% - 1.5px) 0;
	}
	.view {
		display: flex;
		align-items: center;
		gap: 0.2rem;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--ink-soft);
	}
	.view button {
		display: grid;
		place-items: center;
		width: var(--control);
		height: var(--control);
		border: 0;
		border-radius: var(--control-radius);
		background: none;
		color: var(--ink-soft);
		cursor: pointer;
	}
	.view button:hover { background: var(--hover); }
	.view svg {
		width: 1.15rem;
		height: 1.15rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linejoin: round;
	}
	.view button.again {
		margin-right: 0.5rem;
	}
	.view button.again:disabled {
		cursor: progress;
		color: var(--ink-soft);
	}
	.view button.again svg.spinning {
		animation: turn 0.9s linear infinite;
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.view button.again svg.spinning {
			animation: none;
		}
	}
	@media (pointer: coarse) {
		.view button {
			width: 2.75rem;
			height: 2.75rem;
		}
	}
	/* The buttons of the top bar in the strip an iPhone Duo keeps at its right edge (see `edge`). */
	header.edge {
		position: fixed;
		inset: 0 0 calc(var(--tabs, 0px) + var(--mailbar, 0px)) auto;
		box-sizing: border-box;
		width: env(safe-area-inset-right);
		/* Below clock and battery; how far they reach is not told to web pages, this is read off
		   a screenshot of the opened phone. */
		padding-top: 6.5rem;
		background: var(--surface);
		border-bottom: 0;
		border-left: 1px solid var(--line);
		overflow-y: auto;
	}
	header.edge .bar {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		width: auto;
		min-height: 0;
		margin: 0;
		padding: 0 0 0.5rem;
		/* A container would hold the search field, which is placed on the window. */
		container: none;
	}
	header.edge .place {
		display: none;
	}
	header.edge .write {
		display: grid;
		place-items: center;
		width: 3rem;
		height: 3rem;
		padding: 0;
	}
	header.edge .write svg {
		width: 1.35rem;
		height: 1.35rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linejoin: round;
	}
	header.edge .view {
		flex-direction: column;
		gap: 0.4rem;
	}
	header.edge .view button {
		width: 3rem;
		height: 2.75rem;
		margin: 0;
	}
	header.edge .view button.find {
		display: grid;
	}
	header.edge .view :global(.trigger) {
		justify-content: center;
		width: 3rem;
		padding: 0;
	}
	header.edge .view :global(.trigger span) {
		display: none;
	}
	header.edge .search,
	header.edge .stored {
		position: fixed;
		top: 0;
		left: 0;
		right: env(safe-area-inset-right);
	}
	header.edge .search {
		display: none;
		top: var(--stored);
		/* As wide as the page's text; the shadows fill the gutters beside it. */
		left: calc(1.25rem + env(safe-area-inset-left));
		right: calc(1.25rem + env(safe-area-inset-right));
		width: auto;
		padding-block: 0.5rem;
		background: var(--surface);
		box-shadow: -1.25rem 0 var(--surface), 1.25rem 0 var(--surface);
	}
	header.edge .search.open {
		display: block;
	}
	main.edge {
		margin-top: var(--top);
	}
	main.edge.split {
		width: auto;
		margin-right: env(safe-area-inset-right);
	}
	@media (min-width: 54rem) {
		/* Opened, nothing is in the way at the bottom right. */
		.tabs.edge {
			padding-right: 0.25rem;
		}
	}
	@media (max-width: 44rem) {
		/* Closed: the round button at the bottom writes. The others stand at the lower end, far
		   from whatever the phone shows at the upper one, and near the thumb. */
		header.edge .write {
			display: none;
		}
		header.edge {
			display: flex;
			flex-direction: column;
			justify-content: flex-end;
			align-items: center;
		}
	}
	.toast {
		position: fixed;
		left: 50%;
		bottom: calc(1rem + var(--tabs, 0px) + var(--mailbar, 0px));
		transform: translateX(-50%);
		z-index: var(--z-toast);
		width: max-content;
		max-width: min(36rem, 100vw - 2rem);
		overflow-wrap: anywhere;
		padding: 0.6rem 1.2rem;
		border-radius: var(--radius);
		background: var(--ink);
		color: var(--paper);
		font-weight: 600;
		box-shadow: var(--shadow);
		display: flex;
		align-items: center;
		gap: 0.9rem;
	}
	.undo {
		border: 0;
		border-radius: 999px;
		padding: 0.15rem 0.8rem;
		background: var(--signal);
		color: var(--signal-ink);
		font-weight: 700;
		cursor: pointer;
		white-space: nowrap;
	}
	.undo .key {
		font-weight: 400;
		opacity: 0.75;
	}
	@media (hover: none) {
		.undo .key {
			display: none;
		}
	}
	main:has(:global([data-screening-undo])) ~ .toast {
		top: calc(env(safe-area-inset-top) + 4rem);
		bottom: auto;
	}
	/* A phone: the notice at the bottom keeps clear of the round Write button. */
	@media (max-width: 44rem) {
		:global(html:has(.fab)) .toast {
			bottom: calc(5.5rem + var(--tabs, 0px));
		}
	}
</style>
