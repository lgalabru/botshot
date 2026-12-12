// The mock's live feed: one hub per match and four tiers (docs/api.md, "The feed";
// docs/platform.md, section 6). Every viewer, a socket or one tier's replay recording, numbers
// its own messages, because a module game sends some messages to one viewer only.

import type { ServerWebSocket } from 'bun';
import type { Doc, DocEvent, DocMessage, FeedHello, FeedMessage, LiveEvent, MatchView } from '../src/lib/api/types.ts';
import {
	adminView,
	findByToken,
	findSpectator,
	getMatch,
	listeners,
	view,
	viewerKey,
	type DocChange,
	type HeldDocEvent,
	type MockMatch,
	type Viewer
} from './store.ts';
import { speedOf } from './speed.ts';
import { MockError } from './util.ts';

export interface SocketData extends Viewer {
	matchId: string;
	/** Null until the hello has been answered. */
	ready: boolean;
}

export type FeedSocket = ServerWebSocket<SocketData>;

const hubs = new Map<string, Set<FeedSocket>>();

let adminKey: string | null = null;
export function setAdminKey(key: string | null): void {
	adminKey = key;
}

type Unnumbered = FeedMessage extends infer M ? (M extends { seq: number } ? Omit<M, 'seq'> : never) : never;

function matchFor(m: MockMatch, v: Viewer): MatchView {
	return v.tier === 'admin' ? adminView(m) : view(m, { seatId: v.seatId });
}

/** Removes what a tier may not see: decision memos and raw answers belong to their own seat and
 *  to organizers. */
function eventFor(event: LiveEvent, v: Viewer): LiveEvent {
	if (!event.decision) return event;
	if (v.tier === 'admin' || (v.tier === 'seat' && v.seatId === event.seat_id)) return event;
	const { memo: _memo, raw: _raw, ...rest } = event.decision;
	return { ...event, decision: rest };
}

function docEventsFor(events: HeldDocEvent[], v: Viewer): DocEvent[] {
	const key = viewerKey(v);
	const out: DocEvent[] = [];
	for (const { to, ...event } of events) {
		if (to == null) out.push(event);
		else if (v.tier === 'admin' || to === key) out.push({ ...event, private: true });
	}
	return out;
}

function docFor(m: MockMatch, v: Viewer): Doc | null {
	const d = m.doc;
	if (!d) return null;
	const key = viewerKey(v);
	return {
		stage: d.stage,
		clock_ms: d.clock_ms,
		public: structuredClone(d.public),
		mine: key ? structuredClone(d.mine.get(key) ?? null) : null,
		admin: v.tier === 'admin' ? structuredClone(d.admin) : null,
		series: structuredClone(d.series),
		events: docEventsFor(d.events, v).slice(-500)
	};
}

function snapshotFor(m: MockMatch, v: Viewer): Unnumbered {
	const live = m.live ? { ...m.live, events: m.live.events.map((e) => eventFor(e, v)) } : null;
	return {
		type: 'snapshot',
		tier: v.tier,
		seat_id: v.seatId,
		spectator_id: v.spectatorId,
		match: matchFor(m, v),
		live: live ? structuredClone(live) : null,
		doc: docFor(m, v)
	};
}

function sockets(matchId: string): FeedSocket[] {
	return [...(hubs.get(matchId) ?? [])].filter((ws) => ws.data.ready);
}

/** Sends to every socket and records at each replay tier. `build` may return null to skip a
 *  viewer. */
function deliver(m: MockMatch, build: (v: Viewer) => Unnumbered | null): void {
	for (const ws of sockets(m.id)) {
		const message = build(ws.data);
		if (!message) continue;
		ws.data.seq += 1;
		ws.send(JSON.stringify({ ...message, seq: ws.data.seq }));
	}
	const replay = m.replay;
	if (!replay) return;
	const t = Math.round((Date.now() - replay.startedAt) * speedOf(m));
	for (const track of Object.values(replay.tracks)) {
		const message = build(track.viewer);
		if (!message) continue;
		track.viewer.seq += 1;
		// Copied, so later changes to the held state do not rewrite the recording.
		track.lines.push({ t, msg: structuredClone({ ...message, seq: track.viewer.seq }) as FeedMessage });
	}
}

