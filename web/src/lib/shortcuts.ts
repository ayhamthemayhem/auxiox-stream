// The keyboard shortcuts the layout handles (+layout.svelte `onKey`), listed once for
// Settings, the "?" sheet and the player's tooltips.

export const SHORTCUTS: [string[], string][] = [
	[['Space'], 'Play or pause'],
	[['←', '→'], 'Back or forward 10 seconds'],
	[['Shift ←', 'Shift →'], 'Previous or next track'],
	[['M'], 'Mute or unmute'],
	[['Z'], 'Undo, while a message offers it'],
	[['/'], 'Search'],
	[['?'], 'This list']
];

/** A control's tooltip with its key: "Pause (Space)". */
export const withKey = (label: string, key: string) => `${label} (${key})`;
