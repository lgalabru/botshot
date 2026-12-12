// The harness log: timestamped lines to the console and to harness.log. Any secret registered
// with `redact` is replaced before a line is written anywhere.

import { appendFileSync } from 'node:fs';

const secrets = new Set<string>();

/** Registers a value that must never appear in a log line or an artefact. */
export function redact(secret: string | null | undefined): void {
	if (secret && secret.length >= 6) secrets.add(secret);
}

export function scrub(text: string): string {
	let out = text;
	for (const s of secrets) out = out.split(s).join('[redacted]');
	return out;
}

export class Log {
	private file: string | null = null;
	private readonly started = performance.now();

	constructor(readonly quiet = false) {}

	to(file: string): void {
		this.file = file;
	}

	line(text: string): void {
		const secs = ((performance.now() - this.started) / 1000).toFixed(1).padStart(6);
		const out = scrub(`[${secs}s] ${text}`);
		if (!this.quiet) console.log(out);
		if (this.file) appendFileSync(this.file, out + '\n');
	}

	warn(text: string): void {
		this.line(`warning: ${text}`);
	}
}
