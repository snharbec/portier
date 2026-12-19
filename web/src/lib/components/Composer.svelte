<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import { api, type Addr, type DraftAttachment, type DraftDetail, type MailTemplate, type Message } from '#lib/api.ts';
	import { app, draftReturnPath, notify, refreshCounts } from '#lib/app.svelte.ts';
	import Editor from '#lib/components/Editor.svelte';
	import Recipients from './Recipients.svelte';
	import MessageCard from '#lib/components/MessageCard.svelte';
	import { displayName, fileSize } from '#lib/format.ts';
	import { fillTemplate, plainWord, preview } from '#lib/templates.ts';
	import { refreshTemplates, templateLibrary } from '#lib/templateLibrary.svelte.ts';
	import { onMount, tick } from 'svelte';

	let { id, onclose, docked = false, subject = $bindable('') }: {
		id: string; onclose?: () => void; docked?: boolean; subject?: string;
	} = $props();
	const templateId = $props.id();
	let composer = $state<HTMLDivElement>();

	let detail = $state<DraftDetail | null>(null);
	/** The mail being answered or forwarded, shown below the draft to read while writing. */
	let original = $state<Message | null>(null);
	let attachments = $state<DraftAttachment[]>([]);
	let error = $state('');
	let status = $state('');
	let sending = $state(false);
	let showCopies = $state(false);
	let uploading = $state(false);
	let dragging = $state(false);
	let saving: Promise<void> | null = null;
	let saveError = $state('');
	let saveTimer: ReturnType<typeof setTimeout> | undefined;
	let dirty = false;
	let editor: ReturnType<typeof Editor> | undefined = $state();
	const templates = templateLibrary();
	let expanding = $state(false);
	let expanded = false;
	let templateNote = $state('');
	let picking = $state(false);
	let picker = $state<HTMLInputElement>();

	onMount(() => {
		api.get<DraftDetail>(`/drafts/${id}`)
			.then((loaded) => {
				detail = loaded;
				attachments = loaded.attachments;
				showCopies = !!(loaded.draft.cc_addrs || loaded.draft.bcc_addrs);
				if (docked || loaded.draft.kind === 'new') {
					tick().then(() => {
						if (!composer?.contains(document.activeElement)) composer?.querySelector<HTMLInputElement>('[role="combobox"]')?.focus();
					});
				} else if (onclose) requestAnimationFrame(() => composer?.scrollIntoView({ block: 'nearest' }));
				if (loaded.source && !onclose) {
					// Only for reading along: without it the draft works all the same.
					api.get<Message>(`/messages/${loaded.source.id}`)
						.then((message) => (original = message))
						.catch(() => {});
				}
			})
			.catch((e) => (error = e.message));
		return () => {
			clearTimeout(saveTimer);
			if (dirty) save().catch((e) => notify('Could not save draft: ' + e.message));
		};
	});

	const titles = { new: 'New message', reply: 'Reply', reply_all: 'Reply to all', forward: 'Forward' };

	beforeNavigate(({ willUnload, cancel }) => {
		if (willUnload && (dirty || saving || uploading || sending)) cancel();
	});

	// Never let an earlier autosave overwrite a later edit or complete after Send.
	async function save() {
		while (saving) await saving;
		if (!detail || !dirty) return;
		dirty = false;
		status = 'Saving…';
		saving = api.put<void>('/drafts/' + id, detail.draft);
		try {
			await saving;
			saveError = '';
			if (!dirty) status = 'Draft saved';
		} catch (e) {
			dirty = true;
			status = 'Not saved';
			throw e;
		} finally {
			saving = null;
		}
	}

	function changed() {
		dirty = true;
		status = '';
		clearTimeout(saveTimer);
		saveTimer = setTimeout(() => save().catch((e) => (saveError = e.message)), 800);
	}

	$effect(() => { subject = detail?.draft.subject ?? ''; });

	/** The name of the first recipient, for the template's {name}, {first name} and {last name}. Empty when unknown. */
	async function recipientName(): Promise<string> {
		if (!detail) return '';
		const first = detail.draft.to_addrs.split(/[,;]/)[0].trim();
		const named = /^(.+?)\s*<[^>]+>$/.exec(first);
		if (named) return named[1].trim().replace(/^"|"$/g, '');
		const address = first.replace(/^<(.+)>$/, '$1');
		if (!address) return '';
		const source = detail.source?.from;
		if (source?.name && source.address.toLowerCase() === address.toLowerCase()) return source.name;
		const known = await api.get<Addr[]>(`/contacts?q=${encodeURIComponent(address)}`).catch(() => []);
		return known.find((contact) => !contact.group && contact.address.toLowerCase() === address.toLowerCase())?.name ?? '';
	}


	function matchTemplate(word: string, replace: (html: string) => boolean) {
		if (expanded || expanding || sending) return false;
		if (templates.loading) {
			// A fast typist can finish a word before the template list arrives. Keep typing
			// normally; the editor validates the original word before replacing it later.
			templates.ready.then(() => {
				if (editor && !templates.loading) matchTemplate(word, replace);
			});
			return false;
		}
		const template = templates.triggers.get(plainWord(word));
		if (!template) return false;
		useTemplate(template, replace);
		return true;
	}

	async function useTemplate(template: MailTemplate, replace?: (html: string) => boolean) {
		if (expanding || sending) return;
		picking = false;
		expanding = true;
		const to = detail?.draft.to_addrs;
		try {
			const needsName = /\{\s*(?:first name|last name|name)\s*\}/i.test(template.body_html);
			const name = needsName ? await recipientName() : '';
			if (!editor || (needsName && to !== detail?.draft.to_addrs)) return;
			const { html, unfilled } = fillTemplate(template.body_html, name);
			if (replace) {
				if (!replace(html)) return;
			} else editor.insert(html);
			expanded = true;
			templateNote = unfilled ? 'Fill in the remaining name placeholders before sending.' : '';
		} finally {
			expanding = false;
		}
	}

	async function changeFiles(request: () => Promise<DraftAttachment[]>) {
		if (uploading || sending) return;
		uploading = true;
		error = '';
		try {
			attachments = await request();
		} catch (e) {
			error = (e as Error).message;
		} finally {
			uploading = false;
		}
	}

	function upload(files: FileList) {
		if (!files.length) return;
		const form = new FormData();
		for (const file of files) form.append('file', file);
		changeFiles(() => api.post('/drafts/' + id + '/attachments', form));
	}

	function dragFiles(event: DragEvent) {
		if (!event.dataTransfer?.types.includes('Files')) return;
		event.preventDefault();
		event.stopPropagation();
		dragging = !sending && !uploading;
		event.dataTransfer.dropEffect = dragging ? 'copy' : 'none';
	}

	function dropFiles(event: DragEvent) {
		if (!event.dataTransfer?.types.includes('Files')) return;
		event.preventDefault();
		event.stopPropagation();
		dragging = false;
		if (!sending && !uploading) upload(event.dataTransfer.files);
	}

	/** Ctrl+Return (or Cmd+Return) sends from anywhere in the composer, also from inside the text. */
	function onkeydown(event: KeyboardEvent) {
		if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
		if (document.querySelector('dialog[open], :popover-open')) return;
		if (!composer?.contains(event.target as Node)) return;
		// Before the editor sees it, which would add a line break.
		event.preventDefault();
		event.stopPropagation();
		if (app.accounts.length > 0) finish('send');
	}

	async function finish(action: 'send' | 'save' | 'discard') {
		if (!detail || sending || uploading || expanding) return;
		sending = true;
		error = '';
		clearTimeout(saveTimer);
		try {
			if (action === 'discard') {
				// Discard does not depend on a successful autosave, only on its completion.
				await saving?.catch(() => {});
				await api.delete('/drafts/' + id);
				dirty = false;
			} else {
				await save();
				if (action === 'send') {
					const sent = await api.post<{ undo?: string }>('/drafts/' + id + '/send');
					notify('Sending the mail', sent.undo);
				}
			}
		} catch (e) {
			error = (e as Error).message;
			sending = false;
			return;
		}
		sending = false;
		leave();
		refreshCounts().catch(() => notify('Could not refresh mailbox counts'));
	}

	/** Back to where the draft was started: the conversation for a reply, otherwise the list. */
	function leave() {
		if (onclose) onclose();
		else goto(draftReturnPath(id), { replace: true });
	}
