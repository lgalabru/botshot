// Pick-Off's entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const pickOff: GameUi = {
	id: 'pick_off',
	accent: '#2f9e8f',
	Live,
	Results,
	Lobby,
	Entry
};

export default pickOff;
