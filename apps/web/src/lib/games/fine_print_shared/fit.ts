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

/** A Svelte action: fits now, again when `key` changes and whenever the box resizes. */
export function fit(node: HTMLElement, options: FitOptions) {
	let opts = options;
	const run = () => fitNow(node, opts);
	run();
	const ro = new ResizeObserver(run);
	if (node.parentElement) ro.observe(node.parentElement);
	return {
		update(next: FitOptions) {
			opts = next;
			run();
		},
		destroy() {
			ro.disconnect();
		}
	};
}
