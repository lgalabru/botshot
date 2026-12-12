// Entry texts are capped in UTF-8 bytes, not characters, so a model's answer is cut to fit here
// before it is sent. A cut never splits a character and prefers to end at a sentence or a word.

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: false });

export function byteLength(text: string): number {
	return encoder.encode(text).length;
}

/** The longest prefix of `text` that fits in `maxBytes`, ending on a character boundary and, when
 *  one is close to the end, on a sentence or word boundary. Trailing whitespace is dropped. */
export function capBytes(text: string, maxBytes: number): string {
	if (maxBytes <= 0) return '';
	const trimmed = text.trim();
	const bytes = encoder.encode(trimmed);
	if (bytes.length <= maxBytes) return trimmed;
	let end = maxBytes;
	// A UTF-8 continuation byte is 10xxxxxx: step back until the cut starts a character.
	while (end > 0 && (bytes[end]! & 0xc0) === 0x80) end--;
	let cut = decoder.decode(bytes.subarray(0, end));
	// Prefer a sentence end, then a word break, if it keeps at least 70% of what fits.
	const floor = Math.floor(cut.length * 0.7);
	const sentence = Math.max(cut.lastIndexOf('. '), cut.lastIndexOf('.\n'), cut.lastIndexOf('! '), cut.lastIndexOf('? '));
	if (sentence >= floor) cut = cut.slice(0, sentence + 1);
	else {
		const space = cut.search(/\s\S*$/);
		if (space >= floor) cut = cut.slice(0, space);
	}
	return cut.trimEnd();
}
