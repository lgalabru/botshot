// The checks every game must pass. Each returns pass, fail or skip with a message; a skip is for
// something the server under test does not offer yet (a replay route), never for a failure.

import type { AnyMatchAdminView, AnyFeedMessage } from './contract.ts';
import type { ChainCheck } from './record.ts';
import type { PageProblems } from './recorder.ts';
import type { CheckResult } from './scenario.ts';
import type { Feed } from './feed.ts';

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const skip = (name: string, message: string): CheckResult => ({ name, status: 'skip', message });

export function checkFinished(final: AnyMatchAdminView | null): CheckResult {
	if (!final) return fail('finished', 'the match was never created or could not be read');
	return final.phase === 'finished' ? pass('finished', `finished after ${final.stage_count} stage(s)`) : fail('finished', `ended in phase ${final.phase}`);
}

export function checkWinner(final: AnyMatchAdminView | null, seatName: (id: string) => string): CheckResult {
	const standings = final?.standings ?? [];
	if (standings.length === 0) return fail('winner', 'no standings');
	const top = standings.filter((s) => s.rank === 1);
	if (top.length === 0) return fail('winner', 'standings name nobody at rank 1');
	return pass('winner', `rank 1: ${top.map((s) => seatName(s.seat_id)).join(', ')}`);
}

export function checkRecord(chain: ChainCheck | null, final: AnyMatchAdminView | null): CheckResult {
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
	messages: AnyFeedMessage[];
}

export function parseReplay(text: string): ParsedReplay {
	const lines = text.split('\n').filter((l) => l.trim());
	if (!lines.length) return { header: null, messages: [] };
	const header = JSON.parse(lines[0]!);
	return { header, messages: lines.slice(1).map((l) => (JSON.parse(l) as { msg: AnyFeedMessage }).msg) };
}

/** The replay must hold everything the public feed delivered while the harness watched. A
 *  snapshot is per connection, so it is left out of the comparison. */
export function checkReplay(replay: ParsedReplay | null, publicKept: AnyFeedMessage[]): CheckResult {
	if (!replay) return skip('replay', 'the server has no replay route');
	if (!replay.header) return fail('replay', 'empty replay');
	if (typeof replay.header.messages === 'number' && replay.header.messages !== replay.messages.length) {
		return fail('replay', `header says ${replay.header.messages} messages, the file has ${replay.messages.length}`);
	}
	const seqOf = (m: AnyFeedMessage) => ('seq' in m && typeof m.seq === 'number' && m.type !== 'snapshot' ? m.seq : null);
	const ours = publicKept.map(seqOf).filter((s): s is number => s !== null);
	if (!ours.length) return fail('replay', 'the public feed delivered nothing to compare');
	const lo = Math.min(...ours);
	const hi = Math.max(...ours);
	const theirs = replay.messages.map(seqOf).filter((s): s is number => s !== null && s >= lo && s <= hi);
	const set = new Set(theirs);
	const missing = ours.filter((s) => !set.has(s));
	if (missing.length || theirs.length !== ours.length) {
		return fail('replay', `public feed delivered ${ours.length} messages in seq ${lo}..${hi}, the replay has ${theirs.length} there${missing.length ? `; missing seq ${missing.slice(0, 5).join(', ')}` : ''}`);
	}
	return pass('replay', `${replay.messages.length} messages; the ${ours.length} the public feed delivered all match`);
}
