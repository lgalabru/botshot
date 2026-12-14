// Fine Print's entry in the registry: its own live view, lobby, entry form and results (see
// ../registry.ts). The first version, `fine_print`, keeps its arena screens there.

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const finePrint: GameUi = {
	id: 'fine_print_shared',
	accent: '#4fb3a0',
	Live,
	Results,
	Lobby,
	Entry
};

export default finePrint;
