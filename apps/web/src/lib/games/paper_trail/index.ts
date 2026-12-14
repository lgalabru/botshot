// Paper Trail's entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const paperTrail: GameUi = {
	id: 'paper_trail',
	accent: '#8f7cff',
	Live,
	Results,
	Lobby,
	Entry
};

export default paperTrail;
