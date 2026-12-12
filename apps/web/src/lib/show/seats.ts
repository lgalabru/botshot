// A stable identity for every seat: a colour slot and a generated glyph, both derived from the
// seat id alone, so every component (board, chat, charts, badges) agrees without being handed a
// list of seats. Colours come from twelve slots (`--seat-0` … `--seat-11` in app.css, tuned for
// each theme); since twelve hues cannot all be told apart by everyone, the glyph is a second,
// shape-based signal and names are always shown beside them.

export const SEAT_SLOTS = 12;

/** FNV-1a, 32-bit: small, fast and stable across platforms. */
export function hash32(text: string): number {
	let h = 0x811c9dc5;
	for (let i = 0; i < text.length; i++) {
		h ^= text.charCodeAt(i);
		h = Math.imul(h, 0x01000193);
	}
	return h >>> 0;
}

/** Mixes the bits again so the glyph does not track the colour. */
function mix(h: number): number {
	h ^= h >>> 16;
	h = Math.imul(h, 0x7feb352d);
	h ^= h >>> 15;
	h = Math.imul(h, 0x846ca68b);
	h ^= h >>> 16;
	return h >>> 0;
}

/** Slots handed out for the match on screen, so its seats never share a colour. */
let assigned = new Map<string, number>();

/** The seat's colour slot, 0 to 11: the one `assignSeats` gave it, else straight from the hash. */
export function seatSlot(seatId: string): number {
	return assigned.get(seatId) ?? hash32(seatId) % SEAT_SLOTS;
}

/** Gives every seat of a match its own slot: each seat, in id order, takes its hashed slot or the
 *  next free one. The result depends only on the set of ids, so every screen showing the same
 *  roster agrees, and a seat keeps its colour for the whole match (the roster is fixed at lock).
 *  More than twelve seats: hashed slots, repeats allowed. */
export function assignSeats(seatIds: readonly string[]): void {
	const ids = [...new Set(seatIds)].sort();
	const next = new Map<string, number>();
	if (ids.length <= SEAT_SLOTS) {
		const taken = new Set<number>();
		for (const id of ids) {
			let slot = hash32(id) % SEAT_SLOTS;
			while (taken.has(slot)) slot = (slot + 1) % SEAT_SLOTS;
			taken.add(slot);
			next.set(id, slot);
		}
	}
	assigned = next;
}

/** The seat's colour as a CSS value that follows the theme. */
export function seatColor(seatId: string | null | undefined): string {
	return seatId ? `var(--seat-${seatSlot(seatId)})` : 'var(--text-3)';
}

/** A 5×5 grid, mirrored left to right (15 free cells), with at least five cells on so no glyph
 *  is blank. Row-major booleans. */
export function seatGlyph(seatId: string): boolean[] {
	let bits = mix(hash32(seatId));
	let cells: boolean[] = [];
	for (let attempt = 0; attempt < 4; attempt++) {
		cells = [];
		for (let row = 0; row < 5; row++) {
			const left = [0, 1, 2].map((col) => ((bits >>> (row * 3 + col)) & 1) === 1);
			cells.push(left[0], left[1], left[2], left[1], left[0]);
		}
		if (cells.filter(Boolean).length >= 5) break;
		bits = mix(bits + 1);
	}
	return cells;
}

/** Up to two letters for a name: "Red Kestrel" → "RK", "kestrel" → "KE". */
export function initials(name: string): string {
	const words = name.trim().split(/[\s_-]+/).filter(Boolean);
	if (!words.length) return '?';
	if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
	return (words[0][0] + words[1][0]).toUpperCase();
}

/** Reads a seat's colour as a concrete value, for canvas and uPlot. */
export function resolveSeatColor(el: Element, seatId: string): string {
	return getComputedStyle(el).getPropertyValue(`--seat-${seatSlot(seatId)}`).trim() || '#888';
}
