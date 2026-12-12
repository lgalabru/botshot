// Number and time words for the show kit.

/** A countdown's digits: "1:05", "0:09". */
export function countdownText(ms: number): string {
	const total = Math.max(0, Math.ceil(ms / 1000));
	const m = Math.floor(total / 60);
	const s = total % 60;
	return `${m}:${String(s).padStart(2, '0')}`;
}

/** A show-clock time: "2:07". */
export function showClock(ms: number): string {
	const total = Math.max(0, Math.floor(ms / 1000));
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	const s = total % 60;
	return h ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`;
}

/** Compact numbers: 1,240 · 12.4k · 1.2M. */
export function compact(n: number): string {
	const a = Math.abs(n);
	if (a >= 1e6) return `${(n / 1e6).toFixed(a >= 1e7 ? 0 : 1)}M`;
	if (a >= 1e5) return `${(n / 1e3).toFixed(0)}k`;
	return Math.round(n).toLocaleString('en-US');
}

/** "+120", "−45", "0": a real minus sign, so columns line up. */
export function signed(n: number, fmt: (n: number) => string = compact): string {
	if (n > 0) return `+${fmt(n)}`;
	if (n < 0) return `−${fmt(-n)}`;
	return fmt(0);
}

/** Aligns several `[x, y]` point lists on one x axis, for uPlot. Missing values are null. */
export function alignPoints(lists: [number, number][][]): (number | null)[][] {
	const xs = [...new Set(lists.flatMap((l) => l.map((p) => p[0])))].sort((a, b) => a - b);
	const index = new Map(xs.map((x, i) => [x, i]));
	const ys = lists.map((l) => {
		const col: (number | null)[] = new Array(xs.length).fill(null);
		for (const [x, y] of l) col[index.get(x)!] = y;
		return col;
	});
	return [xs, ...ys];
}

/** Reads a series of a doc as `[x, y]` pairs, skipping malformed points. */
export function xyPoints(points: unknown[] | undefined): [number, number][] {
	const out: [number, number][] = [];
	for (const p of points ?? []) {
		if (Array.isArray(p) && typeof p[0] === 'number' && typeof p[1] === 'number') out.push([p[0], p[1]]);
	}
	return out;
}
