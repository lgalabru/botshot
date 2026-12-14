// The web seam (docs/platform.md, section 12): what a game's folder of components is handed.
// Kept apart from registry.ts so it can be imported without loading any component.

import type { Component } from 'svelte';
import type {
	Doc,
	FeedTier,
	GameAction,
	GameId,
	GameInfo,
	Json,
	MatchView,
	ModuleEntry,
	ModuleEntryRequest
} from '../api/types.ts';
import type { FeedState } from '../feed/reducer.ts';
import type { Upload } from './act.ts';

/** Who is looking. */
export interface Viewer {
	tier: FeedTier;
	seat_id: string | null;
	spectator_id: string | null;
}

export interface LiveProps {
	match: MatchView;
	doc: Doc;
	viewer: Viewer;
	/** Sends an action as the viewer. Never rejects: a refusal is shown as a toast and resolves
	 *  to null; with `onError` the words go there instead of the toast. Disabled (resolves to
	 *  null at once) while `replay` is true. */
	act: (action: GameAction, options?: { onError?: (text: string) => void }) => Promise<Json>;
	/** Sends a file to a live slot as the viewer (a seat, or an organizer naming the seat). Absent
	 *  where nobody can upload; refuses during a replay. */
	upload?: Upload;
	/** True while a replay is playing: draw no action controls. */
	replay: boolean;
	// --- Beyond the contract's minimum, for convenience ---
	/** The whole feed state: arena games draw from `feed.live`. */
	feed: FeedState;
	/** A seat's name by id (or the id when unknown). */
	seatName: (seatId: string | null) => string;
	/** How fast show time runs against wall time: a replay's speed, else 1. Countdowns use it. */
	rate: number;
	/** True in the 1600×900 broadcast view: no chrome, no controls. */
	broadcast: boolean;
}

export interface EntryProps {
	match: MatchView;
	game: GameInfo;
	/** The seat's latest entry, or null. */
	entry: ModuleEntry | null;
	/** Whether the entry can be changed right now. */
	open: boolean;
	/** Who is writing: the seat itself, or an organizer on its behalf. */
	author: 'seat' | 'organizer';
	save: (body: ModuleEntryRequest) => Promise<void>;
	upload: (slot: string, file: File) => Promise<void>;
	remove: (slot: string) => Promise<void>;
}

export interface ResultsProps {
	match: MatchView;
	mySeatId?: string | null;
	/** Organizers: downloads the match record. */
	download?: (() => Promise<void>) | null;
}

export interface LobbyProps {
	match: MatchView;
	game: GameInfo | null;
	viewer: Viewer;
}

export interface GameUi {
	id: GameId;
	/** A CSS colour for the game's cards and headings. */
	accent: string;
	/** The stage, drawn from the doc. */
	Live: Component<LiveProps>;
	/** Replaces the generic entry form. */
	Entry?: Component<EntryProps>;
	/** Replaces the generic results table. */
	Results?: Component<ResultsProps>;
	/** What a spectator sees before the first stage. */
	Lobby?: Component<LobbyProps>;
}
