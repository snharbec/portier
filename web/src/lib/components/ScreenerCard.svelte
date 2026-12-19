<script lang="ts">
	import { api, type Category, type Message, type ScreenerEntry } from '#lib/api.ts';
	import { displayName, shortDate } from '#lib/format.ts';
	import Avatar from './Avatar.svelte';
	import ClassifyButtons from './ClassifyButtons.svelte';
	import MessageBody from './MessageBody.svelte';

	let { entry, focused, first, onpick }: {
		entry: ScreenerEntry;
		focused: boolean;
		first: boolean;
		onpick: (category: Category) => void;
	} = $props();

	const who = $derived(displayName(entry.display_name, entry.address));
	let preview = $state<Promise<Message> | null>(null);
	function togglePreview() {
		preview = preview ? null : api.get<Message>(`/messages/${entry.message_id}`);
	}
</script>

<section class="sheet card" class:focused aria-label={entry.address}>
	<div class="sender">
		<Avatar name={who} seed={entry.address} size={focused ? 52 : 38} address={entry.address} />
		<div>
			<h2>{who}</h2>
			{#if who !== entry.address}<span>{entry.address}</span>{/if}
		</div>
		<time>{shortDate(entry.date)}</time>
	</div>
	<div class="excerpt">
		<strong>{entry.subject || '(no subject)'}</strong>
		<p>{entry.snippet}</p>
		<div class="meta">
			<span>{entry.count} {entry.count === 1 ? 'message' : 'messages'}</span>
			<button class="btn small quiet" aria-expanded={!!preview} onclick={togglePreview}>
				{preview ? 'Hide preview' : 'Preview latest'}
			</button>
		</div>
	</div>
	{#if preview}
		{#await preview}
			<span aria-busy="true">Loading preview…</span>
		{:then message}
			<MessageBody {message} />
		{:catch error}
			<span class="error" role="alert">{error.message}</span>
		{/await}
	{/if}
	<ClassifyButtons {onpick} shortcuts={first} />
</section>

<style>
	.card {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.8rem;
		padding: 1rem;
		margin-bottom: 0.85rem;
		overflow-wrap: anywhere;
	}
	.focused { padding: clamp(1rem, 3vw, 1.6rem); gap: 1.3rem; }
	.sender, .meta { display: flex; align-items: center; gap: 0.8rem; }
	.sender div { min-width: 0; }
	.sender span { display: block; margin-top: 0.2rem; color: var(--ink-soft); }
	time, .meta { color: var(--ink-soft); font-size: var(--small); }
	time { margin-left: auto; flex: none; }
	.focused h2 { font-size: 1.3rem; }
	.excerpt { background: var(--paper); border-radius: var(--control-radius); padding: 0.85rem 1rem 0.5rem; }
	.focused .excerpt { font-size: 1rem; }
	.excerpt p { color: var(--ink-soft); margin: 0.35rem 0; }
	.meta { justify-content: space-between; flex-wrap: wrap; gap: 0.2rem; }
	.meta button { color: var(--important); }
	@media (max-width: 32rem) {
		.sender { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 0.3rem 0.65rem; }
		time { grid-column: 2; margin-left: 0; }
		.excerpt { padding-inline: 0.65rem; }
	}
</style>
