import { api, type MailTemplate } from './api.ts';
import { templateTriggers } from './templates.ts';

// A docked draft can stay open while the user edits or imports templates in Settings.
let version = $state(0);

export function refreshTemplates() {
	version++;
}

export function templateLibrary() {
	let items = $state.raw<MailTemplate[]>([]);
	let loading = $state(true);
	let ready: Promise<void> = Promise.resolve();
	let error = $state('');
	const triggers = $derived(templateTriggers(items));

	$effect(() => {
		version;
		let stale = false;
		loading = true;
		error = '';
		ready = api.get<MailTemplate[]>('/templates')
			.then((list) => { if (!stale) items = list; })
			.catch((e) => {
				if (stale) return;
				items = [];
				error = e.message;
			})
			.finally(() => { if (!stale) loading = false; });
		return () => { stale = true; };
	});

	return {
		get ready() { return ready; },
		get items() { return items; },
		get triggers() { return triggers; },
		get loading() { return loading; },
		get error() { return error; }
	};
}
