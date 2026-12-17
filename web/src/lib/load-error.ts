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
