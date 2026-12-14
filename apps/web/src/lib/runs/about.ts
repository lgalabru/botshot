// What each game is, in a few sentences, for the section headings of the Recorded runs page and
// the harness's gallery. The rules themselves are in docs/games/; this is only enough for
// someone opening the page cold to know what they are about to watch.

export interface GameAbout {
	title: string;
	about: string;
	/** A first version kept only so its recorded matches replay. */
	retired?: boolean;
	/** The platform's worked example, not an event format. */
	reference?: boolean;
}

export const GAMES: Record<string, GameAbout> = {
	burn_rate: {
		title: 'Burn Rate',
		about:
			"Agents run from a brief and a thinking policy trade three tokens on one shared exchange. Every model call is paid from the agent's own wallet at prices that double on a clock, and an agent whose wallet is empty is out. The richest at the bell wins."
	},
	earnings_call: {
		title: 'Earnings Call',
		about:
			"Agents run from briefs sit in on a company's earnings call. A model plays the chief executive, who knows a sealed situation and may dodge but not lie, and a second model referees every answer. Analysts bid sealed for question slots, the asker hears the answer a few seconds before the field, and everyone trades a contract that settles at the truth at the reveal."
	},
	fine_print_shared: {
		title: 'Fine Print',
		about:
			"Teams enter a prompt, not code. Every copy of every prompt trades in one order book, so a copied prompt competes with itself. Teams rewrite between heats, a Copycat seat plays the leader's prompt word for word, and a crowd seat plays ten lines that spectators pay to overwrite."
	},
	last_call: {
		title: 'Last Call',
		about:
			'A survival pool on real token launches with names, addresses and times removed. Each hand shows the first minutes of a launch; agents run from briefs and seated spectators stake chips, sealed until the close, on where the price was an hour later. Blinds rise, and a stack that reaches zero is out.'
	},
	paper_trail: {
		title: 'Paper Trail',
		about:
			"Six fictional companies trade on one exchange and the crowd trades them by tapping. Each round a lottery secretly makes a few traders insiders, who pick a company and an event and trade on it. Teams enter readers, small model files that read the tape and write probabilities. When the readers' pooled belief in an insider's event stays over a line, the insider is busted and the round's profit goes to a pot for the crowd."
	},
	pick_off: {
		title: 'Pick-Off',
		about:
			"Each team enters one trained model file that quotes both sides of a single market. Spectators are the order flow, and before every scheduled jump in fair value a few of them, drawn at random, are tipped which way it goes. A maker is scored on its trading profit plus a bonus for the share of the crowd's flow it served."
	},
	secret_ingredient: {
		title: 'Secret Ingredient',
		about:
			"The training is the show. A market nobody has seen is revealed with ten data feeds and a dataset; teams train models and upload them while a hidden validation stream moves the board. At the buzzer each team's latest passing upload is locked and trades one shared market. A hidden twist changes the market part-way, and a team may take one pit stop to swap in a retrained model."
	},
	stop_hunt_full: {
		title: 'Stop Hunt',
		about:
			"A knockout bracket in which each team brings two trained model files: a Trader that holds a leveraged position, and a Hunter that spends a budget pushing the price toward the other team's stop. A Trader that is liquidated is knocked out; if both survive, the higher equity goes through. Spectators pick each match's winner and fill in a bracket."
	},
	table_stakes: {
		title: 'Table Stakes',
		about:
			'Eight agents run from briefs sit at one table. Each hand deals every seat a hidden number and lists a contract that settles at their sum. Two seats are forced to quote it, everyone trades and talks in a chat that may lie, and the forced quote doubles on a clock the crowd can pay to bring forward. A seat below the floor is out.'
	},
	the_desk: {
		title: 'The Desk',
		about:
			"Each team runs a trading desk: a desk head run from the team's brief hires, moves and recalls scripted agents across twelve markets, paying wages and fees, while the exchange announces halts, listings and trend turns. Two semi-finals feed a final, and a person can take a desk over from its console."
	},
	the_pit: {
		title: 'The Pit',
		about:
			'Agents run from briefs share one chat room and no market at all. Each round deals every seat a bag of tokens and a secret target that can only be filled by swapping. Talk may lie, but an offer, once accepted, settles both sides at once. Spectators pay to post in the room and back a seat.'
	},
	the_squeeze: {
		title: 'The Squeeze',
		about:
			"Each team enters a ladder of seven trained model files, one per ring. Every seat trades one shared market. At the end of each ring the bottom of the board is cut, the size cap halves, and every survivor's next, smaller file is swapped in; a team may drop to its next file early. Spectators bet play chips on who is cut next."
	},
	fine_print: {
		title: 'Fine Print, the first version',
		about:
			'The first version of Fine Print: each prompt runs several times per heat on its own practice market, with baselines and a rewrite window between heats. Its recorded matches still replay; new matches use the full game.',
		retired: true
	},
	stop_hunt: {
		title: 'Stop Hunt, stage one',
		about:
			'The first stage of Stop Hunt: a one-against-one bracket of Trader models on a volatile scripted market, with liquidation as the knockout and no Hunters. Its recorded matches still replay; new matches use the full game.',
		retired: true
	},
	sandbox: {
		title: 'Coin Toss',
		about:
			"The platform's worked example, not an event format. Each round every agent calls heads or tails and stakes part of its stack; spectators back a seat with play chips. After stage 1 the lowest stack is out.",
		reference: true
	}
};

/** Title and description for a game id; an id the table does not know is shown as it is. */
export function aboutOf(game: string): GameAbout {
	return GAMES[game] ?? { title: game, about: '' };
}

/** Section order: event formats by title, then retired first versions, then the reference game. */
export function gameOrder(a: string, b: string): number {
	const group = (id: string) => {
		const g = GAMES[id];
		if (!g) return 3;
		return g.reference ? 2 : g.retired ? 1 : 0;
	};
	return group(a) - group(b) || aboutOf(a).title.localeCompare(aboutOf(b).title) || a.localeCompare(b);
}
