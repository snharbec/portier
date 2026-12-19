<script lang="ts">
	import { untrack } from 'svelte';
	import { api, type Addr } from '#lib/api.ts';
	import { displayName } from '#lib/format.ts';

	let { label, value = $bindable(''), onchange }: {
		label: string;
		value: string;
		onchange: () => void;
	} = $props();

	const id = $props.id();
	// Match the server's comma and semicolon separators. A group supplies several addresses.
	const split = (text: string) => text.split(/[,;]/).map((part) => part.trim()).filter(Boolean);
	let addresses = $state(untrack(() => split(value)));
	let text = $state('');
	let editing = $state<number | null>(null);
	let suggestions = $state<Addr[]>([]);
	let selected = $state(-1);
	let input: HTMLInputElement;
	let focused = $state(false);

	$effect(() => {
		const term = text.trim();
		suggestions = [];
		selected = -1;
		if (!focused || term.length < 2) return;
		let stale = false;
		const timer = setTimeout(async () => {
			// Suggestions are optional: a contact lookup must never prevent manual entry.
			const contacts = await api.get<Addr[]>(`/contacts?q=${encodeURIComponent(term)}`).catch(() => []);
			if (!stale) suggestions = contacts;
		}, 150);
		return () => { stale = true; clearTimeout(timer); };
	});

	// Autosave and Ctrl+Enter see the current input, even before blur/Enter turns it into a chip.
	function publish() {
		let next = addresses.join(', ');
		if (text.trim()) {
			if (editing === null) next = next ? `${next}, ${text.trim()}` : text.trim();
			else {
				const fields = addresses.slice();
				fields.splice(editing, 0, text.trim());
				next = fields.join(', ');
			}
		}
		if (value === next) return;
		value = next;
		onchange();
	}

	function commit(raw = text) {
		if (raw.trim()) addresses.splice(editing ?? addresses.length, 0, ...split(raw));
		editing = null;
		text = '';
		input.value = '';
		suggestions = [];
		selected = -1;
		publish();
	}

	function edit(index: number) {
		editing = index;
		text = addresses.splice(index, 1)[0];
		input.focus();
	}

	function typed(event: Event) {
		text = input.value;
		if ((event as InputEvent).isComposing) return;
		if (/[,;]/.test(text)) commit();
		else publish();
	}

	function keydown(event: KeyboardEvent) {
		if (event.ctrlKey || event.metaKey || event.altKey || event.isComposing) return;
		if (suggestions.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
			event.preventDefault();
			const step = event.key === 'ArrowDown' ? 1 : -1;
			selected = selected < 0 && step < 0 ? suggestions.length - 1 : (selected + step + suggestions.length) % suggestions.length;
			document.getElementById(`${id}-${selected}`)?.scrollIntoView({ block: 'nearest' });
		} else if (event.key === 'Enter' || (event.key === 'Tab' && selected >= 0)) {
			event.preventDefault();
			commit(suggestions[selected]?.address ?? text);
		} else if (event.key === 'Escape') {
			// In a dialog the first Escape closes the suggestions, the next one the dialog.
			if (suggestions.length) event.preventDefault();
			suggestions = [];
			selected = -1;
		} else if (event.key === 'Backspace' && !text && editing === null && addresses.length) {
			event.preventDefault();
			edit(addresses.length - 1);
		}
	}
</script>

<div class="recipients">
	<label for={id}>{label}</label>
	<div class="tokens">
		{#each addresses as address, index}
			<span class="chip">
				<button class="address" title="Edit {address}" onclick={() => edit(index)}>{address}</button>
				<button class="remove" aria-label="Remove {address} from {label}" onclick={() => { addresses.splice(index, 1); publish(); }}>×</button>
			</span>
		{/each}
		<input {id} name="recipients-{id}" type="text" value={text} role="combobox" aria-autocomplete="list"
			aria-expanded={suggestions.length > 0} aria-controls="{id}-contacts"
			aria-activedescendant={selected >= 0 ? `${id}-${selected}` : undefined}
			bind:this={input} onkeydown={keydown} oninput={typed} onfocus={() => (focused = true)}
			onblur={() => { focused = false; commit(); }} autocomplete="off" autocorrect="off" autocapitalize="off"
			spellcheck="false" data-1p-ignore data-lpignore="true" data-form-type="other"
			placeholder={addresses.length || editing !== null ? '' : 'Name or address'} />
	</div>
	{#if suggestions.length}
		<ul id="{id}-contacts" class="sheet" role="listbox" aria-label="Suggested recipients for {label}">
			{#each suggestions as contact, index}
				<li role="presentation">
					<button id="{id}-{index}" role="option" aria-selected={selected === index} tabindex="-1"
						onmousedown={(event) => event.preventDefault()} onclick={() => commit(contact.address)}>
						<strong>{displayName(contact.name, contact.address)}</strong>
						<span class="muted">{contact.group ? `Group · ${split(contact.address).length} addresses` : contact.address}</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.recipients { display: flex; align-items: baseline; min-width: 0; flex: 1; gap: 0.55rem; }
	label { flex: 0 0 var(--label); font-size: var(--ui); color: var(--ink-soft); }
	.tokens { display: flex; flex-wrap: wrap; flex: 1; align-items: center; gap: 0.25rem; min-width: 0; padding: 0.4rem 0; }
	input { flex: 1 1 6rem; min-width: 0; padding: 0.35rem 0; border: 0; background: transparent; outline-offset: 0; }
	.chip { display: inline-flex; align-items: center; max-width: 100%; color: var(--important); background: var(--highlight); border-radius: var(--control-radius); }
	button { background: transparent; border: 0; cursor: pointer; border-radius: var(--control-radius); }
	.address { min-width: 0; font-size: var(--small); padding: 0.32rem 0 0.32rem 0.5rem; text-align: left; overflow-wrap: anywhere; }
	.address:hover { text-decoration: underline; }
	.remove { padding: 0 0.5rem; font-size: 1.1rem; }
	.remove:hover { color: var(--junk); }
	ul {
		position: absolute;
		top: 100%;
		left: var(--label);
		right: 0;
		z-index: var(--z-dropdown);
		list-style: none;
		margin: 0;
		padding: 0.3rem;
		box-shadow: var(--shadow);
		max-height: min(14rem, 34dvh);
		overflow-y: auto;
	}
	li button { display: grid; width: 100%; padding: 0.4rem 0.6rem; text-align: left; overflow-wrap: anywhere; }
	li button:hover, li button[aria-selected='true'] { background: var(--highlight); }
	@media (pointer: coarse) { input { font-size: 1rem; } .remove { min-height: 2.25rem; min-width: 2.25rem; } }
</style>
