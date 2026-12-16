export type ThemeChoice = 'system' | 'light' | 'dark';

const KEY = 'auxiox.theme';

class Theme {
	choice = $state<ThemeChoice>('system');

	init() {
		const saved = localStorage.getItem(KEY) as ThemeChoice | null;
		this.set(saved ?? 'system');
	}

	set(choice: ThemeChoice) {
		this.choice = choice;
		localStorage.setItem(KEY, choice);
		const root = document.documentElement;
		if (choice === 'system') root.removeAttribute('data-theme');
		else root.setAttribute('data-theme', choice);
	}
}

export const theme = new Theme();
