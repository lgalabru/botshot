// The checks every game must pass. Each returns pass, fail or skip with a message; a skip is for
// something the server under test does not offer yet (a replay route), never for a failure.

import type { MatchAdminView, FeedMessage } from './contract.ts';
import type { ChainCheck } from './record.ts';
import type { PageProblems } from './recorder.ts';
import type { CheckResult } from './scenario.ts';
import type { Feed } from './feed.ts';

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const skip = (name: string, message: string): CheckResult => ({ name, status: 'skip', message });

export function checkFinished(final: MatchAdminView | null): CheckResult {
	if (!final) return fail('finished', 'the match was never created or could not be read');
	return final.phase === 'finished' ? pass('finished', `finished after ${final.stage_count} stage(s)`) : fail('finished', `ended in phase ${final.phase}`);
}

export function checkWinner(final: MatchAdminView | null, seatName: (id: string) => string): CheckResult {
	const standings = final?.standings ?? [];
	if (standings.length === 0) return fail('winner', 'no standings');
	const top = standings.filter((s) => s.rank === 1);
	if (top.length === 0) return fail('winner', 'standings name nobody at rank 1');
	return pass('winner', `rank 1: ${top.map((s) => seatName(s.seat_id)).join(', ')}`);
}

export function checkRecord(chain: ChainCheck | null, final: MatchAdminView | null): CheckResult {
	if (!chain) return fail('record_chain', 'the record could not be downloaded');
	if (!chain.ok) return fail('record_chain', chain.error ?? 'does not verify');
	const head = final?.record_head;
	if (head && chain.head && (head.seq !== chain.head.seq || head.hash !== chain.head.hash)) {
		// The match view can lag the file by a frame written after it was read.
		if (head.seq > chain.head.seq) return fail('record_chain', `the match says head ${head.seq}, the file ends at ${chain.head.seq}`);
	}
	return pass('record_chain', `${chain.frames} frames verify; head ${chain.head?.seq} ${chain.head?.hash.slice(0, 12)}…`);
}

export function checkFeeds(feeds: Feed[]): CheckResult {
	const bad = feeds.filter((f) => !f.seq.ok);
	const total = feeds.reduce((n, f) => n + f.messages, 0);
	if (bad.length) {
		const first = bad[0]!;
		const gap = first.seq.gaps[0] ?? first.seq.repeats[0];
		return fail('feed_seq', `${bad.length} of ${feeds.length} connections saw gaps or repeats; ${first.options.label}: after ${gap?.after} came ${gap?.got}`);
	}
	const tiers = [...new Set(feeds.map((f) => f.tier ?? '?'))].sort().join(', ');
	return pass('feed_seq', `${feeds.length} connections (${tiers}), ${total} messages, no gaps`);
}

export function checkPage(problems: (PageProblems & { pov: PageProblems | null }) | null): CheckResult {
	if (!problems) return skip('browser', 'no recording (--no-video)');
	const all = [
		...problems.console_errors.map((e) => `console: ${e}`),
		...problems.page_errors.map((e) => `page error: ${e}`),
		...problems.failed_requests.map((e) => `request: ${e}`)
	];
	if (problems.pov) {
		all.push(...problems.pov.console_errors.map((e) => `pov console: ${e}`), ...problems.pov.page_errors.map((e) => `pov page error: ${e}`), ...problems.pov.failed_requests.map((e) => `pov request: ${e}`));
	}
	if (all.length) return fail('browser', `${all.length} problem(s); first: ${all.slice(0, 3).join(' | ')}`);
	return pass('browser', 'no console errors or failed requests on the recorded page');
}

export interface ParsedReplay {
	header: { messages?: number; tier?: string; duration_ms?: number } | null;
	messages: FeedMessage[];
}

export function parseReplay(text: string): ParsedReplay {
	const lines = text.split('\n').filter((l) => l.trim());
	if (!lines.length) return { header: null, messages: [] };
	const header = JSON.parse(lines[0]!);
	return { header, messages: lines.slice(1).map((l) => (JSON.parse(l) as { msg: FeedMessage }).msg) };
}

