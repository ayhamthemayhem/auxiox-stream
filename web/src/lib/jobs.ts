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
