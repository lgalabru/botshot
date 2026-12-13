// Calls to botshot-server's HTTP API (docs/api.md). Every non-2xx answer becomes an
// `ApiFailure` carrying the contract's error code, so screens can tell "not signed in" from
// "not allowed in this phase" without parsing words.

import type {
	ActRequest,
	ActResponse,
	ActionRequest,
	AddSeatRequest,
	AdminAction,
	AdminSession,
	ApiError,
	Catalog,
	CreateMatchRequest,
	EntryRequest,
	ErrorCode,
	CrowdJoinResponse,
	CrowdMe,
	GameAction,
	Json,
	MediaInfo,
	ModuleEntry,
	ModuleEntryRequest,
	JoinRequest,
	JoinResponse,
	MatchAdminView,
	MatchSummary,
	MatchView,
	Me,
	Status,
	UpdateMatchRequest
} from './types.ts';

export class ApiFailure extends Error {
	readonly status: number;
	readonly code: ErrorCode | 'network';

	constructor(status: number, code: ErrorCode | 'network', message: string) {
		super(message);
		this.name = 'ApiFailure';
		this.status = status;
		this.code = code;
	}
}

const CODES: ReadonlySet<string> = new Set([
	'bad_request',
	'unauthorized',
	'forbidden',
	'not_found',
	'conflict',
	'too_large',
	'unavailable',
	'internal'
]);

function codeForStatus(status: number): ErrorCode {
	if (status === 400) return 'bad_request';
	if (status === 401) return 'unauthorized';
	if (status === 403) return 'forbidden';
	if (status === 404) return 'not_found';
	if (status === 409) return 'conflict';
	if (status === 413) return 'too_large';
	if (status === 503) return 'unavailable';
	return 'internal';
}

/** Reads an error body, falling back to the status when it is not the contract's shape (a proxy
 *  in front of the server may answer with HTML). */
async function failureFrom(response: Response): Promise<ApiFailure> {
	let code: ErrorCode = codeForStatus(response.status);
	let message = `${response.status} ${response.statusText}`.trim();
	try {
		const body = (await response.json()) as Partial<ApiError>;
		if (body.error && CODES.has(body.error.code)) {
			code = body.error.code;
			message = body.error.message;
		}
	} catch {
		// Not JSON: keep the status line.
	}
	return new ApiFailure(response.status, code, message);
}

export interface RequestOptions {
	method?: string;
	body?: unknown;
	/** A seat token or organizer key, sent as `X-Botshot-Token`. Not `Authorization`: behind a
	 *  sign-in proxy that header is the proxy's. */
	token?: string | null;
	/** A raw body (a model file) instead of JSON. */
	raw?: Blob;
	/** The raw body's type; `application/octet-stream` when absent. */
	rawType?: string;
	headers?: Record<string, string>;
	signal?: AbortSignal;
}

async function send(path: string, options: RequestOptions = {}): Promise<Response> {
	const headers: Record<string, string> = { Accept: 'application/json', ...options.headers };
	if (options.token) headers['X-Botshot-Token'] = options.token;
	let body: BodyInit | undefined;
	if (options.raw) {
		body = options.raw;
		headers['Content-Type'] = options.rawType ?? 'application/octet-stream';
	} else if (options.body !== undefined) {
		body = JSON.stringify(options.body);
		headers['Content-Type'] = 'application/json';
	}
	let response: Response;
	try {
		response = await fetch(path, { method: options.method ?? 'GET', headers, body, signal: options.signal });
	} catch (error) {
		if (error instanceof DOMException && error.name === 'AbortError') throw error;
		throw new ApiFailure(0, 'network', 'The server could not be reached.');
	}
	if (!response.ok) throw await failureFrom(response);
	return response;
}

export async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
	const response = await send(path, options);
	if (response.status === 204) return undefined as T;
	return (await response.json()) as T;
}

const enc = encodeURIComponent;

// --- Public ---

