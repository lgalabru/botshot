// The Desk's entry in the registry: its own live view (the broadcast, a seat's console and the
// organizer's panel), lobby, entry form and results with the bracket (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const theDesk: GameUi = {
	id: 'the_desk',
	accent: '#3fa7d6',
	Live,
	Results,
	Lobby,
	Entry
};

export default theDesk;
