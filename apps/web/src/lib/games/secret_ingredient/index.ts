// Secret Ingredient's entry in the registry: its own live view, lobby, entry form and results
// (see ../registry.ts).

import type { GameUi } from '../types.ts';
import Entry from './Entry.svelte';
import Live from './Live.svelte';
import Lobby from './Lobby.svelte';
import Results from './Results.svelte';

const secretIngredient: GameUi = {
	id: 'secret_ingredient',
	accent: '#8e6ce6',
	Live,
	Results,
	Lobby,
	Entry
};

export default secretIngredient;
