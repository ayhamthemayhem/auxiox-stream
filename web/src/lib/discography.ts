// Person page discography (PER-003): release groups split by type.

export const DISCOGRAPHY_ORDER = [
	'Albums',
	'EPs',
	'Singles',
	'Compilations',
	'Live',
	'Soundtracks',
	'Remixes',
	'DJ mixes',
	'Other'
] as const;
export type DiscographyGroup = (typeof DISCOGRAPHY_ORDER)[number];

/** Which discography heading a release group goes under. */
export function discographyGroup(
	primary: string | null | undefined,
	secondary: readonly string[] = []
): DiscographyGroup {
	const sec = secondary.map((s) => s.toLowerCase());
	if (sec.includes('dj-mix')) return 'DJ mixes';
	if (sec.includes('live')) return 'Live';
	if (sec.includes('soundtrack')) return 'Soundtracks';
	if (sec.includes('remix')) return 'Remixes';
	if (sec.includes('compilation')) return 'Compilations';
	switch ((primary ?? 'album').toLowerCase()) {
		case 'album':
			return 'Albums';
		case 'ep':
			return 'EPs';
		case 'single':
			return 'Singles';
		default:
			return 'Other';
	}
}

/** Items grouped under the headings, in display order; empty groups are left out. */
export function groupDiscography<
	T extends { primary_type?: string | null; secondary_types: string[] }
>(items: readonly T[]): { group: DiscographyGroup; items: T[] }[] {
	return DISCOGRAPHY_ORDER.map((group) => ({
		group,
		items: items.filter((i) => discographyGroup(i.primary_type, i.secondary_types) === group)
	})).filter((g) => g.items.length > 0);
}
