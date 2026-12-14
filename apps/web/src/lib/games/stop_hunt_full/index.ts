// Stop Hunt's entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts). The first stage, `stop_hunt`, keeps its arena screens.

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const stopHuntFull: GameUi = {
	id: 'stop_hunt_full',
	accent: '#e5484d',
	Live,
	Results,
	Lobby,
	Entry
};

export default stopHuntFull;
