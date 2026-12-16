import { describe, expect, it } from 'vitest';
import { WHEEL, wheelKey } from './keys';

describe('Camelot wheel', () => {
	it('names every key', () => {
		expect(WHEEL).toHaveLength(24);
		expect(new Set(WHEEL.map((k) => k.name)).size).toBe(24);
		expect(wheelKey('8A')?.name).toBe('A minor');
		expect(wheelKey('8B')?.name).toBe('C major');
		expect(wheelKey('1B')?.name).toBe('B major');
		expect(wheelKey('1A')?.name).toBe('G♯ minor');
		expect(wheelKey('12A')?.name).toBe('C♯ minor');
		expect(wheelKey('2B')?.name).toBe('F♯ major');
		expect(wheelKey('08a')?.camelot).toBe('8A');
		expect(wheelKey('13A')).toBeUndefined();
	});
});
