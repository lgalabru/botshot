// Re-implements `botshot_record::verify` (crates/botshot-record/src/lib.rs) so a run can check the
// record it downloaded without the Rust tools:
//
//   body_digest = SHA-256(salt ‖ body)
//   hash        = SHA-256(prev ‖ header ‖ body_digest)
//
// `header` is the compact JSON of {seq, wall_ms, stage, turn, step, visibility, kind} in that
// order, and `body` is the exact JSON text in the line, so it is cut out of the line rather than
// re-serialized.

import { createHash } from 'node:crypto';

export interface ChainCheck {
	ok: boolean;
	frames: number;
	head: { seq: number; hash: string } | null;
	/** Why the chain does not verify, with the 1-based line. */
	error: string | null;
	kinds: Record<string, number>;
}

const GENESIS = Buffer.alloc(32);
const HEX64 = /^[0-9a-f]{64}$/;

function sha256(...parts: Buffer[]): Buffer {
	const h = createHash('sha256');
	for (const p of parts) h.update(p);
	return h.digest();
}

/** The raw text of the line's `body` field: the frame is written with `body` last. */
export function rawBody(line: string): string | null {
	const marker = /"body_digest":"[0-9a-f]{64}","body":/.exec(line);
	if (!marker) return null;
	const rest = line.slice(marker.index + marker[0].length).trimEnd();
	if (!rest.endsWith('}')) return null;
	return rest.slice(0, -1);
}

export function verifyRecord(text: string): ChainCheck {
	const lines = text.split('\n').map((l) => l.replace(/\r$/, ''));
	if (lines.length && lines[lines.length - 1] === '') lines.pop();
	let prev: Buffer = GENESIS;
	let head: ChainCheck['head'] = null;
	const kinds: Record<string, number> = {};
	const fail = (line: number, reason: string, frames: number): ChainCheck => ({
		ok: false,
		frames,
		head,
		error: `line ${line}: ${reason}`,
		kinds
	});
	for (let i = 0; i < lines.length; i++) {
		const lineNo = i + 1;
		const line = lines[i]!;
		let frame: Record<string, unknown>;
		try {
			frame = JSON.parse(line);
		} catch (e) {
			return fail(lineNo, `not a frame: ${(e as Error).message}`, i);
		}
		if (frame.seq !== i) return fail(lineNo, `expected frame ${i}, found ${String(frame.seq)}`, i);
		for (const f of ['prev', 'hash', 'body_digest'] as const) {
			if (typeof frame[f] !== 'string' || !HEX64.test(frame[f] as string)) return fail(lineNo, `${f} is not 32 bytes of hex`, i);
		}
		if (typeof frame.salt !== 'string' || !/^([0-9a-f]{2})*$/.test(frame.salt)) return fail(lineNo, 'salt is not hex', i);
		if (!Buffer.from(frame.prev as string, 'hex').equals(prev)) return fail(lineNo, 'prev does not match the hash of the frame before', i);
		const body = rawBody(line);
		if (body === null) return fail(lineNo, 'body is not the last field of the frame', i);
		const digest = sha256(Buffer.from(frame.salt, 'hex'), Buffer.from(body, 'utf8'));
		if (!digest.equals(Buffer.from(frame.body_digest as string, 'hex'))) return fail(lineNo, 'body does not match body_digest', i);
		const header = JSON.stringify({
			seq: frame.seq,
			wall_ms: frame.wall_ms,
			stage: frame.stage ?? null,
			turn: frame.turn ?? null,
			step: frame.step ?? null,
			visibility: frame.visibility,
			kind: frame.kind
		});
		const hash = sha256(prev, Buffer.from(header, 'utf8'), digest);
		if (!hash.equals(Buffer.from(frame.hash as string, 'hex'))) return fail(lineNo, 'hash does not match prev, header and body_digest', i);
		prev = hash;
		head = { seq: i, hash: frame.hash as string };
		const kind = String(frame.kind);
		kinds[kind] = (kinds[kind] ?? 0) + 1;
	}
	return { ok: true, frames: lines.length, head, error: null, kinds };
}
