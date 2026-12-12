// The wire types the harness uses. Everything that already exists is imported from the web
// app's single definition (apps/web/src/lib/api/types.ts). The module-game additions from
// docs/platform.md (sections 3 to 8) are being added to that file while this harness is built;
// until they land, the few fields the harness reads are declared here, loosely, and named
// `Pending*` so they are easy to find and replace with imports.

export type {
	AdminAction,
	Catalog,
	CreateMatchRequest,
	EntryRequest,
	FeedMessage,
	GameInfo,
	JoinResponse,
	LiveEvent,
	MatchAdminView,
	MatchView,
	Me,
	Phase,
	SettingValue,
	Settings,
	StageResult,
	Standing,
	Status
} from '../../web/src/lib/api/types.ts';

import type { FeedMessage, GameInfo, MatchAdminView, MatchView, Settings } from '../../web/src/lib/api/types.ts';

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

/** Section 2: the module-game fields of `GameInfo`. All optional, since an older server sends none. */
export interface PendingGameInfoExtras {
	engine?: 'arena' | 'module';
	number?: number;
	tagline?: string;
	seats?: { min: number; max: number };
	entry?: {
		text: { label: string; help: string; max_bytes: number; placeholder: string } | null;
		options: unknown[];
		files: { slot: string; required: boolean; max_bytes: number }[];
		rewrite_between_stages: boolean;
		public: boolean;
	} | null;
	crowd?: { summary: string; start_balance: number | null } | null;
	house?: { id: string; label: string; description: string }[];
}
export type AnyGameInfo = Omit<GameInfo, 'id'> & { id: string } & PendingGameInfoExtras;

/** Section 6. */
export interface PendingDoc {
	stage: number;
	clock_ms: number;
	public: Json;
	mine: Json | null;
	admin: Json | null;
	series: Record<string, Json[]>;
	events: PendingDocEvent[];
}
export interface PendingDocEvent {
	id: number;
	at_ms: number;
	kind: string;
	text: string;
	seat_id: string | null;
	data: Json | null;
	private: boolean;
}
export interface PendingDocMessage {
	type: 'doc';
	seq: number;
	stage: number;
	clock_ms: number;
	public?: Json;
	mine?: Json;
	admin?: Json;
	append?: Record<string, Json[]>;
	events?: PendingDocEvent[];
}

/** Section 7. */
export interface PendingModuleStageResult {
	stage: number;
	label: string;
	ended_at: string;
	voided: boolean;
	rows: { seat_id: string; rank: number | null; score: number; headline: string; eliminated: boolean; detail: Json }[];
	summary: Json;
}

/** Section 8. */
export interface PendingMediaInfo {
	name: string;
	bytes: number;
	content_type: string;
	uploaded_at: string;
}
export interface PendingReplayHeader {
	match_id: string;
	game: string;
	tier: string;
	duration_ms: number;
	messages: number;
}

/** What a match looks like to the harness: today's view plus the optional module-game fields. */
export type AnyMatchView = Omit<MatchView, 'game'> & {
	game: string;
	module_results?: PendingModuleStageResult[];
	has_replay?: boolean;
	media?: PendingMediaInfo[];
	tags?: string[];
};
export type AnyMatchAdminView = Omit<MatchAdminView, 'game'> & AnyMatchView;

/** Any feed message: today's, the module games' `doc`, and a snapshot that may carry a doc. */
export type AnyFeedMessage =
	| FeedMessage
	| PendingDocMessage
	| { type: 'snapshot'; seq: number; tier: string; seat_id: string | null; spectator_id?: string | null; match: AnyMatchView; live: unknown; doc?: PendingDoc | null };

/** Section 4. */
export interface PendingCrowdJoin {
	match_id: string;
	spectator_id: string;
	token: string;
	name: string;
}

export type AnySettings = Settings;