/** JSON with object keys sorted: the replay is stored with sorted keys, the feed is not. */
export function canonical(value: unknown): string {
	if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`;
	if (value && typeof value === 'object') {
		const entries = Object.entries(value as Record<string, unknown>).filter(([, v]) => v !== undefined);
		return `{${entries.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)).map(([k, v]) => `${JSON.stringify(k)}:${canonical(v)}`).join(',')}}`;
	}
	return JSON.stringify(value);
}

/** The replay must hold everything the public feed delivered while the harness watched, in the
 *  same order. `seq` is numbered per connection and the replay is its own stream, so messages are
 *  compared by content without it; a snapshot is per connection, so it is left out. */
/** The text a public replay shows in place of a redacted line (`botshot_kit::doc::REMOVED`). */
const REMOVED = '[removed]';

/**
 * `value` as the public replay serves it: in every string, each whole-line occurrence of a
 * redacted text (starting at the string's start or after a line feed, ending at its end or before
 * one) replaced, as `botshot_kit::doc::redact` does.
 */
export function redactJson(value: unknown, texts: string[]): unknown {
	const live = texts.filter((t) => t !== '');
	if (!live.length) return value;
	const walk = (v: unknown): unknown => {
		if (typeof v === 'string') return redactLines(v, live);
		if (Array.isArray(v)) return v.map(walk);
		if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, walk(x)]));
		return v;
	};
	return walk(value);
}

function redactLines(string: string, texts: string[]): string {
	let out = '';
	let at = 0;
	scan: while (at <= string.length) {
		const rest = string.slice(at);
		for (const text of texts) {
			if (rest.startsWith(text)) {
				const end = at + text.length;
				if (end === string.length || string[end] === '\n') {
					out += REMOVED;
					at = end;
					if (at === string.length) break scan;
					continue scan;
				}
			}
		}
		const lf = rest.indexOf('\n');
		if (lf < 0) {
			out += rest;
			break;
		}
		out += rest.slice(0, lf + 1);
		at += lf + 1;
	}
	return out;
}

/**
 * Every public feed message is in the replay, in order. `redacted` holds the texts the game took
 * back (`redaction` frames): the replay serves them as `[removed]`, so ours are compared the same.
 */
export function checkReplay(replay: ParsedReplay | null, publicKept: FeedMessage[], redacted: string[] = []): CheckResult {
	if (!replay) return skip('replay', 'the server has no replay route');
	if (!replay.header) return fail('replay', 'empty replay');
	if (typeof replay.header.messages === 'number' && replay.header.messages !== replay.messages.length) {
		return fail('replay', `header says ${replay.header.messages} messages, the file has ${replay.messages.length}`);
	}
	const key = (m: FeedMessage): string | null => {
		if (m.type === 'snapshot') return null;
		const { seq: _, ...rest } = m as FeedMessage & { seq?: number };
		return canonical(redactJson(rest, redacted));
	};
	const ours = publicKept.map(key).filter((k): k is string => k !== null);
	if (!ours.length) return fail('replay', 'the public feed delivered nothing to compare');
	const theirs = replay.messages.map(key).filter((k): k is string => k !== null);
	// Ours must be a subsequence of theirs: the replay may hold more (it began before we connected).
	let at = 0;
	let missing = 0;
	let firstMissing: string | null = null;
	for (const k of ours) {
		const found = theirs.indexOf(k, at);
		if (found < 0) {
			missing++;
			firstMissing ??= k.slice(0, 120);
		} else at = found + 1;
	}
	if (missing) return fail('replay', `${missing} of the ${ours.length} messages the public feed delivered are not in the replay in order; first: ${firstMissing}`);
	const taken = redacted.length ? `, ${redacted.length} redacted texts compared as [removed]` : '';
	return pass('replay', `${replay.messages.length} messages; the ${ours.length} the public feed delivered are all in it, in order${taken}`);
}
