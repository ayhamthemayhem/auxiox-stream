// Background jobs as people read them: "Scanning library" while it runs, "Library scan"
// in the admin's job list.
const RUNNING: Record<string, string> = {
	'library.scan': 'Scanning library',
	'library.analyze': 'Analysing audio',
	'metadata.sync': 'Fetching metadata'
};

const NAMES: Record<string, string> = {
	'library.scan': 'Library scan',
	'library.analyze': 'Audio analysis',
	'metadata.sync': 'Metadata update'
};

const STATUS: Record<string, string> = {
	queued: 'Waiting',
	running: 'Running',
	done: 'Done',
	failed: 'Failed',
	cancelled: 'Cancelled'
};

export const runningName = (kind: string) => RUNNING[kind] ?? kind;
export const jobName = (kind: string) => NAMES[kind] ?? kind;
export const jobStatus = (status: string) => STATUS[status] ?? status;

/** What a finished job did, from its result: "3 matched · 1 to review", "No changes". */
export function jobResult(kind: string, result: unknown): string {
	if (!result || typeof result !== 'object') return '';
	const r = result as Record<string, unknown>;
	const n = (key: string) => (typeof r[key] === 'number' ? r[key] : 0);
	const parts: string[] = [];
	const add = (value: number, text: string) => {
		if (value > 0) parts.push(`${value.toLocaleString('en')} ${text}`);
	};
	switch (kind) {
		case 'library.scan':
			add(n('added'), 'added');
			add(n('updated'), 'changed');
			add(n('moved'), 'moved');
			add(n('removed'), 'removed');
			add(n('read_errors'), 'unreadable');
			return parts.length ? `Files: ${parts.join(' · ')}` : 'No changes';
		case 'library.analyze':
			add(n('analyzed'), 'analysed');
			add(n('failed'), 'failed');
			return parts.length ? `Files: ${parts.join(' · ')}` : 'Nothing to analyse';
		case 'metadata.sync':
			add(n('matched'), 'matched');
			add(n('review'), 'to review');
			add(n('unmatched'), 'not found');
			add(n('enriched'), 'updated');
			add(n('failed'), 'failed');
			if (typeof r.stopped === 'string') parts.push(`stopped: ${r.stopped}`);
			return parts.length ? `Albums: ${parts.join(' · ')}` : 'Nothing new';
		default:
			return '';
	}
}
