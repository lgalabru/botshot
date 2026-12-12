// Every scenario the harness knows, by game id. A new game adds its file here.

import type { Scenario } from '../scenario.ts';
import { scenario as burnRate } from './burn_rate.ts';
import { scenario as finePrint } from './fine_print.ts';
import { scenario as lastCall } from './last_call.ts';
import { scenario as sandbox } from './sandbox.ts';
import { scenario as stopHunt } from './stop_hunt.ts';
import { scenario as tableStakes } from './table_stakes.ts';

export const SCENARIOS: Record<string, Scenario> = {
	burn_rate: burnRate,
	fine_print: finePrint,
	last_call: lastCall,
	stop_hunt: stopHunt,
	table_stakes: tableStakes,
	sandbox
};
