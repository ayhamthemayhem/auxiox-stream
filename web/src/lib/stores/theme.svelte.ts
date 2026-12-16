export type ThemeChoice = 'system' | 'light' | 'dark';

const KEY = 'auxiox.theme';

/** The browser chrome colour for each look (the rail's ink, or the paper ground). */
const CHROME = { dark: '#0d0c0e', light: '#f6f4f7' };

class Theme {
	choice = $state<ThemeChoice>('dark');

	init() {
		const saved = localStorage.getItem(KEY) as ThemeChoice | null;
		this.set(saved === 'light' || saved === 'system' ? saved : 'dark');
	}

	set(choice: ThemeChoice) {
		this.choice = choice;
		localStorage.setItem(KEY, choice);
		const root = document.documentElement;
		if (choice === 'system') root.removeAttribute('data-theme');
		else root.setAttribute('data-theme', choice);
		const light =
			choice === 'light' ||
			(choice === 'system' && matchMedia('(prefers-color-scheme: light)').matches);
		document
			.querySelector('meta[name="theme-color"]')
			?.setAttribute('content', light ? CHROME.light : CHROME.dark);
	}
}

export const theme = new Theme();
