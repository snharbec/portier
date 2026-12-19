const KEY = 'emscreen.layout';

export const layout = $state({
	density: 'standard' as 'comfortable' | 'standard' | 'compact',
	avatars: true,
	newsletters: true,
	collapsed: false
});

try {
	const saved = JSON.parse(localStorage.getItem(KEY) ?? '{}');
	if (saved.density === 'comfortable' || saved.density === 'compact') layout.density = saved.density;
	layout.avatars = saved.avatars !== false;
	layout.newsletters = saved.newsletters !== false;
	layout.collapsed = saved.collapsed === true;
} catch {
	// The default layout also works without browser storage.
}

export function changeLayout(change: Partial<typeof layout>) {
	Object.assign(layout, change);
	try {
		localStorage.setItem(KEY, JSON.stringify(layout));
	} catch {
		// Preferences still apply for this session.
	}
}
