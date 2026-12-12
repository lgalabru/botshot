// Credentials this browser keeps: the organizer key, and one seat token per match joined.
// Kept in localStorage so a reload or a second tab stays signed in. Storage can be missing or
// refuse writes (private windows, blocked site data); every access is guarded and the app then
// works for the length of the page only.

const ADMIN_KEY = 'botshot.admin_key';
const SEATS_KEY = 'botshot.seats';

export interface HeldSeat {
	match_id: string;
	seat_id: string;
	token: string;
	team_name: string;
	/** The match name when the seat was taken, for listing seats without a request each. */
	match_name: string | null;
	saved_at: string;
}

function read(key: string): string | null {
	try {
		return globalThis.localStorage?.getItem(key) ?? null;
	} catch {
		return null;
	}
}

function write(key: string, value: string | null): void {
	try {
		if (value == null) globalThis.localStorage?.removeItem(key);
		else globalThis.localStorage?.setItem(key, value);
	} catch {
		// Storage refused: the value lives only as long as the page.
	}
}

export function getAdminKey(): string | null {
	return read(ADMIN_KEY);
}

export function setAdminKey(key: string | null): void {
	write(ADMIN_KEY, key && key.trim() ? key.trim() : null);
}

export function heldSeats(): HeldSeat[] {
	const raw = read(SEATS_KEY);
	if (!raw) return [];
	try {
		const parsed = JSON.parse(raw);
		return Array.isArray(parsed)
			? parsed.filter((s): s is HeldSeat => typeof s?.match_id === 'string' && typeof s?.token === 'string')
			: [];
	} catch {
		return [];
	}
}

export function seatFor(matchId: string): HeldSeat | null {
	return heldSeats().find((s) => s.match_id === matchId) ?? null;
}

/** Keeps one seat per match: joining a match again replaces the seat held for it. */
export function saveSeat(seat: HeldSeat): void {
	const others = heldSeats().filter((s) => s.match_id !== seat.match_id);
	write(SEATS_KEY, JSON.stringify([seat, ...others]));
}

export function forgetSeat(matchId: string): void {
	write(SEATS_KEY, JSON.stringify(heldSeats().filter((s) => s.match_id !== matchId)));
}

/** Reads `#token=...` from a sign-in link. */
export function tokenFromHash(hash: string): string | null {
	const params = new URLSearchParams(hash.startsWith('#') ? hash.slice(1) : hash);
	const token = params.get('token');
	return token && token.trim() ? token.trim() : null;
}

export function signInLink(origin: string, matchId: string, token: string): string {
	return `${origin}/play/${encodeURIComponent(matchId)}#token=${encodeURIComponent(token)}`;
}

export function joinLink(origin: string, code: string): string {
	return `${origin}/join/${encodeURIComponent(code)}`;
}
