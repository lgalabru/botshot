// Picks a game's components, falling back to the generic ones for whatever the game has not
// written. Generic over the component type so it is tested without loading Svelte.

export interface Parts<C> {
	Live: C;
	Entry: C;
	Results: C;
	Lobby: C;
}

export interface Resolved<C> extends Parts<C> {
	accent: string;
	/** Which parts are the game's own. */
	custom: Record<keyof Parts<C>, boolean>;
}

export interface UiLike<C> {
	accent?: string;
	Live?: C;
	Entry?: C;
	Results?: C;
	Lobby?: C;
}

export function resolveUi<C>(ui: UiLike<C> | null | undefined, fallback: Parts<C>, accent: string): Resolved<C> {
	const pick = <K extends keyof Parts<C>>(k: K): C => ui?.[k] ?? fallback[k];
	return {
		Live: pick('Live'),
		Entry: pick('Entry'),
		Results: pick('Results'),
		Lobby: pick('Lobby'),
		accent: ui?.accent ?? accent,
		custom: { Live: ui?.Live != null, Entry: ui?.Entry != null, Results: ui?.Results != null, Lobby: ui?.Lobby != null }
	};
}
