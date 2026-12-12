// Starts a botshot-server for one run: a free port, a fresh data directory, a random organizer
// key, the web app's files when they exist, and the model environment passed through. Stops it
// at the end. With --server the run attaches to a running server instead.

import { createWriteStream, existsSync, mkdirSync } from 'node:fs';
import { createServer } from 'node:net';
import { join, resolve } from 'node:path';
import { randomBytes } from 'node:crypto';
import { Api } from './api.ts';
import { redact, scrub, type Log } from './log.ts';

export const REPO = resolve(import.meta.dir, '../../..');

export interface ServerHandle {
	url: string;
	adminKey: string | null;
	/** Absent when attached to a server the harness did not start. */
	pid: number | null;
	binary: string | null;
	webDir: string | null;
	stop(): Promise<void>;
}

/** Variables passed to the server from the harness's environment. */
const PASS_THROUGH = /^(BOTSHOT_LLM_|BOTSHOT_MTX_|RUST_LOG$|RUST_BACKTRACE$|PATH$|HOME$|TMPDIR$|LANG$)/;

export function freePort(): Promise<number> {
	return new Promise((ok, fail) => {
		const srv = createServer();
		srv.unref();
		srv.on('error', fail);
		srv.listen(0, '127.0.0.1', () => {
			const address = srv.address();
			const port = typeof address === 'object' && address ? address.port : 0;
			srv.close(() => ok(port));
		});
	});
}

export async function waitHealthy(url: string, timeoutMs: number, alive: () => boolean = () => true): Promise<void> {
	const api = new Api(url, null);
	const deadline = Date.now() + timeoutMs;
	while (Date.now() < deadline) {
		if (!alive()) throw new Error('the server exited during start-up; see server.log');
		try {
			await api.health();
			return;
		} catch {
			// Not up yet.
		}
		await Bun.sleep(150);
	}
	throw new Error(`the server did not answer /health within ${timeoutMs / 1000} s`);
}

export async function startServer(runDir: string, log: Log): Promise<ServerHandle> {
	const binary = process.env.BOTSHOT_SERVER_BIN || join(REPO, 'target/release/botshot-server');
	if (!existsSync(binary)) throw new Error(`no server binary at ${binary}: build it or set BOTSHOT_SERVER_BIN`);
	const webDir = process.env.BOTSHOT_WEB_DIR || join(REPO, 'apps/web/build');
	const haveWeb = existsSync(join(webDir, 'index.html'));
	if (!haveWeb) log.warn(`no built web app at ${webDir}: the server will show only its status page, and the video will show that`);
	const port = await freePort();
	const dataDir = join(runDir, 'server-data');
	mkdirSync(dataDir, { recursive: true });
	const adminKey = randomBytes(24).toString('hex');
	redact(adminKey);
	redact(process.env.BOTSHOT_LLM_API_KEY);
	// The endpoint is private too: its URL and host stay out of server.log and the summary.
	redact(process.env.BOTSHOT_LLM_URL);
	if (process.env.BOTSHOT_LLM_URL) redact(URL.parse(process.env.BOTSHOT_LLM_URL)?.hostname);
	const env: Record<string, string> = {};
	for (const [k, v] of Object.entries(process.env)) if (v !== undefined && PASS_THROUGH.test(k)) env[k] = v;
	// The server copies each finished match to its archive directory in the layout a deployed
	// server restores from. Kept in the run folder, it is what `infra/publish-runs.sh` uploads
	// so that the run can be replayed on a deployed service.
	const archiveDir = join(runDir, 'archive');
	mkdirSync(archiveDir, { recursive: true });
	Object.assign(env, { PORT: String(port), BOTSHOT_DATA_DIR: dataDir, BOTSHOT_ARCHIVE_DIR: archiveDir, BOTSHOT_ADMIN_KEY: adminKey });
	if (haveWeb) env.BOTSHOT_WEB_DIR = webDir;
	env.RUST_LOG ??= 'info';
	const passed = Object.keys(env).filter((k) => k.startsWith('BOTSHOT_LLM_')).map((k) => k.replace('BOTSHOT_LLM_', ''));
	log.line(`starting ${binary} on port ${port}${passed.length ? ` with model settings ${passed.join(', ')}` : ''}`);
	const out = createWriteStream(join(runDir, 'server.log'));
	const child = Bun.spawn([binary], { env, cwd: runDir, stdout: 'pipe', stderr: 'pipe' });
	let exited = false;
	child.exited.then((code) => {
		exited = true;
		log.line(`server exited with code ${code}`);
	});
	// Both streams go through the scrubber so no key can reach server.log.
	for (const stream of [child.stdout, child.stderr]) {
		(async () => {
			const decoder = new TextDecoder();
			for await (const chunk of stream as ReadableStream<Uint8Array>) out.write(scrub(decoder.decode(chunk, { stream: true })));
		})().catch(() => {});
	}
	const url = `http://127.0.0.1:${port}`;
	await waitHealthy(url, 20_000, () => !exited);
	return {
		url,
		adminKey,
		pid: child.pid,
		binary,
		webDir: haveWeb ? webDir : null,
		stop: async () => {
			if (exited) return;
			child.kill('SIGTERM');
			// Long enough for the archive to take the run's video before the server is killed.
			const timer = setTimeout(() => child.kill('SIGKILL'), 30_000);
			await child.exited;
			clearTimeout(timer);
			await Bun.sleep(100);
			out.end();
		}
	};
}

export async function attachServer(url: string): Promise<ServerHandle> {
	const adminKey = process.env.BOTSHOT_ADMIN_KEY || null;
	redact(adminKey);
	await waitHealthy(url.replace(/\/+$/, ''), 5000);
	return { url: url.replace(/\/+$/, ''), adminKey, pid: null, binary: null, webDir: null, stop: async () => {} };
}
