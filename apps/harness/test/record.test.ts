import { describe, expect, test } from 'bun:test';
import { createHash, randomBytes } from 'node:crypto';
import { rawBody, verifyRecord } from '../src/record.ts';

/** Writes frames the way crates/botshot-record does, to test the checker against. */
function chain(bodies: unknown[]): string {
	let prev = Buffer.alloc(32);
	const lines: string[] = [];
	bodies.forEach((body, seq) => {
		const salt = randomBytes(16);
		const bodyText = JSON.stringify(body);
		const digest = createHash('sha256').update(salt).update(bodyText).digest();
		const header = { seq, wall_ms: 1_700_000_000_000 + seq, stage: seq % 2 ? 0 : null, turn: null, step: seq, visibility: seq === 1 ? 'seat:s1' : 'public', kind: 'step_applied' };
		const hash = createHash('sha256').update(prev).update(JSON.stringify(header)).update(digest).digest();
		lines.push(JSON.stringify({ ...header, prev: prev.toString('hex'), hash: hash.toString('hex'), salt: salt.toString('hex'), body_digest: digest.toString('hex'), body }));
		prev = hash;
	});
	return lines.join('\n') + '\n';
}

describe('record chain', () => {
	const bodies = [{ a: 1 }, { text: 'naïve "quoted" ☃', n: [1, 2.5, -3] }, null, 'plain', { nested: { body_digest: 'x' } }];

	test('a well-formed chain verifies', () => {
		const result = verifyRecord(chain(bodies));
		expect(result.ok).toBe(true);
		expect(result.frames).toBe(5);
		expect(result.head?.seq).toBe(4);
		expect(result.kinds.step_applied).toBe(5);
	});

	test('an empty record verifies with no head', () => {
		expect(verifyRecord('')).toMatchObject({ ok: true, frames: 0, head: null });
	});

	test('a changed body fails at its line', () => {
		const lines = chain(bodies).split('\n');
		lines[1] = lines[1]!.replace('"n":[1,2.5,-3]', '"n":[1,2.5,-4]');
		const result = verifyRecord(lines.join('\n'));
		expect(result.ok).toBe(false);
		expect(result.error).toContain('line 2');
		expect(result.error).toContain('body_digest');
	});

	test('a changed header fails the chain hash', () => {
		const lines = chain(bodies).split('\n');
		lines[2] = lines[2]!.replace('"wall_ms":1700000000002', '"wall_ms":1700000000009');
		expect(verifyRecord(lines.join('\n')).error).toContain('line 3: hash');
	});

	test('a dropped frame breaks the numbering', () => {
		const lines = chain(bodies).split('\n');
		lines.splice(2, 1);
		expect(verifyRecord(lines.join('\n')).error).toContain('line 3: expected frame 2');
	});

	test('a reordered pair breaks the link', () => {
		const lines = chain(bodies).split('\n');
		const text = [lines[0], lines[1]!.replace('"seq":1', '"seq":1'), lines[3]!.replace('"seq":3', '"seq":2')].join('\n');
		expect(verifyRecord(text).ok).toBe(false);
	});

	test('the raw body is cut from the line, not re-serialized', () => {
		const line = '{"seq":0,"body_digest":"' + 'a'.repeat(64) + '","body":{"x": 1.50}}';
		expect(rawBody(line)).toBe('{"x": 1.50}');
	});
});
