// An entry in a "⋯" menu (Menu.svelte): a command, or a link.
import type { IconName } from './components/Icon.svelte';

export interface MenuItem {
	label: string;
	icon?: IconName;
	run?: () => void;
	href?: string;
	disabled?: boolean;
}