export const getStatus = (signal?: AbortSignal) => request<Status>('/api/status', { signal });
export const getCatalog = (signal?: AbortSignal) => request<Catalog>('/api/catalog', { signal });
export const listMatches = (signal?: AbortSignal) => request<MatchSummary[]>('/api/matches', { signal });
export const getMatch = (id: string, signal?: AbortSignal) =>
	request<MatchView>(`/api/matches/${enc(id)}`, { signal });
export const join = (body: JoinRequest) =>
	request<JoinResponse>('/api/join', { method: 'POST', body });

// --- Player ---

export const getMe = (token: string, signal?: AbortSignal) => request<Me>('/api/me', { token, signal });
export const putMyEntry = (token: string, entry: EntryRequest) =>
	request<Me>('/api/me/entry', { method: 'PUT', token, body: entry });
export const putMyModel = (token: string, file: File) =>
	request<Me>('/api/me/entry', { method: 'PUT', token, raw: file, headers: { 'X-Filename': file.name } });

// --- Organizer ---

const adminPath = (id: string) => `/api/admin/matches/${enc(id)}`;

export const admin = {
	session: (key: string | null, signal?: AbortSignal) =>
		request<AdminSession>('/api/admin/session', { token: key, signal }),
	list: (key: string | null, signal?: AbortSignal) =>
		request<MatchSummary[]>('/api/admin/matches', { token: key, signal }),
	create: (key: string | null, body: CreateMatchRequest) =>
		request<MatchAdminView>('/api/admin/matches', { method: 'POST', token: key, body }),
	get: (key: string | null, id: string, signal?: AbortSignal) =>
		request<MatchAdminView>(adminPath(id), { token: key, signal }),
	update: (key: string | null, id: string, body: UpdateMatchRequest) =>
		request<MatchAdminView>(adminPath(id), { method: 'PATCH', token: key, body }),
	remove: (key: string | null, id: string) =>
		request<void>(adminPath(id), { method: 'DELETE', token: key }),
	addSeat: (key: string | null, id: string, body: AddSeatRequest) =>
		request<MatchAdminView>(`${adminPath(id)}/seats`, { method: 'POST', token: key, body }),
	removeSeat: (key: string | null, id: string, seat: string) =>
		request<MatchAdminView>(`${adminPath(id)}/seats/${enc(seat)}`, { method: 'DELETE', token: key }),
	putEntry: (key: string | null, id: string, seat: string, entry: EntryRequest) =>
		request<MatchAdminView>(`${adminPath(id)}/seats/${enc(seat)}/entry`, { method: 'PUT', token: key, body: entry }),
	putModel: (key: string | null, id: string, seat: string, file: File) =>
		request<MatchAdminView>(`${adminPath(id)}/seats/${enc(seat)}/entry`, {
			method: 'PUT',
			token: key,
			raw: file,
			headers: { 'X-Filename': file.name }
		}),
	action: (key: string | null, id: string, action: AdminAction) =>
		request<MatchAdminView>(`${adminPath(id)}/actions`, {
			method: 'POST',
			token: key,
			body: { action } satisfies ActionRequest
		}),
	putModuleEntry: (key: string | null, id: string, seat: string, body: ModuleEntryRequest) =>
		request<ModuleEntry>(`${adminPath(id)}/seats/${enc(seat)}/entry`, { method: 'PUT', token: key, body }),
	putEntryFile: (key: string | null, id: string, seat: string, slot: string, file: File) =>
		request<ModuleEntry>(`${adminPath(id)}/seats/${enc(seat)}/entry/files/${enc(slot)}${fileQuery(file)}`, {
			method: 'PUT',
			token: key,
			raw: file
		}),
	removeEntryFile: (key: string | null, id: string, seat: string, slot: string) =>
		request<ModuleEntry>(`${adminPath(id)}/seats/${enc(seat)}/entry/files/${enc(slot)}`, { method: 'DELETE', token: key }),
	/** A file for a seat's live slot while a stage runs (docs/platform.md, section 5). */
	upload: (key: string | null, id: string, seat: string, slot: string, file: File) =>
		request<ActResponse>(`${adminPath(id)}/seats/${enc(seat)}/uploads/${enc(slot)}${fileQuery(file)}`, {
			method: 'PUT',
			token: key,
			raw: file
		}),
	/** The replay at the admin tier. */
	replay: async (key: string | null, id: string, signal?: AbortSignal): Promise<string> =>
		(await send(`${adminPath(id)}/replay`, { token: key, signal, headers: { Accept: 'application/x-ndjson' } })).text(),
	putMedia: (key: string | null, id: string, name: string, file: Blob, contentType?: string) =>
		request<MediaInfo>(`${adminPath(id)}/media/${enc(name)}`, {
			method: 'PUT',
			token: key,
			raw: file,
			rawType: contentType ?? (file.type || 'application/octet-stream')
		}),
	/** The match record as a file, fetched with the key so it works when a key is required. */
	record: async (key: string | null, id: string): Promise<Blob> =>
		(await send(`${adminPath(id)}/record`, { token: key, headers: { Accept: 'application/x-ndjson, application/json' } })).blob()
};

