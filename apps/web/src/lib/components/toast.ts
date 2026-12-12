// Small, self-dismissing messages: what an action's failure looks like, so a refused action never
// becomes an unhandled rejection or a silent no-op. Plain TypeScript (no runes) so code outside
// components, and its tests, can raise one; `Toasts.svelte` listens and draws them.

export interface Toast {
	id: number;
	text: string;
	tone: 'bad' | 'good' | 'info';
}

let list: Toast[] = [];
let next = 1;
const listeners = new Set<(toasts: Toast[]) => void>();

function emit() {
	for (const l of listeners) l(list);
}

export function toast(text: string, tone: Toast['tone'] = 'bad', ms = 4200): void {
	const id = next++;
	list = [...list, { id, text, tone }].slice(-4);
	emit();
	setTimeout(() => dismiss(id), ms);
}

export function dismiss(id: number): void {
	const before = list.length;
	list = list.filter((t) => t.id !== id);
	if (list.length !== before) emit();
}

export function onToasts(listener: (toasts: Toast[]) => void): () => void {
	listeners.add(listener);
	listener(list);
	return () => listeners.delete(listener);
}
