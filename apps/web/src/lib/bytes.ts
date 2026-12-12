// The Fine Print cap is on bytes of UTF-8, not on characters: an emoji is four bytes.

const encoder = new TextEncoder();

/** Length of `text` encoded as UTF-8. Unpaired surrogates encode as U+FFFD (three bytes), the
 *  same as the server will see once the browser sends the text. */
export function utf8Length(text: string): number {
	return encoder.encode(text).length;
}

export interface ByteBudget {
	used: number;
	cap: number;
	left: number;
	over: boolean;
	/** True from 90% of the cap, so the count can warn before the limit is hit. */
	near: boolean;
}

export function byteBudget(text: string, cap: number): ByteBudget {
	const used = utf8Length(text);
	return {
		used,
		cap,
		left: cap - used,
		over: used > cap,
		near: used <= cap && used >= cap * 0.9
	};
}