// --- Module games: entries, the crowd, actions, replay, media (docs/platform.md) ---

const fileQuery = (file: File) => `?filename=${enc(file.name)}`;

/** A seat's own module entry. */
export const myEntry = {
	put: (token: string, body: ModuleEntryRequest) =>
		request<ModuleEntry>('/api/me/entry', { method: 'PUT', token, body }),
	putFile: (token: string, slot: string, file: File) =>
		request<ModuleEntry>(`/api/me/entry/files/${enc(slot)}${fileQuery(file)}`, { method: 'PUT', token, raw: file }),
	removeFile: (token: string, slot: string) =>
		request<ModuleEntry>(`/api/me/entry/files/${enc(slot)}`, { method: 'DELETE', token })
};

/** Joins the crowd of one match with a name. */
export const joinCrowd = (matchId: string, name: string) =>
	request<CrowdJoinResponse>(`/api/matches/${enc(matchId)}/crowd`, { method: 'POST', body: { name } });
export const getCrowdMe = (token: string, signal?: AbortSignal) =>
	request<CrowdMe>('/api/crowd/me', { token, signal });

/** Sends one action to the running stage, as whoever `token` belongs to (a seat, a spectator or
 *  an organizer key; null for an organizer on an open server or behind a sign-in proxy). */
export async function act(matchId: string, action: GameAction, token: string | null): Promise<Json> {
	const response = await request<ActResponse>(`/api/matches/${enc(matchId)}/act`, {
		method: 'POST',
		token,
		body: { action } satisfies ActRequest
	});
	return response?.result ?? null;
}

/** Sends a file to the seat's live slot while a stage runs; the game's answer comes back like an
 *  action's (docs/platform.md, section 5). */
export async function uploadLive(matchId: string, slot: string, file: File, token: string | null): Promise<Json> {
	const response = await request<ActResponse>(`/api/matches/${enc(matchId)}/uploads/${enc(slot)}${fileQuery(file)}`, {
		method: 'PUT',
		token,
		raw: file
	});
	return response?.result ?? null;
}

/** The replay of a match as NDJSON text, at the public tier. */
export const getReplay = async (matchId: string, signal?: AbortSignal): Promise<string> =>
	(await send(`/api/matches/${enc(matchId)}/replay`, { signal, headers: { Accept: 'application/x-ndjson' } })).text();
export const listMedia = (matchId: string, signal?: AbortSignal) =>
	request<MediaInfo[]>(`/api/matches/${enc(matchId)}/media`, { signal });
/** Where a stored file is served; usable as a `src` or `href`. */
export const mediaUrl = (matchId: string, name: string) => `/api/matches/${enc(matchId)}/media/${enc(name)}`;

/** What to say for a failure, in one line. */
export function describeFailure(error: unknown): string {
	if (error instanceof ApiFailure) return error.message;
	if (error instanceof Error) return error.message;
	return 'Something went wrong.';
}
