import { describe, expect, it } from 'vitest';
import { ApiError } from './api/client';
import { loadError, plainError } from './load-error';

describe('load errors', () => {
	it('keeps the status, or 0 when the server was not reached', () => {
		expect(loadError(new ApiError(404, 'Not Found'))).toEqual({
			status: 404,
			message: 'Not Found'
		});
		expect(loadError(new TypeError('Failed to fetch'))).toEqual({
			status: 0,
			message: 'Failed to fetch'
		});
	});

	it('says what went wrong in plain words', () => {
		expect(plainError({ status: 0, message: 'Failed to fetch' })).toBe(
			"The server didn't answer. Check the connection."
		);
		expect(plainError({ status: 400, message: 'query too long' })).toBe(
			'The server turned it down: query too long.'
		);
		expect(plainError({ status: 403, message: 'Forbidden' })).toBe(
			"You don't have access to this."
		);
		expect(plainError({ status: 500, message: 'Internal Server Error' })).toBe(
			'The server hit an error (500).'
		);
	});
});
