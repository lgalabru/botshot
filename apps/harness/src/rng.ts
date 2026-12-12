// A small seeded random generator, so a run with the same seed makes the same choices
// (personas, crowd timing, crowd actions). Not for anything secret.

export interface Rng {
	/** A float in [0, 1). */
	next(): number;
	int(min: number, maxInclusive: number): number;
	pick<T>(items: readonly T[]): T;
	shuffle<T>(items: readonly T[]): T[];
	/** A child generator whose stream depends only on this one's seed and the label. */
	fork(label: string): Rng;
	readonly seed: number;
}

export function hashSeed(text: string): number {
	// FNV-1a: stable across runs and platforms.
	let h = 0x811c9dc5;
	for (let i = 0; i < text.length; i++) {
		h ^= text.charCodeAt(i);
		h = Math.imul(h, 0x01000193);
	}
	return h >>> 0;
}

export function rng(seed: number): Rng {
	let state = seed >>> 0;
	const next = () => {
		// mulberry32
		state = (state + 0x6d2b79f5) >>> 0;
		let t = state;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
	const self: Rng = {
		seed,
		next,
		int: (min, max) => min + Math.floor(next() * (max - min + 1)),
		pick: (items) => {
			if (items.length === 0) throw new Error('pick from an empty list');
			return items[Math.floor(next() * items.length)]!;
		},
		shuffle: (items) => {
			const out = [...items];
			for (let i = out.length - 1; i > 0; i--) {
				const j = Math.floor(next() * (i + 1));
				[out[i], out[j]] = [out[j]!, out[i]!];
			}
			return out;
		},
		fork: (label) => rng(hashSeed(`${seed}:${label}`))
	};
	return self;
}
