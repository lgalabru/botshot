// A minimal OpenAI-compatible chat client for writing briefs, with a meter for calls, tokens and
// cost. The endpoint and key come from BOTSHOT_LLM_URL and BOTSHOT_LLM_API_KEY. The key is only
// ever placed in the Authorization header: never logged, never returned, never written to a file.

export interface Usage {
	calls: number;
	failed: number;
	prompt_tokens: number;
	completion_tokens: number;
	/** US dollars, summed from each response's `usage.cost` when the endpoint reports it. */
	cost_usd: number | null;
	latency_ms: number[];
}

export function emptyUsage(): Usage {
	return { calls: 0, failed: 0, prompt_tokens: 0, completion_tokens: 0, cost_usd: null, latency_ms: [] };
}

export interface ChatMessage {
	role: 'system' | 'user' | 'assistant';
	content: string;
}

export class Llm {
	readonly usage = emptyUsage();
	private readonly url: string | null;
	private readonly key: string | null;

	constructor(env: Record<string, string | undefined> = process.env) {
		this.url = env.BOTSHOT_LLM_URL?.replace(/\/+$/, '') || null;
		this.key = env.BOTSHOT_LLM_API_KEY || null;
	}

	get configured(): boolean {
		return this.url !== null;
	}

	/** One chat completion. Throws on any failure; callers fall back to canned text. */
	async chat(model: string, messages: ChatMessage[], options: { maxTokens?: number; temperature?: number; timeoutMs?: number } = {}): Promise<string> {
		if (!this.url) throw new Error('no model endpoint is configured');
		const started = performance.now();
		this.usage.calls++;
		try {
			const headers: Record<string, string> = { 'Content-Type': 'application/json' };
			if (this.key) headers.Authorization = `Bearer ${this.key}`;
			const response = await fetch(`${this.url}/chat/completions`, {
				method: 'POST',
				headers,
				body: JSON.stringify({
					model,
					messages,
					// Reasoning models can spend the whole budget thinking and write nothing; a brief needs none.
					max_tokens: options.maxTokens ?? 2000,
					reasoning: { enabled: false },
					temperature: options.temperature ?? 0.9,
					// OpenRouter-style endpoints report the cost of each call when asked.
					usage: { include: true }
				}),
				signal: AbortSignal.timeout(options.timeoutMs ?? 60_000)
			});
			if (!response.ok) throw new Error(`the endpoint answered ${response.status}`);
			const body = (await response.json()) as {
				choices?: { message?: { content?: string | null; reasoning?: string | null } }[];
				usage?: { prompt_tokens?: number; completion_tokens?: number; cost?: number };
			};
			const usage = body.usage ?? {};
			this.usage.prompt_tokens += usage.prompt_tokens ?? 0;
			this.usage.completion_tokens += usage.completion_tokens ?? 0;
			if (typeof usage.cost === 'number') this.usage.cost_usd = (this.usage.cost_usd ?? 0) + usage.cost;
			const text = body.choices?.[0]?.message?.content?.trim();
			if (!text) throw new Error('the endpoint answered with no text');
			return text;
		} catch (error) {
			this.usage.failed++;
			// The message never carries the key: it is built from the status or the error name.
			throw new Error(error instanceof Error ? error.message : 'model call failed');
		} finally {
			this.usage.latency_ms.push(Math.round(performance.now() - started));
		}
	}
}
