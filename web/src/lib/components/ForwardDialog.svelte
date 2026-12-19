<script lang="ts">
	import { flushSync } from 'svelte';
	import { api } from '#lib/api.ts';
	import { notify } from '#lib/app.svelte.ts';
	import Recipients from './Recipients.svelte';

	interface Selected {
		threadIds: number[];
		messageIds: number[];
	}

	let dialog: HTMLDialogElement;
	let selected = $state.raw<Selected | null>(null);
	let count = $state<{ all: number; newest: number; limit: number } | null>(null);
	let to = $state('');
	let newestOnly = $state(false);
	let busy = $state(false);
	let error = $state('');
	let settle: ((sent: boolean) => void) | null = null;

	const mails = $derived(count ? (newestOnly ? count.newest : count.all) : 0);
	const several = (n: number) => `${n} ${n === 1 ? 'mail' : 'mails'}`;
	const tooMany = $derived(!!count && mails > count.limit);

	/** Asks whom to forward the selected mail to and forwards it; resolves with whether it was. */
	export function open(selection: Selected): Promise<boolean> {
		selected = selection;
		count = null;
		to = error = '';
		newestOnly = false;
		// Opening puts the focus on the first field, which has to be there by then.
		flushSync();
		dialog.showModal();
		// A conversation holds more mails than its one row shows: say how many will go out.
		api.post<NonNullable<typeof count>>('/mail/forward/count', body())
			.then((result) => {
				if (selected === selection) count = result;
			})
			.catch((e) => (error = e.message));
		return new Promise((resolve) => (settle = resolve));
	}

	const body = () => ({ thread_ids: selected?.threadIds ?? [], message_ids: selected?.messageIds ?? [] });

	function finish(sent: boolean) {
		settle?.(sent);
		settle = null;
		selected = null;
		if (dialog.open) dialog.close();
	}

	async function forward() {
		busy = true;
		error = '';
		try {
			const answer = await api.post<{ to: string; mails: number; undo: string }>('/mail/forward', {
				...body(),
				to,
				newest_only: newestOnly
			});
			notify(`Forwarding ${several(answer.mails)} to ${answer.to}`, answer.undo);
			finish(true);
		} catch (e) {
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<dialog bind:this={dialog} aria-labelledby="forward-title" onclose={() => finish(false)}>
	{#if selected}
		<h2 id="forward-title">Forward {count ? several(mails) : 'the selected mail'}</h2>
		<p class="muted">
			Each mail is sent on its own, with its attachments. Answers go to the original sender.
		</p>
		<div class="to"><Recipients label="To" bind:value={to} onchange={() => (error = '')} /></div>
		{#if count && count.newest < count.all}
			<label class="newest">
				<input type="checkbox" bind:checked={newestOnly} />
				<span>
					Only the newest mail of each conversation
					<small class="muted">The selected conversations hold {several(count.all)}, including your own answers.</small>
				</span>
			</label>
		{/if}
		{#if tooMany}
			<p class="error" role="alert">At most {count?.limit} mails can be forwarded at once. Select fewer.</p>
		{/if}
		{#if error}<p class="error" role="alert">{error}</p>{/if}
		<p class="foot">
			<button class="btn" onclick={() => finish(false)}>Cancel</button>
			<button class="btn primary" disabled={busy || !mails || tooMany || !to.trim()} onclick={forward}>
				{count ? `Forward ${several(mails)}` : 'Forward'}
			</button>
		</p>
	{/if}
</dialog>

<style>
	dialog {
		--label: 2rem;
		width: min(30rem, 100vw - 2rem);
		/* The suggestions hang below the field and may reach out of the dialog. */
		overflow: visible;
		padding: 1.4rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
	}
	.to {
		position: relative;
		display: flex;
		border-block: 1px solid var(--line);
	}
	.newest {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		margin-top: 0.9rem;
	}
	.newest small {
		display: block;
		font-size: var(--small);
	}
	.foot {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
		margin: 1.2rem 0 0;
	}
</style>
