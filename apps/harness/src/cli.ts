// bun run harness <game_id> [--preset demo] [--model <id>] [--seats N] [--crowd N] [--no-video]
//                           [--pov seat|admin] [--phone] [--seed N] [--server <url>] [--keep]
// bun run harness list
// bun run harness index

import { DEFAULT_WRITER_MODEL } from './briefs.ts';
import { writeGallery } from './gallery.ts';
import { SCENARIOS } from './games/index.ts';
import { RUNS, runScenario } from './run.ts';
import type { RunOptions } from './scenario.ts';

const USAGE = `usage:
  bun run harness <game_id> [--preset demo] [--model <id>] [--seats N] [--crowd N] [--no-video]
                            [--pov seat|admin] [--phone] [--seed N] [--server <url>] [--keep]
  bun run harness list      the games with a scenario
  bun run harness index     rebuild runs/index.html`;

function parse(argv: string[]): { positional: string[]; flags: Map<string, string | true> } {
	const positional: string[] = [];
	const flags = new Map<string, string | true>();
	for (let i = 0; i < argv.length; i++) {
		const arg = argv[i]!;
		if (!arg.startsWith('--')) {
			positional.push(arg);
			continue;
		}
		const [key, inline] = arg.slice(2).split('=', 2) as [string, string | undefined];
		if (inline !== undefined) flags.set(key, inline);
		else if (['no-video', 'phone', 'keep', 'help'].includes(key)) flags.set(key, true);
		else {
			const value = argv[++i];
			if (value === undefined) throw new Error(`--${key} needs a value`);
			flags.set(key, value);
		}
	}
	return { positional, flags };
}

function int(value: string | true | undefined, name: string): number | null {
	if (value === undefined) return null;
	const n = Number(value);
	if (!Number.isInteger(n) || n < 0) throw new Error(`--${name} takes a whole number`);
	return n;
}

async function main(): Promise<number> {
	const { positional, flags } = parse(process.argv.slice(2));
	const command = positional[0];
	if (!command || flags.has('help')) {
		console.log(USAGE);
		return command ? 0 : 2;
	}
	if (command === 'list') {
		for (const [id, s] of Object.entries(SCENARIOS)) console.log(`${id.padEnd(12)} presets: ${s.presets.join(', ')} · ${s.defaultSeats} seats · crowd ${s.defaultCrowd}`);
		return 0;
	}
	if (command === 'index') {
		console.log(writeGallery(RUNS));
		return 0;
	}
	const scenario = SCENARIOS[command];
	if (!scenario) {
		console.error(`no scenario for ${command}; known: ${Object.keys(SCENARIOS).join(', ')}`);
		return 2;
	}
	const known = new Set(['preset', 'model', 'seats', 'crowd', 'no-video', 'pov', 'phone', 'seed', 'server', 'keep']);
	for (const key of flags.keys()) if (!known.has(key)) throw new Error(`unknown option --${key}`);
	const pov = flags.get('pov');
	if (pov !== undefined && pov !== 'seat' && pov !== 'admin') throw new Error('--pov is seat or admin');
	const opts: RunOptions = {
		game: command,
		preset: String(flags.get('preset') ?? scenario.presets[0]),
		model: typeof flags.get('model') === 'string' ? (flags.get('model') as string) : null,
		seats: int(flags.get('seats'), 'seats'),
		crowd: int(flags.get('crowd'), 'crowd'),
		video: !flags.has('no-video'),
		pov: (pov as 'seat' | 'admin' | undefined) ?? null,
		phone: flags.has('phone'),
		seed: int(flags.get('seed'), 'seed') ?? Math.floor(Math.random() * 1e9),
		writerModel: process.env.HARNESS_WRITER_MODEL || DEFAULT_WRITER_MODEL
	};
	const server = flags.get('server');
	const { passed } = await runScenario(scenario, opts, { server: typeof server === 'string' ? server : null, keep: flags.has('keep') });
	return passed ? 0 : 1;
}

main().then(
	(code) => process.exit(code),
	(error) => {
		console.error(error instanceof Error ? error.message : error);
		process.exit(2);
	}
);
