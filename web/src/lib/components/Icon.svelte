<script lang="ts" module>
	const PATHS = {
		home: 'M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z',
		album: 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm0 7a3 3 0 1 1 0 6 3 3 0 0 1 0-6z',
		artist: 'M12 12a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zm-8 9c0-4 3.6-7 8-7s8 3 8 7',
		tracks: 'M4 6h12M4 12h12M4 18h8M19 4v11.5a2.5 2.5 0 1 1-2-2.45',
		settings:
			'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7.6 7.6 0 0 0-2-1.2L14.5 3h-4l-.4 2.6a7.6 7.6 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6a7.4 7.4 0 0 0 0 2.4l-2 1.6 2 3.4 2.4-1a7.6 7.6 0 0 0 2 1.2l.4 2.6h4l.4-2.6a7.6 7.6 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2z',
		admin: 'M12 3 4 6v6c0 4.5 3.4 8.4 8 9 4.6-.6 8-4.5 8-9V6z',
		refresh: 'M20 11a8 8 0 0 0-14.9-3.9M4 4v4h4M4 13a8 8 0 0 0 14.9 3.9M20 20v-4h-4',
		logout: 'M15 4h3a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-3M10 17l5-5-5-5M15 12H3',
		back: 'M15 18l-6-6 6-6',
		check: 'M5 12.5l4.5 4.5L19 7.5',
		x: 'M6 6l12 12M18 6 6 18',
		download: 'M12 4v11m0 0-4-4m4 4 4-4M5 20h14',
		disc: 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm0 8.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z',
		plus: 'M12 5v14M5 12h14',
		trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
		sparkle:
			'M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6',
		search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zm9 16-4.35-4.35',
		play: 'M7 4.5v15l12-7.5z',
		pause: 'M8 5v14M16 5v14',
		/** Solid glyphs for the transport buttons. */
		playSolid: 'M7 4v16l13-8z',
		pauseSolid: 'M6 4h4v16H6zM14 4h4v16h-4z',
		volume: 'M4 9v6h4l5 4V5L8 9zM16.5 8.5a5 5 0 0 1 0 7M19 6a8.5 8.5 0 0 1 0 12',
		mute: 'M4 9v6h4l5 4V5L8 9zM17 9l5 6M22 9l-5 6',
		next: 'M5 5l10 7-10 7zM19 5v14',
		prev: 'M19 5 9 12l10 7zM5 5v14',
		shuffle: 'M3 7h4l10 10h4m-3-3 3 3-3 3M3 17h4l2.5-2.5m5-5L17 7h4m-3-3 3 3-3 3',
		edit: 'M4 20h4L19 9l-4-4L4 16zM14 6l4 4',
		eye: 'M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12zm10-3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
		eyeOff:
			'M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c6.4 0 10 7 10 7a17 17 0 0 1-3.3 4.1M6.6 6.6C3.9 8.3 2 12 2 12s3.6 7 10 7a9.7 9.7 0 0 0 5.4-1.6M9.9 9.9a3 3 0 0 0 4.2 4.2',
		external: 'M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5',
		chevron: 'M6 9l6 6 6-6',
		grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01',
		review: 'M9 11l3 3 8-8M20 12v7a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h11',
		sources: 'M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1M15 4v4M9 10v4M17 16v4',
		image: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15 9h.01',
		moreSolid: 'M4 10.75h2.5v2.5H4zM10.75 10.75h2.5v2.5h-2.5zM17.5 10.75H20v2.5h-2.5z',
		// The track now (a box) and what comes after it: not three lines like the playlists.
		queue: 'M4 4h16v6H4zM4 15h16M4 20h11',
		playlist: 'M4 6h14M4 11h14M4 16h8M16 14.5v6l5-3z',
		playlistAdd: 'M4 6h14M4 11h14M4 16h8M18 14v7M14.5 17.5h7',
		playNext: 'M4 6h10M4 11h10M4 16h6M15 13.5v7l6-3.5z',
		arrowUp: 'M12 19V5M5.5 11.5 12 5l6.5 6.5',
		arrowDown: 'M12 5v14M5.5 12.5 12 19l6.5-6.5',
		lock: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3',
		repeat: 'M4 11V7h14M15 4l3 3-3 3M20 13v4H6M9 20l-3-3 3-3',
		repeatOne: 'M4 11V7h14M15 4l3 3-3 3M20 13v4H6M9 20l-3-3 3-3M11 10.5l1.5-1v5',
		expand: 'M4 14v6h6M4 20l6.5-6.5M20 10V4h-6M20 4l-6.5 6.5',
		/* A liner note: a sleeve with lines of credits. */
		credits: 'M5 3h14v18H5zM9 8h6M9 12h6M9 16h4',
		users:
			'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6M16 4.3a3.5 3.5 0 0 1 0 6.4M18 14.4c2.1.8 3.5 2.8 3.5 5.6'
	} as const;
	export type IconName = keyof typeof PATHS;
	export { PATHS };
</script>

<script lang="ts">
	let {
		name,
		size = 20,
		stroke = 1.8
	}: { name: IconName; size?: number; stroke?: number } = $props();
	const solid = $derived(name.endsWith('Solid'));
</script>

<svg
	width={size}
	height={size}
	viewBox="0 0 24 24"
	fill={solid ? 'currentColor' : 'none'}
	stroke={solid ? 'none' : 'currentColor'}
	stroke-width={stroke}
	stroke-linecap="square"
	stroke-linejoin="miter"
	aria-hidden="true"
>
	<path d={PATHS[name]} />
</svg>
