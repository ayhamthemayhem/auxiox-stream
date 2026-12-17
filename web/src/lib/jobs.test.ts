import { describe, expect, it } from 'vitest';
import { jobResult } from './jobs';

describe('job results', () => {
	it('says what a run changed', () => {
		expect(jobResult('metadata.sync', { matched: 3, review: 1, enriched: 0 })).toBe(
			'Albums: 3 matched · 1 to review'
		);
		expect(jobResult('library.scan', { added: 1200, removed: 2 })).toBe(
			'Files: 1,200 added · 2 removed'
		);
		expect(jobResult('library.analyze', { analyzed: 4, failed: 0 })).toBe('Files: 4 analysed');
	});

	it('says when nothing changed, and nothing for unknown results', () => {
		expect(jobResult('metadata.sync', { matched: 0 })).toBe('Nothing new');
		expect(jobResult('library.scan', {})).toBe('No changes');
		expect(jobResult('metadata.sync', null)).toBe('');
		expect(jobResult('other.kind', { added: 1 })).toBe('');
	});
});
