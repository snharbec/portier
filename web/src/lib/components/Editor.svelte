<script lang="ts">
	import { Editor } from '@tiptap/core';
	import { closeHistory } from '@tiptap/pm/history';
	import { TextSelection, type Transaction } from '@tiptap/pm/state';
	import Placeholder from '@tiptap/extension-placeholder';
	import StarterKit from '@tiptap/starter-kit';
	import { onMount } from 'svelte';
	import { cursorMark } from '#lib/templates.ts';

	let {
		value = $bindable(''),
		onchange,
		onword,
		autofocus = false,
		placeholder = 'Write your message',
		label = 'Message'
	}: {
		value?: string;
		onchange?: () => void;
		/** Only mail composers handle typed words, never the template editor itself. */
		onword?: (word: string, replace: (html: string) => boolean) => boolean;
		/** Puts the cursor into the text as soon as the editor is there. */
		autofocus?: boolean;
		placeholder?: string;
		/** What the text field is called for a screen reader. */
		label?: string;
	} = $props();

	let element: HTMLDivElement;
	let editor: Editor | undefined = $state();
	let revision = $state(0);
	/** The cursor was put into the text at some point: what is inserted goes where it was left. */
	let touched = false;
	let edited = false;

	/**
	 * Takes each {cursor} out of what was just inserted between `from` and `to`, and with `move`
	 * puts the cursor where the first one was. Part of the insertion's own transaction: the mark is
	 * never saved with the draft, and one undo takes back everything.
	 */
	function placeCursor(tr: Transaction, from: number, to: number, move: boolean) {
		const marks: { from: number; to: number }[] = [];
		tr.doc.nodesBetween(from, to, (node, pos) => {
			if (!node.isTextblock) return true;
			// Read per paragraph, so a mark that is partly bold is found too.
			const text = node.textBetween(0, node.content.size, '', '\ufffc');
			for (const found of text.matchAll(cursorMark)) {
				const start = pos + 1 + found.index;
				const end = start + found[0].length;
				if (start >= from && end <= to) marks.push({ from: start, to: end });
			}
			return false;
		});
		for (const mark of marks.toReversed()) tr.delete(mark.from, mark.to);
		if (move && marks.length) tr.setSelection(TextSelection.create(tr.doc, marks[0].from)).scrollIntoView();
		return true;
	}

	function expandWord() {
		const instance = editor;
		if (!instance || !onword || !edited || instance.view.composing) return false;
		const { $from: cursor, empty } = instance.state.selection;
		if (!empty || !cursor.parent.isTextblock || instance.isActive('code') || instance.isActive('link')) return false;
		const offset = cursor.parentOffset;
		const block = cursor.parent;
		if (offset < block.content.size && !/^\s/.test(block.textBetween(offset, offset + 1, '', '\ufffc'))) return false;
		// Names have at most 40 Unicode characters. Read one more code unit for the boundary.
		const start = Math.max(0, offset - 81);
		const before = block.textBetween(start, offset, '', '\ufffc');
		const word = /\S+$/.exec(before)?.[0];
		if (!word || (start && word.length === before.length)) return false;
		const to = cursor.pos;
		const from = to - word.length;
		return onword(word, (html) => {
			if (instance.isDestroyed) return false;
			const { doc, selection } = instance.state;
			// Looking up the recipient may take time. Never overwrite an edited trigger,
			// later typing, or a selection the writer has moved elsewhere.
			if (to > doc.content.size || doc.textBetween(from, to, '\n', '\ufffc') !== word) return false;
			const end = doc.resolve(to);
			const whole = end.parent.type.name === 'paragraph' && end.parent.content.size === word.length && end.parentOffset === word.length;
			const range = whole ? { from: end.before(), to: end.after() } : { from, to };
			// One undo restores just the typed trigger, not the previous sentence.
			instance.view.dispatch(closeHistory(instance.state.tr));
			const atTrigger = selection.empty && selection.from === to;
			// Leave subsequent typing outside the last paragraph's formatting. If the
			// writer has already kept typing, ProseMirror preserves that suffix instead.
			// With a {cursor} typing goes on there, so that paragraph is not needed.
			const goesOn = atTrigger && end.parentOffset === end.parent.content.size && html.search(cursorMark) < 0;
			const inserted = instance
				.chain()
				.insertContentAt(range, goesOn ? html + '<p></p>' : html, { updateSelection: atTrigger })
				.command(({ tr }) => placeCursor(tr, range.from, tr.mapping.map(range.to), atTrigger))
				.run();
			instance.view.dispatch(closeHistory(instance.state.tr));
			return inserted;
		});
	}

	onMount(() => {
		editor = new Editor({
			element,
			extensions: [StarterKit, Placeholder.configure({ placeholder })],
			content: value,
			editorProps: {
				attributes: { 'aria-label': label, 'aria-multiline': 'true', role: 'textbox' },
				handleKeyDown: (_, event) => {
					if (event.isComposing || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return false;
					return (event.key === ' ' || event.key === 'Enter') && expandWord();
				},
				// Virtual keyboards can commit spaces/paragraphs without a matching keydown.
				handleDOMEvents: {
					beforeinput: (_, event) => {
						if (event.isComposing || !event.cancelable) return false;
						const space = event.inputType === 'insertText' && event.data === ' ';
						if (!(space || event.inputType === 'insertParagraph') || !expandWord()) return false;
						event.preventDefault();
						return true;
					}
				}
			},
			autofocus: autofocus ? 'end' : false,
			onUpdate: ({ editor }) => {
				edited = true;
				value = editor.isEmpty ? '' : editor.getHTML();
				onchange?.();
			},
			onTransaction: () => (revision += 1),
			onFocus: () => (touched = true)
		});
		return () => editor?.destroy();
	});

	/**
	 * Puts formatted text where the cursor is (at the end when the text was never clicked into).
	 * The cursor ends up after it, or where the text says {cursor}.
	 */
	export function insert(html: string) {
		if (!editor) return;
		let from = 0;
		let to = 0;
		editor
			.chain()
			.focus(touched ? undefined : 'end')
			.command(({ tr }) => {
				({ from, to } = tr.selection);
				return true;
			})
			.insertContent(html)
			// An empty paragraph is replaced as a whole, so the text may start one position earlier.
			.command(({ tr }) => placeCursor(tr, Math.max(0, from - 1), tr.mapping.map(to), true))
			.run();
	}

	const tools = [
		{ label: 'Bold', mark: 'bold', run: (e: Editor) => e.chain().focus().toggleBold().run() },
		{ label: 'Italic', mark: 'italic', run: (e: Editor) => e.chain().focus().toggleItalic().run() },
		{ label: 'List', mark: 'bulletList', run: (e: Editor) => e.chain().focus().toggleBulletList().run() },
		{ label: 'Numbered', mark: 'orderedList', run: (e: Editor) => e.chain().focus().toggleOrderedList().run() },
		{ label: 'Quote', mark: 'blockquote', run: (e: Editor) => e.chain().focus().toggleBlockquote().run() }
	];

	/** Whether the text at the cursor has this format; `revision` makes it follow each change. */
	function active(mark: string, revision: number) {
		return revision >= 0 && (editor?.isActive(mark) ?? false);
	}

	function addLink() {
		if (!editor) return;
		if (editor.isActive('link')) {
			editor.chain().focus().unsetLink().run();
			return;
		}
		const url = window.prompt('Link address');
		if (url) editor.chain().focus().setLink({ href: url }).run();
	}
</script>

<!-- The buttons take no focus from the text (mousedown), so a click formats where the cursor is;
     they stay the same elements while the text changes, else a click on one would be lost. -->
<div class="toolbar" role="toolbar" aria-label="Formatting">
	{#each tools as tool}
		<button
			type="button"
			aria-pressed={active(tool.mark, revision)}
			onmousedown={(event) => event.preventDefault()}
			onclick={() => editor && tool.run(editor)}
		>
			{tool.label}
		</button>
	{/each}
	<button type="button" aria-pressed={active('link', revision)} onmousedown={(event) => event.preventDefault()} onclick={addLink}>
		Link
	</button>
</div>
<div class="editor" bind:this={element}></div>

<style>
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
		padding: 0.5rem 0;
		border-bottom: 1px solid var(--line);
	}
	button {
		padding: 0.2rem 0.6rem;
		border: 0;
		border-radius: 6px;
		background: none;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--ink-soft);
		cursor: pointer;
	}
	button:hover,
	button[aria-pressed='true'] {
		background: color-mix(in srgb, var(--important) 14%, transparent);
		color: var(--ink);
	}
	.editor :global(.tiptap) {
		min-height: var(--editor-height, 14rem);
		padding: 1rem 0.7rem;
		outline: none;
		font-size: 1.05rem;
	}
	.editor :global(.tiptap:focus-visible) {
		box-shadow: inset 3px 0 var(--important);
	}
	.editor :global(.tiptap a) { color: var(--important); }
	.editor :global(.tiptap p) {
		margin: 0 0 0.75rem;
	}
	.editor :global(.tiptap blockquote) {
		margin: 0 0 0.75rem;
		padding-left: 0.9rem;
		border-left: 3px solid var(--line);
		color: var(--ink-soft);
	}
	.editor :global(.tiptap p.is-editor-empty:first-child::before) {
		content: attr(data-placeholder);
		color: var(--ink-soft);
		float: left;
		height: 0;
		pointer-events: none;
	}
	/* Big enough for a finger. */
	@media (pointer: coarse) {
		.toolbar button {
			min-height: 2.5rem;
			min-width: 2.75rem;
		}
	}
</style>
