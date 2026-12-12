// The brief writer: given a game's rules, a persona and a byte cap, asks a language model for the
// entry text a team with that temperament would submit, cuts it to the cap, and falls back to the
// persona's canned text when no model is configured or the call fails.

import { byteLength, capBytes } from './bytes.ts';
import type { Llm } from './llm.ts';
import type { Persona } from './personas.ts';

export const DEFAULT_WRITER_MODEL = 'deepseek/deepseek-v4-flash';

export interface BriefRequest {
	/** What the entry is for, in a paragraph or two: the game's rules as a team would read them. */
	rules: string;
	persona: Persona;
	maxBytes: number;
	/** For a rewrite: the text the team used before and how it went. */
	previous?: { text: string; feedback: string };
	/** What kind of text, for the instruction: "prompt", "brief", "strategy". */
	noun?: string;
}

export interface Brief {
	text: string;
	bytes: number;
	source: 'model' | 'canned';
	/** Why the canned text was used, or that the model's text was cut. */
	note: string | null;
}

export async function writeBrief(llm: Llm | null, model: string, request: BriefRequest): Promise<Brief> {
	const noun = request.noun ?? 'entry';
	const fallback = (note: string): Brief => {
		const base = request.previous ? `${request.persona.canned} Adjust after a weak heat: smaller size, fewer flips.` : request.persona.canned;
		const text = capBytes(base, request.maxBytes);
		return { text, bytes: byteLength(text), source: 'canned', note };
	};
	if (!llm || !llm.configured) return fallback('no model configured');
	// Asking for a little less than the cap leaves room for models that overshoot.
	const target = Math.max(40, Math.floor(request.maxBytes * 0.85));
	const system =
		'You play a team entering a live AI trading competition. You write only the text of your team\'s ' +
		`${noun}, nothing else: no title, no preamble, no quotes, no markdown. Plain sentences.`;
	const lines = [
		`The game:\n${request.rules.trim()}`,
		`Your team is "${request.persona.team}": ${request.persona.temperament}. Your voice: ${request.persona.voice}.`,
		`Hard limit: ${target} bytes of UTF-8 (about ${Math.floor(target / 1.1)} characters). Stay under it.`
	];
	if (request.previous) {
		lines.push(`Your previous ${noun} was:\n${request.previous.text}`);
		lines.push(`How it went: ${request.previous.feedback}\nWrite a revised ${noun} that keeps your temperament but learns from this.`);
	} else lines.push(`Write your ${noun}.`);
	try {
		const messages = [
			{ role: 'system' as const, content: system },
			{ role: 'user' as const, content: lines.join('\n\n') }
		];
		// One retry: reasoning models now and then spend the whole budget thinking and write nothing.
		const raw = await llm.chat(model, messages).catch(() => llm.chat(model, messages));
		const cleaned = raw.replace(/^```[a-z]*\n?|```$/g, '').replace(/^["']|["']$/g, '').trim();
		const text = capBytes(cleaned, request.maxBytes);
		if (!text) return fallback('the model wrote nothing usable');
		return { text, bytes: byteLength(text), source: 'model', note: byteLength(cleaned) > request.maxBytes ? `cut from ${byteLength(cleaned)} bytes` : null };
	} catch (error) {
		return fallback(`model call failed: ${(error as Error).message}`);
	}
}
