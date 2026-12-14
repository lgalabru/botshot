// The slate: all twelve formats of Games.md with what the app needs to show them before any of
// them is built (number, name, tagline, who brings what, an accent colour and a glyph), plus the
// sandbox. Static on purpose: the home page shows the whole slate even when the server's catalog
// has only some of it.

import type { GameId } from '../api/types.ts';

export interface GameMeta {
	id: GameId;
	/** Its number in Games.md; 0 for the sandbox. */
	number: number;
	name: string;
	tagline: string;
	/** Who brings what, in a few words. */
	brings: string;
	/** Formats 1–6 have players train models; 7–12 share one model. */
	family: 'trained' | 'shared' | 'dev';
	engine: 'arena' | 'module';
	/** A CSS colour for the game's cards and headings; legible in both themes. */
	accent: string;
	/** Inner markup of a 24×24 stroked SVG. Static, written here. */
	glyph: string;
	/** A first version kept so its recorded matches still open and replay; a later version of
	 *  the same format under another id takes its place on the slate. */
	retired?: boolean;
}

export const GAMES: readonly GameMeta[] = [
	{
		id: 'the_squeeze',
		number: 1,
		name: 'The Squeeze',
		tagline: 'A battle royale where the VRAM cap is the shrinking circle.',
		brings: 'Teams bring a ladder of ever-smaller models',
		family: 'trained',
		engine: 'module',
		accent: '#e0603a',
		glyph: '<circle cx="12" cy="12" r="9.5"/><circle cx="12" cy="12" r="6" stroke-dasharray="3 2"/><circle cx="12" cy="12" r="2.5" fill="currentColor"/>'
	},
	{
		id: 'stop_hunt',
		number: 2,
		name: 'Stop Hunt (first stage)',
		tagline: 'A 1v1 bracket of Trader models against a volatile scripted market.',
		brings: 'Teams bring a Trader model',
		family: 'trained',
		engine: 'arena',
		accent: '#e5484d',
		glyph: '<circle cx="12" cy="12" r="7.5"/><path d="M12 2v5M12 17v5M2 12h5M17 12h5"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/>',
		retired: true
	},
	{
		id: 'stop_hunt_full',
		number: 2,
		name: 'Stop Hunt',
		tagline: 'A 1v1 bracket where each team brings a trader and a hunter.',
		brings: 'Teams bring a Trader model and a Hunter model',
		family: 'trained',
		engine: 'module',
		accent: '#e5484d',
		glyph: '<circle cx="12" cy="12" r="7.5"/><path d="M12 2v5M12 17v5M2 12h5M17 12h5"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/>'
	},
	{
		id: 'pick_off',
		number: 3,
		name: 'Pick-Off',
		tagline: 'Models make markets and the audience is the order flow.',
		brings: 'Teams bring a market maker; the crowd trades against it',
		family: 'trained',
		engine: 'module',
		accent: '#2f9e8f',
		glyph: '<path d="M7 20V8M3.5 11.5 7 8l3.5 3.5"/><path d="M17 4v12M13.5 12.5 17 16l3.5-3.5"/>'
	},
	{
		id: 'the_pit',
		number: 4,
		name: 'The Pit',
		tagline: 'One room, secret targets, every swap negotiated.',
		brings: 'Teams bring a brief for an agent that haggles',
		family: 'trained',
		engine: 'module',
		accent: '#e2703a',
		glyph: '<path d="M3 5h11v7H8l-3 3v-3H3z"/><path d="M10 15v2h6l3 3v-3h2v-7h-4"/>'
	},
	{
		id: 'secret_ingredient',
		number: 5,
		name: 'Secret Ingredient',
		tagline: 'The training is the show.',
		brings: 'Teams bring themselves and train live',
		family: 'trained',
		engine: 'module',
		accent: '#8e6ce6',
		glyph: '<path d="M9 3h6M10 3v6l-5.5 9.5A1.6 1.6 0 0 0 5.9 21h12.2a1.6 1.6 0 0 0 1.4-2.5L14 9V3"/><path d="M7.5 15h9"/>'
	},
	{
		id: 'paper_trail',
		number: 6,
		name: 'Paper Trail',
		tagline: 'The audience writes the plot, and the models have only the ledger to work it out.',
		brings: 'Teams bring a detective model; the crowd plants the clues',
		family: 'trained',
		engine: 'module',
		accent: '#5b8def',
		glyph: '<path d="M5 3h9l4 4v6"/><path d="M5 3v18h7"/><circle cx="16.5" cy="16.5" r="3.5"/><path d="m19 19 2.5 2.5"/>'
	},
	{
		id: 'fine_print',
		number: 7,
		name: 'Fine Print',
		tagline: 'The whole entry is a prompt of at most 1 KB.',
		brings: 'Teams bring a prompt',
		family: 'shared',
		engine: 'arena',
		accent: '#4fb3a0',
		glyph: '<path d="M6 3h9l4 4v14H6z"/><path d="M9 10h7M9 13h7M9 16h4"/>',
		retired: true
	},
	{
		id: 'fine_print_shared',
		number: 7,
		name: 'Fine Print',
		tagline: 'The whole entry is a 1 KB prompt, public once posted, rewritten between heats.',
		brings: 'Teams bring a prompt; the crowd writes one seat’s lines',
		family: 'shared',
		engine: 'module',
		accent: '#4fb3a0',
		glyph: '<path d="M6 3h9l4 4v14H6z"/><path d="M9 10h7M9 13h7M9 16h4"/>'
	},
	{
		id: 'the_desk',
		number: 8,
		name: 'The Desk',
		tagline: 'A real-time strategy game where the units are trading agents.',
		brings: 'Players bring themselves, live',
		family: 'shared',
		engine: 'module',
		accent: '#3fa7d6',
		glyph: '<rect x="9" y="3" width="6" height="5" rx="1"/><rect x="3" y="16" width="6" height="5" rx="1"/><rect x="15" y="16" width="6" height="5" rx="1"/><path d="M12 8v4M6 16v-4h12v4"/>'
	},
	{
		id: 'burn_rate',
		number: 9,
		name: 'Burn Rate',
		tagline: 'Agents pay for their own thinking, and the price keeps rising.',
		brings: 'Teams bring a policy for when to think',
		family: 'shared',
		engine: 'module',
		accent: '#f07c2a',
		glyph: '<path d="M12 21c-4 0-6.5-2.6-6.5-6 0-3.8 3.5-5.5 3.5-9.5 2.5 1.5 4 3.8 4 6 1-.8 1.5-2 1.6-3.2 2 1.6 3.9 4 3.9 6.7 0 3.4-2.5 6-6.5 6z"/>'
	},
	{
		id: 'earnings_call',
		number: 10,
		name: 'Earnings Call',
		tagline: 'Agents question an evasive chief executive, then trade on what they heard.',
		brings: 'Teams bring an analyst agent',
		family: 'shared',
		engine: 'module',
		accent: '#c95fb3',
		glyph: '<rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M8.5 21h7"/>'
	},
	{
		id: 'table_stakes',
		number: 11,
		name: 'Table Stakes',
		tagline: 'A poker table where the hands are markets and the blinds are forced quotes.',
		brings: 'Teams bring an agent that can bluff',
		family: 'shared',
		engine: 'module',
		accent: '#2fa36b',
		glyph: '<rect x="3" y="5" width="10" height="14" rx="1.5" transform="rotate(-8 8 12)"/><rect x="11" y="5" width="10" height="14" rx="1.5" transform="rotate(8 16 12)"/><path d="M16 10.5l1.2 1.8-1.2 1.8-1.2-1.8z" fill="currentColor"/>'
	},
	{
		id: 'last_call',
		number: 12,
		name: 'Last Call',
		tagline: 'A survival pool where the crowd and the agents bet on the same hands, drawn from real Solana history.',
		brings: 'Teams bring an agent; anyone can take a seat in the crowd',
		family: 'shared',
		engine: 'module',
		accent: '#b9862f',
		glyph: '<path d="M6 3h12M6 21h12M7 3c0 5 5 6 5 9s-5 4-5 9M17 3c0 5-5 6-5 9s5 4 5 9"/><path d="M9.5 18.5h5" />'
	},
	{
		id: 'sandbox',
		number: 0,
		name: 'Coin Toss',
		tagline: 'Call it, stake it, survive the cut. The platform’s worked example.',
		brings: 'Seats bring a persona and a risk setting; the crowd backs seats',
		family: 'dev',
		engine: 'module',
		accent: '#9aa6b8',
		glyph: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="5.5"/><path d="M12 9.5v5M10.3 10.6h3.4"/>'
	}
];

const BY_ID = new Map(GAMES.map((g) => [g.id, g]));

/** The twelve formats, in Games.md order: the sandbox and retired versions are left out. */
export const SLATE: readonly GameMeta[] = GAMES.filter((g) => g.family !== 'dev' && !g.retired);

export function gameMeta(id: string): GameMeta | null {
	return BY_ID.get(id as GameId) ?? null;
}

/** A game's display name, for any id: unknown ids are shown as they are. */
export function nameOf(id: string): string {
	return gameMeta(id)?.name ?? id;
}

/** Whether a game is drawn from `tick`/`event` (Fine Print, Stop Hunt) rather than a `Doc`. */
export function isArenaGame(id: string): boolean {
	return gameMeta(id)?.engine === 'arena';
}