/** Starts recording a match at the public and admin tiers, each from a snapshot. */
export function startRecording(m: MockMatch): void {
	if (m.replay) return;
	const viewer = (tier: 'public' | 'admin'): Viewer => ({ tier, seatId: null, spectatorId: null, seq: 0 });
	m.replay = { startedAt: Date.now(), tracks: { public: { viewer: viewer('public'), lines: [] }, admin: { viewer: viewer('admin'), lines: [] } } };
	for (const track of Object.values(m.replay.tracks)) {
		track.viewer.seq = 1;
		track.lines.push({ t: 0, msg: structuredClone({ ...snapshotFor(m, track.viewer), seq: 1 }) as FeedMessage });
	}
}

/** The replay file at one tier (docs/platform.md, section 8). */
export function replayFile(m: MockMatch, tier: 'public' | 'admin'): string | null {
	const track = m.replay?.tracks[tier];
	if (!track || !track.lines.length) return null;
	const header = { match_id: m.id, game: m.game, tier, duration_ms: track.lines.at(-1)!.t, messages: track.lines.length };
	return [header, ...track.lines].map((line) => JSON.stringify(line)).join('\n') + '\n';
}

export function broadcastTick(m: MockMatch, tick: Omit<Extract<FeedMessage, { type: 'tick' }>, 'type' | 'seq'>): void {
	deliver(m, () => ({ type: 'tick', ...tick }));
}

listeners.match = (m) => deliver(m, (v) => ({ type: 'match', match: matchFor(m, v) }));
listeners.snapshot = (m) => deliver(m, (v) => snapshotFor(m, v));
listeners.event = (m, event) => deliver(m, (v) => ({ type: 'event', event: eventFor(event, v) }));
listeners.doc = (m: MockMatch, change: DocChange) => {
	const d = m.doc;
	if (!d) return;
	deliver(m, (v) => {
		const key = viewerKey(v);
		const message: Omit<DocMessage, 'seq'> = { type: 'doc', stage: d.stage, clock_ms: d.clock_ms };
		if (change.public) message.public = structuredClone(d.public);
		if (key && change.mine.has(key)) message.mine = structuredClone(d.mine.get(key) ?? null);
		if (v.tier === 'admin' && change.admin) message.admin = structuredClone(d.admin);
		if (Object.keys(change.append).length) message.append = structuredClone(change.append);
		const events = docEventsFor(change.events, v);
		if (events.length) message.events = events;
		return message as Unnumbered;
	});
};

export const feedHandlers = {
	open(ws: FeedSocket) {
		let set = hubs.get(ws.data.matchId);
		if (!set) hubs.set(ws.data.matchId, (set = new Set()));
		set.add(ws);
	},
	message(ws: FeedSocket, raw: string | Buffer) {
		if (ws.data.ready) return;
		const refuse = (code: 'bad_request' | 'not_found' | 'unauthorized', message: string) => {
			ws.send(JSON.stringify({ type: 'error', code, message } satisfies FeedMessage));
			ws.close(1008);
		};
		let hello: FeedHello;
		try {
			hello = JSON.parse(String(raw));
			if (hello?.type !== 'hello') throw new Error('not a hello');
		} catch {
			return refuse('bad_request', 'The first message must be a hello.');
		}
		let m: MockMatch;
		try {
			m = getMatch(ws.data.matchId);
		} catch (error) {
			return refuse('not_found', error instanceof MockError ? error.message : 'No such match.');
		}
		const token = hello.token ?? null;
		if (token && adminKey && token === adminKey) {
			ws.data.tier = 'admin';
		} else if (token) {
			const seat = findByToken(token);
			const spectator = seat ? null : findSpectator(token);
			if (seat && seat.m === m) {
				ws.data.tier = 'seat';
				ws.data.seatId = seat.seatId;
			} else if (spectator && spectator.m === m) {
				ws.data.tier = 'spectator';
				ws.data.spectatorId = spectator.spectator.id;
			} else {
				return refuse('unauthorized', 'That token does not belong to this match.');
			}
		} else if (hello.as === 'admin' && adminKey == null) {
			ws.data.tier = 'admin';
		} else {
			ws.data.tier = 'public';
		}
		if (m.phase === 'draft' && ws.data.tier !== 'admin') return refuse('not_found', 'No such match.');
		ws.data.ready = true;
		ws.data.seq += 1;
		ws.send(JSON.stringify({ ...snapshotFor(m, ws.data), seq: ws.data.seq }));
	},
	close(ws: FeedSocket) {
		hubs.get(ws.data.matchId)?.delete(ws);
	}
};
