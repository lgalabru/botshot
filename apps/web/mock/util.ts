// Small helpers for the mock: errors in the contract's shape, ids, a seeded random source and
// the record's hash chain.

import { createHash, randomBytes } from 'node:crypto';
import type { ErrorCode } from '../src/lib/api/types.ts';

export class MockError extends Error {
	constructor(
		readonly status: number,
		readonly code: ErrorCode,
		message: string
	) {
		super(message);
	}
}

export const fail = {
	badRequest: (m: string) => new MockError(400, 'bad_request', m),
	unauthorized: (m = 'Sign in first.') => new MockError(401, 'unauthorized', m),
	forbidden: (m: string) => new MockError(403, 'forbidden', m),
	notFound: (m = 'Not found.') => new MockError(404, 'not_found', m),
	conflict: (m: string) => new MockError(409, 'conflict', m),
	tooLarge: (m: string) => new MockError(413, 'too_large', m),
	unavailable: (m: string) => new MockError(503, 'unavailable', m)
};

export function id(prefix: string): string {
	return `${prefix}_${randomBytes(5).toString('hex')}`;
}

export function secret(): string {
	return randomBytes(18).toString('base64url');
}

/** Join codes avoid letters that read alike (0/O, 1/I/L). */
export function joinCode(): string {
	const alphabet = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
	const bytes = randomBytes(6);
	return Array.from(bytes, (b) => alphabet[b % alphabet.length]).join('');
}

export function sha256(data: string | Uint8Array): string {
	return createHash('sha256').update(data).digest('hex');
}

export function now(): string {
	return new Date().toISOString();
}

/** A deterministic random source (mulberry32), so a stage's synthetic market is repeatable. */
export function rng(seed: string): () => number {
	let a = Number.parseInt(sha256(seed).slice(0, 8), 16) >>> 0;
	return () => {
		a = (a + 0x6d2b79f5) >>> 0;
		let t = a;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

/** A normally distributed draw from a uniform source (Box–Muller). */
export function gauss(random: () => number): number {
	const u = Math.max(random(), 1e-12);
	return Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * random());
}

export function utf8Length(text: string): number {
	return new TextEncoder().encode(text).length;
}
