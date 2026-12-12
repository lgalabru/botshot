// A typed client for botshot-server's HTTP API (docs/api.md, docs/platform.md sections 3 to 8),
// for use outside a browser: every call takes the base URL and the credential explicitly.

import type {
	AdminAction,
	GameInfo,
	MatchAdminView,
	MatchView,
	Catalog,
	CrowdJoinResponse,
	EntryRequest,
	Json,
	JoinResponse,
	MediaInfo,
	ModuleEntry,
	ModuleEntryRequest,
	Settings,
	Status
} from './contract.ts';

export class ApiFailure extends Error {
	constructor(
		readonly status: number,
		readonly code: string,
		message: string,
		readonly path: string
	) {
		super(`${status} ${code} on ${path}: ${message}`);
		this.name = 'ApiFailure';
	}
}

export interface CallOptions {
	method?: string;
	body?: unknown;
	raw?: Uint8Array | Blob;
	token?: string | null;
	headers?: Record<string, string>;
	timeoutMs?: number;
}

export class Api {
	/** Requests made, by outcome, for the summary. */
	readonly stats = { requests: 0, failures: 0 };

	constructor(
		readonly base: string,
		readonly adminKey: string | null
	) {}

	async send(path: string, options: CallOptions = {}): Promise<Response> {
		const headers: Record<string, string> = { Accept: 'application/json', ...options.headers };
		if (options.token) headers['X-Botshot-Token'] = options.token;
		let body: BodyInit | undefined;
		if (options.raw) {
			body = options.raw as BodyInit;
			headers['Content-Type'] ??= 'application/octet-stream';
		} else if (options.body !== undefined) {
			body = JSON.stringify(options.body);
			headers['Content-Type'] = 'application/json';
		}
		this.stats.requests++;
		const response = await fetch(this.base + path, {
			method: options.method ?? 'GET',
			headers,
			body,
			signal: AbortSignal.timeout(options.timeoutMs ?? 30_000)
		});
		if (!response.ok) {
			this.stats.failures++;
			let code = String(response.status);
			let message = response.statusText;
			const text = await response.text().catch(() => '');
			try {
				const parsed = JSON.parse(text);
				if (parsed?.error?.code) {
					code = parsed.error.code;
					message = parsed.error.message;
				}
			} catch {
				if (text) message = text.slice(0, 200);
			}
			throw new ApiFailure(response.status, code, message, path);
		}
		return response;
	}

	async json<T>(path: string, options: CallOptions = {}): Promise<T> {
		const response = await this.send(path, options);
		if (response.status === 204) return undefined as T;
		return (await response.json()) as T;
	}

	private admin<T>(path: string, options: CallOptions = {}): Promise<T> {
		return this.json<T>(path, { ...options, token: this.adminKey });
	}

	// --- Public ---
	health = async () => (await this.send('/health', { timeoutMs: 2000 })).text();
	status = () => this.json<Status>('/api/status');
	catalog = () => this.json<Catalog>('/api/catalog');
	match = (id: string) => this.json<MatchView>(`/api/matches/${enc(id)}`);
	join = (code: string, team: string) => this.json<JoinResponse>('/api/join', { method: 'POST', body: { code, team_name: team } });

	// --- A seat ---
	me = (token: string) => this.json<{ seat_id: string; match: MatchView }>('/api/me', { token });
	putMyEntry = (token: string, entry: EntryRequest | Record<string, Json>) =>
		this.json<unknown>('/api/me/entry', { method: 'PUT', token, body: entry });
	/** A module game's entry: the answer is the `ModuleEntry` with the game's check. */
	putMyModuleEntry = (token: string, entry: ModuleEntryRequest) =>
		this.json<ModuleEntry>('/api/me/entry', { method: 'PUT', token, body: entry });
	putMyEntryFile = (token: string, slot: string, filename: string, bytes: Uint8Array) =>
		this.json<ModuleEntry>(`/api/me/entry/files/${enc(slot)}?filename=${enc(filename)}`, { method: 'PUT', token, raw: bytes });

	// --- The crowd (section 4) ---
	joinCrowd = (matchId: string, name: string) =>
		this.json<CrowdJoinResponse>(`/api/matches/${enc(matchId)}/crowd`, { method: 'POST', body: { name } });

	// --- Actions (section 5): a seat, spectator or organizer token ---
	act = (matchId: string, token: string | null, action: { type: string; [k: string]: Json }) =>
		this.json<{ result: Json }>(`/api/matches/${enc(matchId)}/act`, { method: 'POST', token, body: { action } });

	// --- Organizer ---
	createMatch = (body: { name: string; game: string; settings: Settings; tags?: string[] }) =>
		this.admin<MatchAdminView>('/api/admin/matches', { method: 'POST', body });
	adminMatch = (id: string) => this.admin<MatchAdminView>(`/api/admin/matches/${enc(id)}`);
	action = (id: string, action: AdminAction) =>
		this.admin<MatchAdminView>(`/api/admin/matches/${enc(id)}/actions`, { method: 'POST', body: { action } });
	addSeat = (id: string, body: { name: string; kind: 'player' | 'house'; house_id?: string }) =>
		this.admin<MatchAdminView>(`/api/admin/matches/${enc(id)}/seats`, { method: 'POST', body });
	putSeatEntry = (id: string, seat: string, entry: EntryRequest | ModuleEntryRequest | Record<string, Json>) =>
		this.admin<unknown>(`/api/admin/matches/${enc(id)}/seats/${enc(seat)}/entry`, { method: 'PUT', body: entry });
	record = async (id: string) =>
		(await this.send(`/api/admin/matches/${enc(id)}/record`, { token: this.adminKey, headers: { Accept: 'application/x-ndjson' } })).text();

	// --- Replay and media (section 8). Each answers null when the server has no such route. ---
	replay = (id: string, tier: 'public' | 'admin') =>
		this.optional(async () =>
			(await this.send(tier === 'admin' ? `/api/admin/matches/${enc(id)}/replay` : `/api/matches/${enc(id)}/replay`, {
				token: tier === 'admin' ? this.adminKey : null,
				headers: { Accept: 'application/x-ndjson' }
			})).text()
		);
	media = (id: string) => this.optional(() => this.json<MediaInfo[]>(`/api/matches/${enc(id)}/media`));
	putMedia = (id: string, name: string, bytes: Uint8Array, contentType: string) =>
		this.optional(() =>
			this.admin<unknown>(`/api/admin/matches/${enc(id)}/media/${enc(name)}`, {
				method: 'PUT',
				raw: bytes,
				headers: { 'Content-Type': contentType },
				timeoutMs: 120_000
			})
		);

	/** Runs a call and turns "this route does not exist" into null. The baseline server answers an
	 *  unknown `/api` path with 404 or 405; anything else is a real failure. */
	private async optional<T>(call: () => Promise<T>): Promise<T | null> {
		try {
			return await call();
		} catch (error) {
			if (error instanceof ApiFailure && (error.status === 404 || error.status === 405)) return null;
			throw error;
		}
	}
}

const enc = encodeURIComponent;
