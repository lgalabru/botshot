// How fast the mock's stage clocks run: the speed it was started with, times a match's own
// override (seeded demo runs play fast so the mock starts with finished matches to show).

import type { MockMatch } from './store.ts';

let SPEED = 1;

export function setSpeed(speed: number): void {
	SPEED = Math.max(0.1, Number.isFinite(speed) ? speed : 1);
}

export function speedOf(m: Pick<MockMatch, 'speed'> | null): number {
	return SPEED * (m?.speed ?? 1);
}
