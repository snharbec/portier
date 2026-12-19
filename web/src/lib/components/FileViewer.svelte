<script lang="ts">
	import type { FileEntry } from '#lib/api.ts';
	import { downloadUrl, imageUrl, pdfUrl } from '#lib/files.ts';
	import { displayName, fileSize, fullDate } from '#lib/format.ts';
	import type { PDFDocumentProxy } from 'pdfjs-dist';
	import { onMount } from 'svelte';

	let {
		files,
		index = $bindable(),
		officePreviews,
		onclose,
		emailLink = true
	}: {
		files: FileEntry[];
		index: number;
		officePreviews: boolean;
		onclose: () => void;
		/** Off when the viewer is opened from inside the email itself. */
		emailLink?: boolean;
	} = $props();

	let dialog: HTMLDialogElement;
	let pages: HTMLDivElement | undefined = $state();
	let doc = $state<PDFDocumentProxy | null>(null);
	let ratio = $state(1.414);
	let error = $state('');
	let loading = $state(false);
	let actualSize = $state(false);
	let imageFailed = $state(false);

	const file = $derived(files[index]);
	const pdf = $derived(pdfUrl(file, officePreviews));

	onMount(() => dialog.showModal());

	// Load the document whenever another file is shown. The effect must depend on the URL only:
	// it writes `doc`, so reading `doc` here would make it restart itself.
	$effect(() => {
		const url = pdf;
		error = '';
		if (!url) {
			loading = false;
			return;
		}
		let stale = false;
		let loaded: PDFDocumentProxy | null = null;
		loading = true;
		import('#lib/pdf.ts')
			.then(({ loadPdf }) => loadPdf(url))
			.then(async (opened) => {
				if (stale) return void opened.loadingTask.destroy();
				loaded = opened;
				const first = (await opened.getPage(1)).getViewport({ scale: 1 });
				if (stale) return;
				ratio = first.height / first.width;
				doc = opened;
			})
			.catch((e) => {
				if (!stale) error = e.message;
			})
			.finally(() => {
				if (!stale) loading = false;
			});
		return () => {
			stale = true;
			doc = null;
			loaded?.loadingTask.destroy();
		};
	});

	/** Draws a page when it scrolls into view, so long documents open at once. */
	function page(canvas: HTMLCanvasElement, params: { doc: PDFDocumentProxy; number: number }) {
		const observer = new IntersectionObserver(
			async ([entry]) => {
				if (!entry.isIntersecting) return;
				observer.disconnect();
				const { renderPage } = await import('#lib/pdf.ts');
				await renderPage(params.doc, params.number, canvas, canvas.clientWidth).catch(() => {});
			},
			{ root: pages, rootMargin: '600px' }
		);
		observer.observe(canvas);
		return { destroy: () => observer.disconnect() };
	}

	function step(by: number) {
		const next = index + by;
		if (next < 0 || next >= files.length) return;
		index = next;
		actualSize = imageFailed = false;
		pages?.scrollTo(0, 0);
	}

	function onkeydown(event: KeyboardEvent) {
		if (event.altKey || event.ctrlKey || event.metaKey) return;
		if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
			event.preventDefault();
			step(event.key === 'ArrowLeft' ? -1 : 1);
		}
	}

	const whyNoPreview = $derived(
		file.kind === 'office' && !officePreviews
			? 'Office documents can be shown here once LibreOffice is installed on the server.'
			: 'This kind of file cannot be shown here.'
	);
</script>

