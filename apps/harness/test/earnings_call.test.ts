import { expect, test } from 'bun:test';
import { canonicalRaw, parseRaw, questionSide, readAnswer } from '../src/games/earnings_call.ts';

test("canonical JSON keeps number text, like the kit's canonical form", () => {
	// Rust prints a whole f64 as `57.0`; JSON.parse would turn it into `57` and change the hash.
	const raw = '{"v": 57.0, "kind": "beat", "vars": {"b": [1, 2.50], "a": "é\\n"}, "ok": true, "x": null}';
	const canonical = canonicalRaw(parseRaw(raw));
	expect(canonical).toBe('{"kind":"beat","ok":true,"v":57.0,"vars":{"a":"é\\n","b":[1,2.50]},"x":null}');
	expect(canonicalRaw(parseRaw('[]'))).toBe('[]');
	expect(canonicalRaw(parseRaw('{}'))).toBe('{}');
});

test('the crowd reads a denial as ruling its side out and a dodge as leaning toward it', () => {
	expect(questionSide('Did revenue come in below guidance?')).toBe(-1);
	expect(questionSide('Is the launch arriving early?')).toBe(1);
	expect(questionSide('How was the quarter?')).toBe(0);
	expect(readAnswer('Did revenue come in below guidance?', 'No, the quarter came in line.')).toBe(1);
	expect(readAnswer('Did revenue come in below guidance?', 'I would rather not get ahead of our report.')).toBe(-0.5);
	expect(readAnswer('How was the quarter?', 'We are pleased and confident.')).toBe(2);
});
