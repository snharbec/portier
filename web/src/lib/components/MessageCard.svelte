<script lang="ts">
	import { goto } from '$app/navigation';
	import { withToken, type FileEntry, type Message } from '#lib/api.ts';
	import { app, forwardToSaved, startDraft } from '#lib/app.svelte.ts';
	import { copyText } from '#lib/clipboard.ts';
	import { displayName, fileSize, fullDate, shortDate } from '#lib/format.ts';
	import { untrack } from 'svelte';
	import Avatar from './Avatar.svelte';
	import FileTile from './FileTile.svelte';
	import FileViewer from './FileViewer.svelte';
	import MessageBody from './MessageBody.svelte';

	let {
		message,
		open = true,
		actions = true,
		showSubject = false
	}: { message: Message; open?: boolean; actions?: boolean; showSubject?: boolean } = $props();

	// `open` is only the starting state; afterwards the reader decides.
	let expanded = $state(untrack(() => open));
	const who = $derived(message.is_outgoing ? 'You' : displayName(message.from.name, message.from.address));
	const recipients = $derived([...message.to, ...message.cc].map((a) => a.name || a.address).join(', '));

	// Previews open the file's content, for Office files in LibreOffice on the server. That is
	// reserved for your own mail and senders you let in; everyone else's files are download-only.
	const trusted = $derived(
		message.is_outgoing || message.sender_category === 'important' || message.sender_category === 'feed'
	);
	const files = $derived<FileEntry[]>(
		message.attachments.map((a) => ({
			message_id: message.id,
			idx: a.idx,
			filename: a.filename,
			size: a.size,
			kind: a.kind,
			date: message.date,
			thread_id: message.thread_id,
			subject: message.subject,
			from_name: message.from.name,
			from_addr: message.from.address
		}))
	);
	let viewing = $state<number | null>(null);

	async function draft(kind: string) {
		goto(await startDraft(kind, message.id));
	}
</script>

