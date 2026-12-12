// Table Stakes' entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const tableStakes: GameUi = {
	id: 'table_stakes',
	accent: '#2fa36b',
	Live,
	Results,
	Lobby,
	Entry
};

export default tableStakes;
