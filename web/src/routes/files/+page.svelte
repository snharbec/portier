<script lang="ts">
	import { api, type FileEntry, type FileList } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import FileTile from '#lib/components/FileTile.svelte';
	import FileViewer from '#lib/components/FileViewer.svelte';

	let list = $state.raw<FileList | null>(null);
	let error = $state('');
	let retry = $state(0);
	let weeks = $state(4);
	let query = $state('');
	let kind = $state('');
	const types = [['', 'All files'], ['image', 'Images'], ['pdf', 'PDFs'], ['office', 'Office'], ['other', 'Other']];
	const periods = [1, 4, 12, 52];

	$effect(() => {
		app.tick;
		retry;
		let stale = false;
		error = '';
		api.get<FileList>(`/attachments?weeks=${weeks}`)
			.then((loaded) => { if (!stale) list = loaded; })
			.catch((e) => { if (!stale) error = e.message; });
		return () => { stale = true; };
	});

	const visible = $derived.by(() => {
		const files = list?.files ?? [];
		const term = query.trim().toLowerCase();
		if (!kind && !term) return files;
		return files.filter((f) => (!kind || f.kind === kind) && (!term ||
			[f.filename, f.from_name, f.from_addr, f.subject].some((s) => s.toLowerCase().includes(term))));
	});
	const groups = $derived.by(() => {
		const now = Date.now() / 1000;
		const buckets = new Map<number, { file: FileEntry; index: number }[]>();
		visible.forEach((file, index) => {
			const week = Math.min(weeks - 1, Math.max(0, Math.floor((now - file.date) / 604800)));
			if (!buckets.has(week)) buckets.set(week, []);
			buckets.get(week)!.push({ file, index });
		});
		return buckets;
	});

	// A refresh while the viewer is open must not switch the file under the reader.
	let viewing = $state.raw<FileList | null>(null);
	let index = $state(0);
	function open(at: number) {
		if (!list) return;
		index = at;
		viewing = { files: visible, office_previews: list.office_previews };
	}
</script>

<div class="page-head">
	<h1>Attachments</h1>
	<p>Files from senders in Home and Nice to know, newest first.</p>
</div>
<div class="filters" role="search" aria-label="Attachment filters">
	<input class="input" type="search" aria-label="Find attachments" bind:value={query} placeholder="File name, sender or subject" />
	<select class="input" aria-label="Received in" bind:value={weeks} onchange={() => (list = null)}>
		{#each periods as period}
			<option value={period}>Last {period === 1 ? 'week' : `${period} weeks`}</option>
		{/each}
	</select>
	<div class="types" role="group" aria-label="File type">
		{#each types as [id, label]}
			<button class="btn small quiet" aria-pressed={kind === id} onclick={() => (kind = id)}>{label}</button>
		{/each}
	</div>
	{#if list}<span class="muted" role="status">{visible.length} {visible.length === 1 ? 'file' : 'files'}{list.files.length === 500 ? ' · newest 500 searched' : ''}</span>{/if}
</div>

{#if error}
	<p class="error" role="alert">{error} <button class="btn small" onclick={() => retry++}>Retry</button></p>
{:else if !list}
	<p class="empty" aria-busy="true">Loading attachments…</p>
{:else if !list.files.length}
	<div class="empty sheet"><strong>No attachments in this period</strong>Try a longer time range.</div>
{:else if !visible.length}
	<div class="empty sheet">
		<strong>No matching files</strong>
		<button class="btn" onclick={() => { kind = ''; query = ''; }}>Clear filters</button>
	</div>
{:else}
	{#if !list.office_previews && visible.some((f) => f.kind === 'office')}
		<p class="muted">Office files are available for download. Previews require LibreOffice on the server.</p>
	{/if}
	{#each groups as [week, items] (week)}
		<h2 class="section-title">{week === 0 ? 'This week' : week === 1 ? 'Last week' : `${week} weeks ago`} <span>{items.length}</span></h2>
		<div class="grid">
			{#each items as item (`${item.file.message_id}-${item.file.idx}`)}
				<FileTile file={item.file} officePreviews={list.office_previews} onopen={() => open(item.index)} />
			{/each}
		</div>
	{/each}
{/if}

{#if viewing}
	<FileViewer files={viewing.files} bind:index officePreviews={viewing.office_previews} onclose={() => (viewing = null)} />
{/if}

<style>
	.filters {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.75rem;
		margin-bottom: 1.25rem;
	}
	input { max-width: 32rem; }
	.types { display: flex; flex-wrap: wrap; gap: 0.25rem; }
	.filters span { justify-self: end; font-size: var(--small); }
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(12rem, 100%), 1fr));
		gap: 1rem;
	}
	.section-title { color: var(--ink); }
	.section-title span { margin-left: 0.3rem; color: var(--ink-soft); font-weight: 450; }
	@media (max-width: 44rem) {
		.filters { gap: 0.5rem; }
		input, .types { grid-column: 1 / -1; }
		input { max-width: none; }
		select.input { grid-row: 2; width: auto; justify-self: start; }
		.filters span { grid-column: 2; grid-row: 2; }
		.types .btn { padding-inline: 0.5rem; }
		.grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.65rem; }
	}
</style>