<article class="sheet" class:collapsed={!expanded}>
	<button class="head" onclick={() => (expanded = !expanded)} aria-expanded={expanded}>
		<Avatar name={who} seed={message.from.address} size={38} address={message.from.address} />
		<span class="meta">
			<span class="who" title={message.from.address}>{who}</span>
			{#if expanded}
				<span class="to">{message.from.address}</span>
			{:else}
				<span class="to">{message.body_text.slice(0, 140)}</span>
			{/if}
		</span>
		<time title={fullDate(message.date)}>{shortDate(message.date)}</time>
	</button>

	{#if expanded}
		<div class="body">
			<details class="address">
				<summary>To {recipients || 'undisclosed recipients'}</summary>
				{#if message.from.address}
					<button
						onclick={() => copyText(message.from.address)}
						title="Copy address"
						aria-label="Copy address {message.from.address}"
					>
						{message.from.address}
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 9h10v11H9zM5 15V4h10" /></svg>
					</button>
				{/if}
				{#each [{ label: 'To', addresses: message.to }, { label: 'Cc', addresses: message.cc }] as { label, addresses }}
					{#each addresses as recipient}
						<div>{label}: {displayName(recipient.name, recipient.address)} &lt;{recipient.address}&gt;</div>
					{/each}
				{/each}
			</details>
			{#if showSubject}
				<h2><a href="/thread/{message.thread_id}">{message.subject || '(no subject)'}</a></h2>
			{/if}
			<MessageBody {message} />
			{#if files.length && trusted}
				<div class="previews">
					{#each files as file, index (file.idx)}
						<FileTile
							{file}
							officePreviews={app.officePreviews}
							caption={fileSize(file.size)}
							onopen={() => (viewing = index)}
						/>
					{/each}
				</div>
			{:else if files.length}
				<ul class="files">
					{#each message.attachments as file}
						<li>
							<a class="btn small" href={withToken(`/api/messages/${message.id}/attachments/${file.idx}`)} download={file.filename}>
								{file.filename} <span class="muted">{fileSize(file.size)}</span>
							</a>
						</li>
					{/each}
				</ul>
			{/if}
			{#if actions}
				<div class="actions">
					<button class="btn small" onclick={() => draft('reply')}>Reply</button>
					{#if message.to.length + message.cc.length > 1}
						<button class="btn small" onclick={() => draft('reply_all')}>Reply all</button>
					{/if}
					<button class="btn small" onclick={() => draft('forward')}>Forward</button>
					{#if app.forwardHomeTo}
						<button class="btn small" onclick={() => forwardToSaved(message.id)} title="Forward to {app.forwardHomeTo} at once">
							Forward to {app.forwardHomeTo}
						</button>
					{/if}
					{#if message.forwarded}<span class="forwarded muted">Forwarded</span>{/if}
				</div>
			{/if}
		</div>
	{/if}
</article>

{#if viewing !== null}
	<FileViewer
		{files}
		bind:index={viewing}
		officePreviews={app.officePreviews}
		emailLink={false}
		onclose={() => (viewing = null)}
	/>
{/if}

<style>
	article {
		margin-bottom: 0.75rem;
	}
	.head {
		display: flex;
		gap: 0.75rem;
		align-items: center;
		width: 100%;
		padding: 0.8rem 1rem;
		border: 0;
		background: none;
		text-align: left;
		cursor: pointer;
	}
	.meta {
		display: grid;
		min-width: 0;
		flex: 1;
	}
	.who {
		font-weight: 700;
	}
	.to {
		font-size: 0.875rem;
		color: var(--ink-soft);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	time {
		flex: none;
		font-size: 0.85rem;
		color: var(--ink-soft);
	}
	.body {
		padding: 0 1rem 1rem;
	}
	.address {
		margin: -0.65rem 0 1.25rem 3.125rem;
		font-size: var(--small);
		color: var(--ink-soft);
		overflow-wrap: anywhere;
	}
	.address summary {
		cursor: pointer;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.address summary:hover { color: var(--important); }
	.address button {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.1rem 0.4rem;
		max-width: 100%;
		border: 0;
		border-radius: 6px;
		background: none;
		color: inherit;
		font: inherit;
		overflow-wrap: anywhere;
		text-align: left;
		cursor: pointer;
	}
	.address button:hover {
		background: var(--paper);
		color: var(--ink);
	}
	.address svg {
		flex: none;
		width: 0.95rem;
		height: 0.95rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linejoin: round;
	}
	h2 {
		margin-bottom: 0.75rem;
	}
	h2 a {
		text-decoration: none;
	}
	h2 a:hover {
		text-decoration: underline;
	}
	.previews {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
		gap: 1rem;
		margin-top: 1rem;
	}
	.files {
		list-style: none;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0;
		margin: 1rem 0 0;
	}
	.forwarded {
		font-size: 0.85rem;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		margin-top: 1rem;
		padding-top: 0.9rem;
		border-top: 1px solid var(--line);
	}
	@container reader (min-width: 0px) {
		article { border: 0; border-radius: 0; border-top: 1px solid var(--line); }
		.head, .body { padding-inline: 0; }
		.head:focus-visible { outline-offset: -2px; }
	}
	/* A phone: a tighter card. The address sits close under the name, files are smaller tiles,
	   and the actions of an earlier mail are quiet links (the bar at the bottom answers the last). */
	@media (max-width: 44rem) {
		.head {
			padding: 0.7rem 0.85rem;
		}
		.body {
			padding: 0 0.85rem 0.85rem;
		}
		.address {
			margin: -0.55rem 0 0.8rem 3.125rem;
			font-size: 0.8rem;
		}
		.address button {
			padding-inline: 0.3rem;
		}
		.previews {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			gap: 0.6rem;
		}
		.actions {
			gap: 0.25rem;
			margin-top: 0.75rem;
			padding-top: 0.5rem;
		}
		.actions .btn {
			min-height: 2.5rem;
			padding-inline: 0.6rem;
			border-color: transparent;
			background: none;
			color: var(--important);
		}
	}
</style>
