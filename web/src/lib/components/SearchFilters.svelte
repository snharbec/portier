<script lang="ts">
	import { addFilters, filtersIn } from '#lib/filters.ts';
	import { search } from '#lib/search.svelte.ts';

	let { apply }: { apply: (query: string) => void } = $props();
	let dialog: HTMLDialogElement;
	let from = $state('');
	let to = $state('');
	let subject = $state('');
	let note = $state('');
	let noted = $state(false);
	let attachment = $state('');
	let period = $state('');
	let start = $state('');
	let end = $state('');
	const periods = ['Today', 'Yesterday', 'This week', 'Last week', 'This month', 'Last month', 'This year', 'Last year'];
	const count = $derived(filtersIn(search.query).length);
	const range = $derived(period === 'range');
	const dates = $derived(range ? (start || end ? `${start}..${end}` : '') : period);
	const invalid = $derived.by(() => {
		if (range && !(start || end)) return 'Choose a start or end date.';
		if (range && start && end && start > end) return 'The end date must be on or after the start date.';
		if ([from, to, subject, note].some((v) => v.includes('"'))) return 'Leave out quotation marks. Phrases are quoted automatically.';
		if (search.query.split('"').length % 2 === 0) return 'Close the quotation in the search field before adding filters.';
		return '';
	});
	const ready = $derived(!invalid && !!(from.trim() || to.trim() || subject.trim() || note.trim() || noted || attachment || dates));

	export function show() {
		from = to = subject = note = attachment = period = start = end = '';
		noted = false;
		dialog.showModal();
		dialog.querySelector('input')?.focus();
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!ready) return;
		const query = addFilters(search.query, {
			...(from.trim() && { from }), ...(to.trim() && { to }), ...(subject.trim() && { subject }),
			...((note.trim() || noted) && { note }), ...(attachment && { attachment }), ...(dates && { received: dates })
		});
		dialog.close();
		apply(query);
	}
</script>

<button class="filter" class:active={count > 0} type="button" title="Search filters" aria-label="Search filters" aria-haspopup="dialog" onclick={show}>
	<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 7h9m4 0h5M3 17h4m4 0h10"/><circle cx="14" cy="7" r="2"/><circle cx="9" cy="17" r="2"/></svg>
</button>
<dialog bind:this={dialog} aria-labelledby="filter-title">
	<form onsubmit={submit}>
		<h2 id="filter-title">Add search filters</h2>
		<p class="muted">Search by name or address. Add another sender to match either one.</p>
		<div class="fields">
			<label class="field">From<input bind:value={from} placeholder="Name or address" /></label>
			<label class="field">To<input bind:value={to} placeholder="Name or address" /></label>
			<label class="field full">Subject<input bind:value={subject} placeholder="Words in the subject" /></label>
			<label class="field">Received
				<select bind:value={period}>
					<option value="">Any time</option>
					{#each periods as label}<option value={label.toLowerCase()}>{label}</option>{/each}
					<option value="range">Date range</option>
				</select>
			</label>
			<label class="field">Attachments
				<select bind:value={attachment}>
					<option value="">No change</option>
					<option value="true">Has attachments</option>
					<option value="false">No attachments</option>
				</select>
			</label>
			{#if range}
				<label class="field">Start date<input type="date" bind:value={start} /></label>
				<label class="field">End date<input type="date" bind:value={end} /></label>
			{/if}
			<label class="field">Note<input bind:value={note} disabled={noted} placeholder="Words in a note" /></label>
			<label class="check"><input type="checkbox" bind:checked={noted} onchange={() => (note = '')} />Any note</label>
		</div>
		{#if invalid}<p class="error" role="alert">{invalid}</p>{/if}
		<div class="actions">
			<button class="btn quiet" type="button" onclick={() => dialog.close()}>Cancel</button>
			<button class="btn primary" disabled={!ready}>Apply filters</button>
		</div>
	</form>
</dialog>

<style>
	.filter {
		position: absolute;
		right: 0.2rem;
		top: 50%;
		transform: translateY(-50%);
		width: 2rem;
		height: 2rem;
		display: grid;
		place-items: center;
		background: transparent;
		border: 0;
		border-radius: var(--control-radius);
		cursor: pointer;
		color: var(--ink-soft);
	}
	.filter:hover, .active { background: var(--highlight); color: var(--important); }
	svg { width: 1.2rem; height: 1.2rem; stroke: currentColor; stroke-width: 1.7; fill: none; stroke-linecap: round; }
	dialog {
		width: min(32rem, 100vw - 2rem);
		max-height: calc(100dvh - 2rem);
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		padding: var(--gutter);
		box-shadow: var(--shadow);
	}
	p { margin: 0.5rem 0; font-size: var(--ui); }
	.fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.85rem; margin-block: 1rem; }
	.full { grid-column: 1 / -1; }
	input, select { min-width: 0; }
	.check, .actions { display: flex; align-items: center; gap: 0.5rem; }
	.check { align-self: end; min-height: 2.75rem; }
	.check input { accent-color: var(--important); }
	.actions { justify-content: flex-end; margin-top: 1rem; }
	@media (max-width: 30rem) {
		.fields { grid-template-columns: minmax(0, 1fr); gap: 0.6rem; }
		.actions { position: sticky; bottom: -1.25rem; background: var(--surface); padding-block: 0.65rem; }
	}
</style>
