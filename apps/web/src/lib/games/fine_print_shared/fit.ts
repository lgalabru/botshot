// Shrinks a block's text until it fits the box around it, so a long prompt is drawn whole
// instead of scrolled or cut. The box is the node's parent; sizes are in pixels.

export interface FitOptions {
	max: number;
	min: number;
	/** Anything that should trigger a refit when it changes (the text). */
	key?: unknown;
}

/** Sets `node`'s font size to the largest between `min` and `max` at which it fits its parent's
 *  height, and marks the parent `data-cut` when even `min` does not fit, so it can fade its foot
 *  rather than end on half a line. Returns the size chosen. */
export function fitNow(node: HTMLElement, { max, min }: FitOptions): number {
	const box = node.parentElement;
	if (!box) return max;
	const cs = getComputedStyle(box);
	const pad = parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom);
	const room = () => box.clientHeight - pad + 1;
	node.style.fontSize = `${max}px`;
	if (node.scrollHeight <= room()) {
		box.removeAttribute('data-cut');
		return max;
	}
	let lo = min;
	let hi = max;
	while (hi - lo > 0.25) {
		const mid = (lo + hi) / 2;
		node.style.fontSize = `${mid}px`;
		if (node.scrollHeight <= room()) lo = mid;
		else hi = mid;
	}
	const size = Math.floor(lo * 4) / 4;
	node.style.fontSize = `${size}px`;
	box.toggleAttribute('data-cut', node.scrollHeight > room());
	return size;
}

/** A Svelte action: fits now, again when `key` changes, and on the next frame whenever the box
 *  or the text resizes: lines can change without the key (a line going live, a note appearing),
 *  and a fit made against a box still settling must not stick. A refit that lands on the same size
 *  leaves the text's size alone, so this settles. */
export function fit(node: HTMLElement, options: FitOptions) {
	let opts = options;
	let frame = 0;
	// Under reduced motion the app gives every property a tiny transition, so a size tried here
	// would reach the text's lines only a frame later and every measure would be of the size
	// before. The components that fit text switch transitions off under `[data-fit]`.
	node.setAttribute('data-fit', '');
	const run = () => fitNow(node, opts);
	run();
	const ro = new ResizeObserver(() => {
		cancelAnimationFrame(frame);
		frame = requestAnimationFrame(run);
	});
	if (node.parentElement) ro.observe(node.parentElement);
	ro.observe(node);
	return {
		update(next: FitOptions) {
			opts = next;
			run();
		},
		destroy() {
			cancelAnimationFrame(frame);
			ro.disconnect();
		}
	};
}

