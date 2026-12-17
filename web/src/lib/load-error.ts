// What a detail page could not load, for its "not found" or "couldn't open" state
// (Missing.svelte).
import { ApiError } from './api/client';

/** The server's status, or 0 when it was not reached. */
export interface LoadError {
	status: number;
	message: string;
}

export function loadError(e: unknown): LoadError {
	if (e instanceof ApiError) return { status: e.status, message: e.message };
	return { status: 0, message: e instanceof Error ? e.message : String(e) };
}

/** What went wrong, for people: no codes or server wording unless there is nothing else. */
export function plainError(err: LoadError): string {
	if (err.status === 0) return "The server didn't answer. Check the connection.";
	if (err.status === 400 && err.message) return `The server turned it down: ${err.message}.`;
	if (err.status === 401) return 'You were signed out. Sign in again.';
	if (err.status === 403) return "You don't have access to this.";
	if (err.status === 404) return "It isn't there any more.";
	return `The server hit an error (${err.status}).`;
}
