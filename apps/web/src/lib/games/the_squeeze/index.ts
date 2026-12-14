// The Squeeze's entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const theSqueeze: GameUi = {
	id: 'the_squeeze',
	accent: '#ff5a52',
	Live,
	Results,
	Lobby,
	Entry
};

export default theSqueeze;
