// Formatting for numbers, times and identifiers shown on screen. Every function here is pure so
// the same value always reads the same way on every screen.

const MINUS = '−';

function signed(text: string, value: number): string {
	if (value > 0) return `+${text}`;
	if (value < 0) return `${MINUS}${text}`;
	return text;
}

/** A return given as a fraction: 0.0123 -> "+1.23%". */
export function pct(fraction: number | null | undefined, digits = 2): string {
	if (fraction == null || !Number.isFinite(fraction)) return '—';
	const rounded = Number((Math.abs(fraction) * 100).toFixed(digits));
	if (rounded === 0) return `${(0).toFixed(digits)}%`;
	return signed(`${rounded.toFixed(digits)}%`, fraction);
}

/** A spread given as a fraction, which is never signed: 0.004 -> "0.40 pts". */
export function spread(fraction: number | null | undefined): string {
	if (fraction == null || !Number.isFinite(fraction)) return '—';
	return `${(Math.abs(fraction) * 100).toFixed(2)} pts`;
}

const usdFormat = new Intl.NumberFormat('en-US', {
	style: 'currency',
	currency: 'USD',
	minimumFractionDigits: 2,
	maximumFractionDigits: 2
});

/** Dollars: 10234.5 -> "$10,234.50". */
export function usd(value: number | null | undefined): string {
	if (value == null || !Number.isFinite(value)) return '—';
	const text = usdFormat.format(Math.abs(value));
	return value < 0 ? `${MINUS}${text}` : text;
}

/** A change in dollars, always signed: -12 -> "−$12.00". */
export function usdDelta(value: number | null | undefined): string {
	if (value == null || !Number.isFinite(value)) return '—';
	return signed(usdFormat.format(Math.abs(value)), value);
}

/** A price with enough digits for the instrument: 142.1234 -> "142.12", 0.5 -> "0.5000". */
export function price(value: number | null | undefined): string {
	if (value == null || !Number.isFinite(value)) return '—';
	const digits = Math.abs(value) >= 100 ? 2 : Math.abs(value) >= 1 ? 3 : 4;
	return value.toFixed(digits);
}

/** A plain number with thousands separators. */
export function num(value: number | null | undefined, digits = 0): string {
	if (value == null || !Number.isFinite(value)) return '—';
	return value.toLocaleString('en-US', {
		minimumFractionDigits: digits,
		maximumFractionDigits: digits
	});
}

/** A size in bytes, exact under 10 KB so caps read precisely: 700 -> "700 B". */
export function bytes(n: number): string {
	if (n < 10_000) return `${num(n)} B`;
	if (n < 10_000_000) return `${(n / 1024).toFixed(1)} KB`;
	return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** The start of a hex digest, enough to tell two apart on screen. */
export function shortHash(hash: string | null | undefined, length = 12): string {
	if (!hash) return '—';
	return hash.length <= length ? hash : `${hash.slice(0, length)}…`;
}

/** Seconds as "m:ss", or "h:mm:ss" past an hour. Negative values count as zero. */
export function clock(totalSeconds: number): string {
	const s = Math.max(0, Math.floor(totalSeconds));
	const h = Math.floor(s / 3600);
	const m = Math.floor((s % 3600) / 60);
	const sec = String(s % 60).padStart(2, '0');
	return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
}

/** How long ago an instant was, in short words: "just now", "4 min ago", "3 h ago", or a date. */
export function ago(iso: string, now: number = Date.now()): string {
	const then = Date.parse(iso);
	if (Number.isNaN(then)) return '—';
	const seconds = Math.round((now - then) / 1000);
	if (seconds < 45) return 'just now';
	const minutes = Math.round(seconds / 60);
	if (minutes < 60) return `${minutes} min ago`;
	const hours = Math.round(minutes / 60);
	if (hours < 24) return `${hours} h ago`;
	return new Date(then).toISOString().slice(0, 10);
}

/** A time of day in the viewer's zone, to the second: "14:03:27". */
export function timeOfDay(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return '—';
	return date.toLocaleTimeString('en-GB', { hour12: false });
}

/** An ordinal rank: 1 -> "1st". Null ranks (unranked seats) read as a dash. */
export function ordinal(rank: number | null | undefined): string {
	if (rank == null) return '—';
	const mod100 = rank % 100;
	if (mod100 >= 11 && mod100 <= 13) return `${rank}th`;
	switch (rank % 10) {
		case 1:
			return `${rank}st`;
		case 2:
			return `${rank}nd`;
		case 3:
			return `${rank}rd`;
		default:
			return `${rank}th`;
	}
}

/** A signed position in base units: 0.6 -> "long 0.600", -2 -> "short 2.000", 0 -> "flat". */
export function position(value: number): string {
	if (!Number.isFinite(value) || Math.abs(value) < 1e-9) return 'flat';
	return `${value > 0 ? 'long' : 'short'} ${Math.abs(value).toFixed(3)}`;
}
