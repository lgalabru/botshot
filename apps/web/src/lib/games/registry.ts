// The game registry (docs/platform.md, section 12). Each game's folder, `src/lib/games/<id>/`,
// exports a `GameUi`; it is listed here once. Pages ask `uiFor(game)` and get the game's own
// components where it has them and the generic ones everywhere else, so a game with no folder
// at all is still playable and watchable.

import type { GameId } from '../api/types.ts';
import ArenaLive from './arena/ArenaLive.svelte';
import ArenaResults from './arena/ArenaResults.svelte';
import burnRate from './burn_rate/index.ts';
import earningsCall from './earnings_call/index.ts';
import finePrint from './fine_print_shared/index.ts';
import GenericEntry from './generic/GenericEntry.svelte';
import GenericLive from './generic/GenericLive.svelte';
import GenericLobby from './generic/GenericLobby.svelte';
import GenericResults from './generic/GenericResults.svelte';
import lastCall from './last_call/index.ts';
import { gameMeta } from './meta.ts';
import paperTrail from './paper_trail/index.ts';
import pickOff from './pick_off/index.ts';
import { resolveUi, type Parts, type Resolved } from './resolve.ts';
import sandbox from './sandbox/index.ts';
import secretIngredient from './secret_ingredient/index.ts';
import stopHuntFull from './stop_hunt_full/index.ts';
import tableStakes from './table_stakes/index.ts';
import theDesk from './the_desk/index.ts';
import thePit from './the_pit/index.ts';
import theSqueeze from './the_squeeze/index.ts';
import type { GameUi } from './types.ts';

export type { EntryProps, GameUi, LiveProps, LobbyProps, ResultsProps, Viewer } from './types.ts';

export const REGISTRY: Partial<Record<GameId, GameUi>> = {
	fine_print: { id: 'fine_print', accent: '#4fb3a0', Live: ArenaLive, Results: ArenaResults },
	fine_print_shared: finePrint,
	stop_hunt: { id: 'stop_hunt', accent: '#e5484d', Live: ArenaLive, Results: ArenaResults },
	stop_hunt_full: stopHuntFull,
	sandbox,
	burn_rate: burnRate,
	earnings_call: earningsCall,
	last_call: lastCall,
	paper_trail: paperTrail,
	pick_off: pickOff,
	table_stakes: tableStakes,
	the_desk: theDesk,
	the_pit: thePit,
	the_squeeze: theSqueeze,
	secret_ingredient: secretIngredient
};

type AnyComponent = GameUi['Live'] | NonNullable<GameUi['Entry']> | NonNullable<GameUi['Results']> | NonNullable<GameUi['Lobby']>;

const GENERIC = { Live: GenericLive, Entry: GenericEntry, Results: GenericResults, Lobby: GenericLobby };

export interface ResolvedUi {
	Live: GameUi['Live'];
	Entry: NonNullable<GameUi['Entry']>;
	Results: NonNullable<GameUi['Results']>;
	Lobby: NonNullable<GameUi['Lobby']>;
	accent: string;
	custom: Resolved<AnyComponent>['custom'];
}

export function uiFor(id: GameId | string): ResolvedUi {
	const own = REGISTRY[id as GameId];
	return resolveUi<AnyComponent>(own, GENERIC as Parts<AnyComponent>, gameMeta(id)?.accent ?? 'var(--accent)') as ResolvedUi;
}
