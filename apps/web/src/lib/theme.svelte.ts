// The current theme as state, so canvas charts (which cannot read CSS variables live) know when
// to re-read their colours.

function initial(): 'dark' | 'light' {
	if (typeof document === 'undefined') return 'dark';
	return document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
}

export const theme = $state({ name: initial() });

export function setTheme(name: 'dark' | 'light'): void {
	theme.name = name;
	document.documentElement.dataset.theme = name;
	try {
		localStorage.setItem('botshot.theme', name);
	} catch {
		// Not remembered across visits; the switch still applies to this page.
	}
}
