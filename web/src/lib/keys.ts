// The Camelot wheel for the key picker (SCAN-009): 1A–12A are the minor keys, 1B–12B the
// major ones; neighbouring numbers are a fifth apart. The server parses and names keys
// the same way (auxiox_audio::Key).

const MAJOR = ['C', 'D♭', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
const MINOR = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'B♭', 'B'];

export interface WheelKey {
	/** "8A" */
	camelot: string;
	/** "A minor" */
	name: string;
}

/** All 24 keys round the wheel: 1A, 1B, 2A, 2B, … */
export const WHEEL: WheelKey[] = Array.from({ length: 12 }, (_, i) => i + 1).flatMap((n) => {
	const major = (((7 * (n - 8)) % 12) + 12) % 12;
	const minor = (major + 9) % 12;
	return [
		{ camelot: `${n}A`, name: `${MINOR[minor]} minor` },
		{ camelot: `${n}B`, name: `${MAJOR[major]} major` }
	];
});

export function wheelKey(camelot: string | null | undefined): WheelKey | undefined {
	const c = camelot?.trim().toUpperCase().replace(/^0/, '');
	return WHEEL.find((k) => k.camelot === c);
}
