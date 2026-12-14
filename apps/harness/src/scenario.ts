// The interface each game's scenario implements (apps/harness/src/games/<game_id>.ts). A scenario
// says how to set up a match of its game and what to check; the runner (run.ts) does the rest:
// the server, the match lifecycle, feeds, the crowd, puppets, recording, common checks, artefacts.

import type { Api } from './api.ts';
import type { CrowdStats } from './crowd.ts';
import type { Catalog, Doc, FeedMessage, GameInfo, Json, MatchAdminView, MatchView, Settings } from './contract.ts';
import type { Feed } from './feed.ts';
import type { Llm } from './llm.ts';
import type { Log } from './log.ts';
import type { Persona } from './personas.ts';
import type { Rng } from './rng.ts';

export interface RunOptions {
	game: string;
	preset: string;
	/** The trading model a game's settings should use, when it has one. */
	model: string | null;
	seats: number | null;
	crowd: number | null;
	video: boolean;
	pov: 'seat' | 'admin' | null;
	/** Every still also of the spectator page at phone width. */
	phone?: boolean;
	seed: number;
	writerModel: string;
}

/** A seat the harness controls. */
export interface SimSeat {
	seat_id: string;
	name: string;
	/** Null for a seat the organizer added (house seats have no token). */
	token: string | null;
	persona: Persona | null;
	how: 'joined' | 'house';
	/** The entry text per stage, as submitted, for the summary. */
	entries: { stage: number; summary: string; text: string | null; source: string; note: string | null }[];
}

export interface Ctx {
	api: Api;
	catalog: Catalog;
	game: GameInfo;
	opts: RunOptions;
	rng: Rng;
	llm: Llm | null;
	log: Log;
	matchId: string;
	/** The run's folder, for files a scenario keeps beside the record (or works in and removes). */
	dir: string;
	/** The match settings the scenario asked for. */
	settings: Settings;
	joinCode: string | null;
	seats: SimSeat[];
	/** The public feed the runner records. */
	feed: Feed;
	/** The latest organizer view. */
	admin(): Promise<MatchAdminView>;
	/** The downloaded match record, one entry per frame; filled in before `checks` runs. */
	record: { seq: number; kind: string; visibility: string; body: Json }[];
	/** Scenario-specific numbers and notes that go into summary.json under `scenario`. */
	notes: Record<string, Json>;
	sleep(ms: number): Promise<void>;
	/** Resolves when the match reaches one of these phases; rejects after the timeout. */
	untilPhase(phases: string[], timeoutMs: number): Promise<MatchAdminView>;
	/** True once the match is finished or cancelled, or the run is stopping. */
	done(): boolean;
	/** The simulated crowd's numbers, its answer times complete once the run has stopped it. */
	crowd(): CrowdStats | null;
	/** A still of one spectator's own page at phone width (390 px), when the run records video. */
	phoneShot(name: string, spectator: { spectator_id: string; token: string; name: string }): Promise<void>;
}

/** What one spectator sees when its behaviour runs. */
export interface SpectatorView {
	spectator_id: string;
	name: string;
	match: MatchView | null;
	doc: Doc | null;
	/** The spectator's own part of the doc (its balance, its stakes). */
	mine: Json | null;
	rng: Rng;
}

export type ActionBody = { type: string; [k: string]: Json };

export interface CrowdBehaviour {
	/** Mean time between a spectator's turns, jittered ±50%. */
	everyMs: number;
	/** Zero or more actions to send now. */
	act(view: SpectatorView): ActionBody[];
	/** Optional: every message a spectator's feed receives, with the document after it. */
	watch?(seen: { spectator_id: string; name: string; msg: FeedMessage; doc: Doc | null }): void;
	/** Optional: how each action the crowd sent was answered (`error` holds the message). */
	settled?(outcome: { spectator_id: string; name: string; action: ActionBody; ok: boolean; result: Json; error: string | null }): void;
}

/** A live role: a seat's human or the organizer acting during stages. */
export interface Puppet {
	name: string;
	role: 'seat' | 'admin';
	/** For a seat puppet: which simulated seat, by index into ctx.seats. */
	seatIndex?: number;
	run(p: PuppetCtx): Promise<void>;
}

export interface PuppetCtx {
	ctx: Ctx;
	/** The seat this puppet plays, or null for the organizer. */
	seat: SimSeat | null;
	/** The puppet's own feed connection, at its tier. */
	feed: Feed;
	act(action: ActionBody): Promise<Json>;
}

/** Another page to take stills of beside the broadcast: a player's phone, the organizer's
 *  console. No video; a still of it is taken when `moment` names `<id>:<name>`, and once at the
 *  end as `final-<id>`. */
export interface StillView {
	id: string;
	/** The page's path on the web app, e.g. `/watch/<match>`. */
	path: string;
	viewport: { width: number; height: number };
	/** localStorage entries set before the page loads (a held spectator token, for one). */
	storage?: Record<string, string>;
	/** Signed in with the organizer key. */
	admin?: boolean;
}

/** A moment worth a still: the runner asks on every public feed message and phase change. */
export type MomentEvent =
	| { kind: 'phase'; phase: string; stage: number; match: MatchView }
	| { kind: 'feed'; msg: { type: string; [k: string]: unknown } };

export interface CheckResult {
	name: string;
	status: 'pass' | 'fail' | 'skip';
	message: string;
}

export interface Scenario {
	game: string;
	/** The harness presets this scenario knows; the first is the default. */
	presets: string[];
	defaultSeats: number;
	defaultCrowd: number;
	/** The match settings for a preset. */
	settings(opts: RunOptions, catalog: Catalog, game: GameInfo): Settings;
	/** Fills the seats and writes the first stage's entries. Registration is open. */
	setup(ctx: Ctx): Promise<void>;
	/** Runs in intermission after each stage, before the runner locks the next one. */
	between?(ctx: Ctx, finishedStage: number): Promise<void>;
	crowd?: CrowdBehaviour;
	puppets?(ctx: Ctx): Puppet[];
	/** A name for a still (or several), or null. Each name is shot once. `<view id>:<name>`
	 *  shoots one of `views` instead of the broadcast. */
	moment?(event: MomentEvent, ctx: Ctx): string | string[] | null;
	/** Optional pages to take stills of beside the broadcast, opened after `setup`. */
	views?(ctx: Ctx): StillView[];
	/** How long one stage may take before the run gives up. */
	stageTimeoutMs(settings: Settings): number;
	/** When to take the poster after the middle stage starts. */
	posterDelayMs?(settings: Settings): number;
	/** Extra checks, run after the match ends with everything the run collected. */
	checks?(ctx: Ctx, final: MatchAdminView): Promise<CheckResult[]>;
	/** A one-line headline for the gallery, from the final match. */
	headline?(final: MatchAdminView): string;
}
