// A line-by-line difference between two prompts, for showing what a seat changed between heats.

export type DiffLine = { op: 'same' | 'added' | 'removed'; text: string };

/** Longest-common-subsequence diff over lines. Prompts are a few hundred bytes, so the
 *  quadratic table is small. */
export function diffLines(before: string, after: string): DiffLine[] {
	const a = before === '' ? [] : before.split('\n');
	const b = after === '' ? [] : after.split('\n');
	const rows = a.length + 1;
	const cols = b.length + 1;
	const table = new Uint32Array(rows * cols);
	for (let i = a.length - 1; i >= 0; i--) {
		for (let j = b.length - 1; j >= 0; j--) {
			table[i * cols + j] =
				a[i] === b[j]
					? table[(i + 1) * cols + j + 1] + 1
					: Math.max(table[(i + 1) * cols + j], table[i * cols + j + 1]);
		}
	}
	const out: DiffLine[] = [];
	let i = 0;
	let j = 0;
	while (i < a.length && j < b.length) {
		if (a[i] === b[j]) {
			out.push({ op: 'same', text: a[i] });
			i++;
			j++;
		} else if (table[(i + 1) * cols + j] >= table[i * cols + j + 1]) {
			out.push({ op: 'removed', text: a[i++] });
		} else {
			out.push({ op: 'added', text: b[j++] });
		}
	}
	while (i < a.length) out.push({ op: 'removed', text: a[i++] });
	while (j < b.length) out.push({ op: 'added', text: b[j++] });
	return out;
}

/** True when the diff has any change in it. */
export function hasChanges(lines: DiffLine[]): boolean {
	return lines.some((line) => line.op !== 'same');
}