<dialog bind:this={dialog} {onclose} {onkeydown} aria-label={file.filename}>
	<header>
		<div class="what" aria-live="polite">
			<strong>{file.filename}</strong>
			<span class="muted">
				{displayName(file.from_name, file.from_addr)}, {fullDate(file.date)}, {fileSize(file.size)}
			</span>
		</div>
		{#if emailLink}<a class="btn small" href="/thread/{file.thread_id}">Open email</a>{/if}
		<a class="btn small primary" href={downloadUrl(file)} download={file.filename}>Download</a>
		<button class="btn small quiet" onclick={() => dialog.close()}>Close</button>
	</header>

	<div class="stage" bind:this={pages}>
		{#if file.kind === 'image' && !imageFailed}
			{#key file}
				<img class:actualSize src={imageUrl(file)} alt={file.filename} onerror={() => (imageFailed = true)} />
			{/key}
		{:else if doc}
			{#key doc}
				{#each { length: doc.numPages } as _, i}
					<canvas use:page={{ doc, number: i + 1 }} style="aspect-ratio: 1 / {ratio}"></canvas>
				{/each}
			{/key}
		{:else if loading}
			<p class="note" aria-busy="true">
				{file.kind === 'office' ? 'Preparing the document. The first time takes a few seconds.' : 'Loading'}
			</p>
		{:else}
			<div class="note">
				<strong>No preview for {file.filename}</strong>
				<p>{imageFailed ? 'The image could not be loaded. You can still download the original.' : error || whyNoPreview}</p>
			</div>
		{/if}
	</div>

	<footer>
		<button class="btn small" onclick={() => step(-1)} disabled={index === 0}>Previous</button>
		<span class="muted" role="status">{index + 1} of {files.length}</span>
		<button class="btn small" onclick={() => step(1)} disabled={index === files.length - 1}>Next</button>
		{#if file.kind === 'image' && !imageFailed}
			<button class="btn small quiet" onclick={() => (actualSize = !actualSize)}>{actualSize ? 'Fit image' : 'Actual size'}</button>
		{/if}
	</footer>
</dialog>

<style>
	dialog {
		width: min(60rem, 100vw - 1.5rem);
		height: min(100dvh - 1.5rem, 70rem);
		max-width: none;
		max-height: none;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--paper);
		color: var(--ink);
		overflow: hidden;
	}
	dialog[open] {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		grid-template-columns: minmax(0, 1fr);
	}
	header,
	footer {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.7rem 1rem;
		background: var(--surface);
	}
	header {
		border-bottom: 1px solid var(--line);
		flex-wrap: wrap;
	}
	footer {
		border-top: 1px solid var(--line);
		justify-content: center;
		flex-wrap: wrap;
		gap: 0.6rem;
		font-variant-numeric: tabular-nums;
	}
	.what {
		display: grid;
		flex: 1;
		min-width: 10rem;
	}
	.what strong,
	.what span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.what span {
		font-size: 0.85rem;
	}
	.stage {
		overflow: auto;
		grid-template-columns: minmax(0, 1fr);
		overscroll-behavior: contain;
		padding: 1rem;
		display: grid;
		gap: 1rem;
		align-content: start;
		justify-items: center;
	}
	img.actualSize { max-width: none; max-height: none; justify-self: start; }
	img {
		max-width: 100%;
		max-height: calc(100dvh - 12rem);
		object-fit: contain;
		height: auto;
		border-radius: 6px;
		background: #fff;
	}
	canvas {
		width: min(100%, 52rem);
		background: #fff;
		border: 1px solid var(--line);
	}
	.note {
		align-self: center;
		overflow-wrap: anywhere;
		min-width: 0;
		text-align: center;
		padding: 3rem 1rem;
		color: var(--ink-soft);
	}
	.note strong {
		font: 700 1.25rem var(--display);
		color: var(--ink);
	}
	@media (max-width: 44rem) {
		dialog { width: 100vw; height: 100dvh; border: 0; border-radius: 0; }
		header, footer { gap: 0.35rem; padding: 0.55rem 0.75rem; }
		header, footer { padding-inline: calc(0.75rem + env(safe-area-inset-left)) calc(0.75rem + env(safe-area-inset-right)); }
		header { padding-top: calc(0.55rem + env(safe-area-inset-top)); }
		footer { padding-bottom: calc(0.55rem + env(safe-area-inset-bottom)); }
		.what { flex-basis: 100%; }
		.btn.small { padding-inline: 0.5rem; }
		.stage { padding: 0.6rem; }
	}
</style>
