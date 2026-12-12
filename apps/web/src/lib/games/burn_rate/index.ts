// Burn Rate's entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const burnRate: GameUi = {
	id: 'burn_rate',
	accent: '#f07c2a',
	Live,
	Results,
	Lobby,
	Entry
};

export default burnRate;
