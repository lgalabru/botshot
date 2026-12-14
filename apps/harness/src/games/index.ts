// Every scenario the harness knows, by game id. A new game adds its file here.

import type { Scenario } from '../scenario.ts';
import { scenario as burnRate } from './burn_rate.ts';
import { scenario as earningsCall } from './earnings_call.ts';
import { scenario as finePrint } from './fine_print.ts';
import { scenario as finePrintShared } from './fine_print_shared.ts';
import { scenario as lastCall } from './last_call.ts';
import { scenario as paperTrail } from './paper_trail.ts';
import { scenario as pickOff } from './pick_off.ts';
import { scenario as sandbox } from './sandbox.ts';
import { scenario as secretIngredient } from './secret_ingredient.ts';
import { scenario as stopHunt } from './stop_hunt.ts';
import { scenario as stopHuntFull } from './stop_hunt_full.ts';
import { scenario as tableStakes } from './table_stakes.ts';
import { scenario as theDesk } from './the_desk.ts';
import { scenario as thePit } from './the_pit.ts';
import { scenario as theSqueeze } from './the_squeeze.ts';

export const SCENARIOS: Record<string, Scenario> = {
	burn_rate: burnRate,
	earnings_call: earningsCall,
	fine_print: finePrint,
	fine_print_shared: finePrintShared,
	last_call: lastCall,
	paper_trail: paperTrail,
	pick_off: pickOff,
	secret_ingredient: secretIngredient,
	stop_hunt: stopHunt,
	stop_hunt_full: stopHuntFull,
	table_stakes: tableStakes,
	the_desk: theDesk,
	the_pit: thePit,
	the_squeeze: theSqueeze,
	sandbox
};
