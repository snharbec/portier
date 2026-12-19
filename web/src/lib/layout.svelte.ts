const KEY = 'emscreen.layout';

export const densities = ['cards', 'comfortable', 'standard', 'compact'] as const;
export type Density = (typeof densities)[number];

export const layout = $state({
	/** For every list without a choice of its own. */
	density: 'standard' as Density,
	/** What was chosen for single lists, by their path. Newsletters start out as cards. */
	lists: { '/feed': 'cards' } as Record<string, Density>,
	avatars: true,
	collapsed: false
});

const known = (value: unknown): value is Density => densities.includes(value as Density);

try {
	const saved = JSON.parse(localStorage.getItem(KEY) ?? '{}');
	if (known(saved.density)) layout.density = saved.density;
	if (saved.lists && typeof saved.lists === 'object') {
		for (const [path, density] of Object.entries(saved.lists)) if (known(density)) layout.lists[path] = density;
	} else if (saved.newsletters === false) {
		// Earlier versions had a switch for the cards of Nice to know instead.
		layout.lists['/feed'] = layout.density;
	}
	layout.avatars = saved.avatars !== false;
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

/** How the list at this path shows its conversations. */
export const densityOf = (path: string): Density => layout.lists[path] ?? layout.density;

export const setDensity = (path: string, density: Density) =>
	changeLayout({ lists: { ...layout.lists, [path]: density } });

/** One density for every list. Nice to know is named, as it would start out as cards again. */
export const setDensityEverywhere = (density: Density) => changeLayout({ density, lists: { '/feed': density } });

/** Whether some list shows its conversations in another way than this. */
export const differsSomewhere = (density: Density) =>
	layout.density !== density || Object.values(layout.lists).some((other) => other !== density);