</script>

<svelte:window
	onkeydowncapture={onkeydown}
	onpointerdown={(event) => {
		// A click anywhere else closes the templates.
		if (picking && !(event.target as Element).closest('.picker')) picking = false;
	}}
/>

{#if !detail}
	{#if error}
		<p class="empty"><strong>This draft cannot be opened</strong>{error}</p>
		{#if onclose}<button class="btn" onclick={onclose}>Close</button>{/if}
	{:else}
		<p class="empty" aria-busy="true">Loading</p>
	{/if}
{:else}
	{#if !onclose}
		<div class="page-head measure">
			<h1>{titles[detail.draft.kind]}</h1>
		</div>
	{/if}

	<!-- Capture files before the rich-text editor handles drops of its own. -->
	<div class="sheet composer" role="group" aria-label={titles[detail.draft.kind]}
		class:inline={!!onclose && !docked} class:docked bind:this={composer}
		inert={sending} aria-busy={sending || uploading} ondragovercapture={dragFiles} ondropcapture={dropFiles}
		ondragleave={(event) => { if (!composer?.contains(event.relatedTarget as Node | null)) dragging = false; }}>
		{#if dragging}<div class="drop-target">Drop files to attach</div>{/if}
		{#if app.accounts.length === 0}
			<p class="error">Add a mail account in Settings before you can send.</p>
		{:else}
			<label class="row">
				<span>From</span>
				<select bind:value={detail.draft.account_id} onchange={changed}>
					{#each app.accounts as account}
						<option value={account.id}>{account.label} ({account.address})</option>
					{/each}
				</select>
			</label>
		{/if}
		<div class="row">
			<Recipients label="To" bind:value={detail.draft.to_addrs} onchange={changed} />
			{#if !showCopies}
				<button class="btn small quiet copies" onclick={() => (showCopies = true)}>Cc, Bcc</button>
			{/if}
		</div>
		{#if showCopies}
			<div class="row"><Recipients label="Cc" bind:value={detail.draft.cc_addrs} onchange={changed} /></div>
			<div class="row"><Recipients label="Bcc" bind:value={detail.draft.bcc_addrs} onchange={changed} /></div>
		{/if}
		<label class="row">
			<span>Subject</span>
			<input class="subject" bind:value={detail.draft.subject} oninput={changed} />
		</label>

		<!-- A reply has its recipients and subject already: writing starts in the text. -->
		<Editor
			bind:this={editor}
			bind:value={detail.draft.body_html}
			onchange={changed}
			onword={matchTemplate}
			autofocus={detail.draft.kind === 'reply' || detail.draft.kind === 'reply_all'}
		/>

		{#if detail.source}
			<div class="source">
				<label>
					<input type="checkbox" bind:checked={detail.draft.include_quote} onchange={changed} />
					Include the message from {displayName(detail.source.from.name, detail.source.from.address)} below yours
				</label>
				{#if detail.draft.kind === 'forward' && detail.source.attachments > 0}
					<label>
						<input type="checkbox" bind:checked={detail.draft.forward_attachments} onchange={changed} />
						Forward its {detail.source.attachments === 1 ? 'attachment' : `${detail.source.attachments} attachments`}
					</label>
				{/if}
			</div>
		{/if}

		{#if attachments.length}
			<ul class="files">
				{#each attachments as file (file.id)}
					<li>
						{file.filename} <span class="muted">{fileSize(file.size)}</span>
						<button class="btn small quiet" disabled={uploading} onclick={() => changeFiles(() => api.delete('/drafts/' + id + '/attachments/' + file.id))} aria-label="Remove {file.filename}">
							Remove
						</button>
					</li>
				{/each}
			</ul>
		{/if}

		{#if templateNote && /\{\s*(?:first name|last name|name)\s*\}/i.test(detail.draft.body_html)}
			<p class="muted" role="status">{templateNote}</p>
		{/if}
		{#if error || saveError}<p class="error" role="alert">{error || saveError}</p>{/if}
		{#if detail.draft.last_error && !error && !saveError}
			<p class="error" role="alert">This mail could not be sent: {detail.draft.last_error}</p>
		{/if}

		<div class="actions">
			<button class="btn primary" onclick={() => finish('send')} disabled={sending || uploading || expanding || app.accounts.length === 0} title="Send (Ctrl+Return)">Send</button>
			<button class="btn" disabled={uploading} onclick={() => picker?.click()} title="Choose files or drop them into the draft">Attach files</button>
			<input bind:this={picker} type="file" multiple hidden onchange={(event) => {
				const input = event.currentTarget;
				if (input.files) upload(input.files);
				input.value = '';
			}} />
			<div class="picker">
				<button class="btn" disabled={expanding} aria-expanded={picking} aria-controls={templateId} onclick={() => (picking = !picking)}>
					Template
				</button>
				{#if picking}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						class="templates sheet"
						id={templateId}
						onkeydown={(event) => {
							if (event.key === 'Escape') picking = false;
						}}
					>
						{#if templates.loading}
							<p aria-busy="true">Loading templates…</p>
						{:else if templates.error}
							<p role="alert">{templates.error} <button class="btn small" onclick={refreshTemplates}>Retry</button></p>
						{:else if templates.items.length}
							<p class="muted">Start a paragraph with a template’s first word and press Space or Enter, or choose one below.</p>
							<ul aria-label="Templates">
								{#each templates.items as template (template.id)}
									<li>
										<button onclick={() => useTemplate(template)}>
											<strong>{template.name}</strong>
											<span class="muted">{preview(template.body_html)}</span>
										</button>
									</li>
								{/each}
							</ul>
						{:else}
							<p class="muted">No templates yet. Set them up in <a href="/settings#templates">Settings</a>.</p>
						{/if}
					</div>
				{/if}
			</div>
			<span class="muted status" aria-live="polite">{expanding ? 'Inserting template…' : uploading ? 'Updating files…' : status}</span>
			<button class="btn quiet" disabled={sending || uploading || expanding} onclick={() => finish('save')}>Save and close</button>
			<button class="btn quiet danger" disabled={sending || uploading || expanding} onclick={() => finish('discard')}>Discard</button>
		</div>
	</div>
	{#if original}
		<section class="original" aria-label="Original message">
			<h2>{detail.draft.kind === 'forward' ? 'The mail you forward' : 'The mail you answer'}</h2>
			<MessageCard message={original} actions={false} showSubject />
		</section>
	{/if}
{/if}

<style>
	/* Forms stay at a readable width instead of stretching across the window. */
	:global(main:has(> .measure)) {
		max-width: var(--column);
	}
	.composer {
		--label: 3.6rem;
		padding: 0.5rem 1.2rem 1.2rem;
		overflow: visible;
		position: relative;
		overflow-wrap: anywhere;
	}
	.docked { border: 0; border-radius: 0; padding-inline: 1rem; }
	.drop-target {
		position: absolute;
		inset: 0.4rem;
		z-index: var(--z-dropdown);
		pointer-events: none;
		background: color-mix(in srgb, var(--highlight) 92%, transparent);
		color: var(--important);
		border: 2px dashed currentColor;
		border-radius: var(--radius);
		display: grid;
		place-items: center;
		font-weight: 650;
		font-size: 1rem;
	}
	.docked .actions {
		position: sticky;
		bottom: 0;
		background: var(--surface);
		gap: 0.35rem;
		padding-bottom: 0.5rem;
	}
	.docked .status { order: 1; flex-basis: 100%; }
	.copies { flex: none; padding-inline: 0.3rem; }
	.inline {
		--editor-height: 7rem;
		padding: 0.2rem 0.85rem 0.85rem;
		margin: 1rem 0;
		overflow-wrap: anywhere;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		border-bottom: 1px solid var(--line);
		position: relative;
	}
	.row > span {
		flex: none;
		width: var(--label);
		color: var(--ink-soft);
		font-size: 0.9rem;
	}
	.row input,
	.row select {
		flex: 1;
		min-width: 0;
		border: 0;
		background: none;
		padding: 0.7rem 0;
		outline-offset: -2px;
	}
	.subject {
		font-weight: 700;
	}
	@media (max-width: 32rem) {
		.composer { padding-inline: 0.75rem; }
		.row input, .row select { font-size: 1rem; }
	}
	.original {
		margin-top: 1.5rem;
	}
	.original h2 {
		font: 600 0.9rem var(--body);
		letter-spacing: 0;
		color: var(--ink-soft);
		margin-bottom: 0.5rem;
	}
	.source {
		display: grid;
		gap: 0.35rem;
		padding: 0.8rem 0;
		border-top: 1px solid var(--line);
		font-size: 0.925rem;
	}
	.files {
		list-style: none;
		padding: 0;
		margin: 0 0 0.75rem;
		display: grid;
		gap: 0.25rem;
	}
	.actions {
		position: relative;
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
		padding-top: 0.9rem;
		border-top: 1px solid var(--line);
	}
	.status {
		font-size: 0.875rem;
	}
	.actions .danger {
		margin-left: auto;
	}
	/* The templates open above the button: below it the page may end. */
	.templates {
		position: absolute;
		bottom: calc(100% + 0.4rem);
		left: 0;
		z-index: var(--z-dropdown);
		/* Within the composer's frame on a phone too. */
		width: min(24rem, 100%);
		max-height: 18rem;
		overflow: auto;
		padding: 0.3rem;
	}
	.templates ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.templates button {
		display: grid;
		width: 100%;
		padding: 0.5rem 0.6rem;
		border: 0;
		border-radius: 8px;
		background: none;
		text-align: left;
		cursor: pointer;
	}
	.templates button:hover,
	.templates button:focus-visible {
		background: var(--paper);
	}
	.templates button span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.875rem;
	}
	.templates p {
		margin: 0;
		padding: 0.5rem 0.6rem;
		font-size: 0.925rem;
	}
</style>
