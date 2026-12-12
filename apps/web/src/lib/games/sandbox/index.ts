// Coin Toss's entry in the registry. A game's folder exports one `GameUi`: its accent and the
// components it has written. Leave out what it has not: the generic entry form, results table
// and lobby fill in (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Live from './Live.svelte';

const sandbox: GameUi = {
	id: 'sandbox',
	accent: '#9aa6b8',
	Live
};

export default sandbox;
