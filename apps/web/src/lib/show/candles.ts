// The geometry behind `CandleChart`: where each candle, volume bar, level line and marker goes.
// Pure, so it is unit-tested; the component only draws what comes out.

export interface CandleBar {
	x: number;
	o: number;
	h: number;
	l: number;
	c: number;
	/** Volume; 0 draws no bar. */
	v: number;
}

/** A piecewise x axis: `[x0, at]` takes `share` of the width and `[at, x1]` the rest, so a short
 *  stretch that matters can be drawn wide beside a long one drawn tight. */
export interface XBreak {
	at: number;
	share: number;
}

export interface CandleFrame {
	width: number;
	height: number;
	/** Room kept free on each side for labels. */
	pad: { top: number; right: number; bottom: number; left: number };
	xDomain: [number, number];
	yDomain: [number, number];
	log: boolean;
	xBreak?: XBreak | null;
	/** The share of the plot's height under the price for volume bars (0: none). */
	volumeShare: number;
}

export interface Scales {
	x: (v: number) => number;
	y: (v: number) => number;
	/** The width one x unit takes at `v`. */
	unit: (v: number) => number;
	plot: { left: number; top: number; right: number; bottom: number; priceBottom: number };
}

export function scales(f: CandleFrame): Scales {
	const left = f.pad.left;
	const right = f.width - f.pad.right;
	const top = f.pad.top;
	const bottom = f.height - f.pad.bottom;
	const volH = (bottom - top) * f.volumeShare;
	const priceBottom = bottom - volH - (f.volumeShare > 0 ? 6 : 0);
	const [x0, x1] = f.xDomain;
	const w = Math.max(1, right - left);
	const br = f.xBreak && f.xBreak.at > x0 && f.xBreak.at < x1 ? f.xBreak : null;
	const x = (v: number) => {
		if (!br) return left + ((v - x0) / (x1 - x0 || 1)) * w;
		const split = left + w * br.share;
		return v <= br.at ? left + ((v - x0) / (br.at - x0)) * (split - left) : split + ((v - br.at) / (x1 - br.at)) * (right - split);
	};
	const unit = (v: number) => {
		if (!br) return w / (x1 - x0 || 1);
		return v < br.at ? (w * br.share) / (br.at - x0) : (w * (1 - br.share)) / (x1 - br.at);
	};
	const [lo, hi] = f.yDomain;
	const t = (v: number) => (f.log ? Math.log(Math.max(v, 1e-12)) : v);
	const tlo = t(lo);
	const thi = t(hi);
	const y = (v: number) => {
		const p = (t(v) - tlo) / (thi - tlo || 1);
		// A value off the range is pinned to its edge, never drawn outside the plot.
		return Math.min(priceBottom, Math.max(top, priceBottom - p * (priceBottom - top)));
	};
	return { x, y, unit, plot: { left, top, right, bottom, priceBottom } };
}

export interface CandleShape {
	x: number;
	/** The candle body. */
	bx: number;
	bw: number;
	by: number;
	bh: number;
	/** The wick. */
	wy1: number;
	wy2: number;
	up: boolean;
	/** Open and close so close they draw as a line. */
	flat: boolean;
	/** Below the range: drawn to the floor. */
	floored: boolean;
	/** Volume bar. */
	vy: number;
	vh: number;
}

/** Candle shapes for a series. `fill` is the share of a slot the body takes. */
export function candleShapes(bars: CandleBar[], s: Scales, maxVolume: number, fill = 0.62): CandleShape[] {
	const volTop = s.plot.priceBottom + 6;
	const volH = Math.max(0, s.plot.bottom - volTop);
	return bars.map((b) => {
		const slot = s.unit(b.x);
		const bw = Math.max(1.2, slot * fill);
		const cx = s.x(b.x) + slot / 2;
		const yo = s.y(b.o);
		const yc = s.y(b.c);
		const top = Math.min(yo, yc);
		const bh = Math.abs(yo - yc);
		const vh = maxVolume > 0 && b.v > 0 ? Math.max(1, (b.v / maxVolume) * volH) : 0;
		return {
			x: cx,
			bx: cx - bw / 2,
			bw,
			by: top,
			bh: Math.max(bh, 2),
			wy1: s.y(b.h),
			wy2: s.y(b.l),
			up: b.c >= b.o,
			flat: bh < 1.2,
			floored: b.l <= 0 || b.c <= 0,
			vy: s.plot.bottom - vh,
			vh
		};
	});
}

/** Round numbers for a log axis across `[lo, hi]`: 1, 2, 5 times powers of ten. */
export function logTicks(lo: number, hi: number, max = 6): number[] {
	if (!(lo > 0) || !(hi > lo)) return [];
	const out: number[] = [];
	for (let e = Math.floor(Math.log10(lo)); e <= Math.ceil(Math.log10(hi)); e++) {
		for (const m of [1, 2, 5]) {
			const v = m * 10 ** e;
			if (v >= lo && v <= hi) out.push(v);
		}
	}
	if (out.length <= max) return out;
	const step = Math.ceil(out.length / max);
	return out.filter((_, i) => i % step === 0);
}
