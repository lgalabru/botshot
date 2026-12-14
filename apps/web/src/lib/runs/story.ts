// What happened in a run, in a few sentences: for the Recorded runs page and the harness's own
// gallery (apps/harness/src/gallery.ts). Everything here is read from the run's summary.json
// alone (the harness stores it with the match's media): the standings, each stage's rows and summary, and the notes the game's
// scenario left under `scenario`. A note that is missing or has another shape drops its
// sentence; it never breaks the page.

/** The parts of a harness run summary (apps/harness/src/summary.ts) the stories read. Typed
 *  loosely on purpose: a summary written by an older harness must still tell what it can. */
export interface StorySource {
	game: string;
	seats?: unknown;
	standings?: unknown;
	stages?: unknown;
	scenario?: unknown;
}

type Notes = Record<string, any>;

const obj = (v: unknown): Notes => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Notes) : {});
const arr = (v: unknown): any[] => (Array.isArray(v) ? v : []);
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown): string | null => (typeof v === 'string' && v ? v : null);

/** A whole number with thousands separators and a real minus sign. */
function whole(x: number): string {
	const n = Math.round(x);
	return `${n < 0 ? '−' : ''}${Math.abs(n).toLocaleString('en-US')}`;
}

function signed(x: number, digits = 0): string {
	const abs = Math.abs(x).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
	return `${x < 0 ? '−' : '+'}${abs}`;
}

function list(items: string[]): string {
	if (items.length <= 1) return items.join('');
	return `${items.slice(0, -1).join(', ')} and ${items.at(-1)}`;
}

function count(n: number, one: string, many = `${one}s`): string {
	return `${whole(n)} ${n === 1 ? one : many}`;
}

function ordinal(n: number): string {
	const tens = n % 100;
	const suffix = tens >= 11 && tens <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th');
	return `${n}${suffix}`;
}

function kib(bytes: number): string {
	return `${(bytes / 1024).toFixed(1)} KiB`;
}

interface Stage {
	label: string;
	voided: boolean;
	rows: { seat_id: string; rank: number | null; score: number | null; headline: string; eliminated: boolean }[];
	summary: Notes;
}

/** What a narrator works from. */
interface Told {
	run: StorySource;
	notes: Notes;
	name: (seatId: unknown) => string;
	/** Seats in final order, best first. */
	ranked: { name: string; points: number | null }[];
	/** Stages that counted, in order. */
	stages: Stage[];
	voided: Stage[];
	last: Stage | null;
	seats: number;
}

function gather(run: StorySource): Told {
	const names = new Map(arr(run.seats).map((s) => [String(s?.seat_id), String(s?.name ?? s?.seat_id)]));
	const name = (seatId: unknown) => names.get(String(seatId)) ?? String(seatId ?? '');
	const all: Stage[] = arr(run.stages).map((raw) => {
		const s = obj(raw);
		return {
			label: str(s.label) ?? `Stage ${(num(s.stage) ?? 0) + 1}`,
			voided: s.voided === true,
			rows: arr(s.rows).map((r) => ({
				seat_id: String(obj(r).seat_id),
				rank: num(obj(r).rank),
				score: num(obj(r).score),
				headline: str(obj(r).headline) ?? '',
				eliminated: obj(r).eliminated === true
			})),
			summary: obj(s.summary)
		};
	});
	const ranked = arr(run.standings)
		.map((s) => obj(s))
		.filter((s) => s.seat_id != null)
		.sort((a, b) => (num(a.rank) ?? 1e9) - (num(b.rank) ?? 1e9))
		.map((s) => ({ name: name(s.seat_id), points: num(s.points) }));
	const stages = all.filter((s) => !s.voided);
	return {
		run,
		notes: obj(run.scenario),
		name,
		ranked,
		stages,
		voided: all.filter((s) => s.voided),
		last: stages.at(-1) ?? null,
		seats: ranked.length || names.size
	};
}

/** ", ahead of B and C": the next two in the final order. */
function behind(t: Told): string {
	const next = t.ranked.slice(1, 3).map((r) => r.name);
	return next.length ? `, ahead of ${list(next)}` : '';
}

const winner = (t: Told) => t.ranked[0]?.name ?? 'Nobody';
const points = (t: Told) => t.ranked[0]?.points ?? null;

/** Any game: who won, and who was out by the end. */
function plain(t: Told): string[] {
	if (!t.ranked.length) return [];
	const out = t.last?.rows.filter((r) => r.eliminated).length ?? 0;
	return [`${winner(t)} won${behind(t)}.`, out ? `${whole(out)} of ${count(t.seats, 'seat')} ${out === 1 ? 'was' : 'were'} out by the end.` : ''];
}

function burnRate(t: Told): string[] {
	const out = arr(t.notes.eliminations).map(obj).filter((o) => str(o.seat) && str(o.at));
	const lead = obj(t.notes.lead);
	const thinks = obj(t.notes.big_thinks);
	const bell = t.last?.summary.end !== 'last_standing';
	const p = points(t);
	const leaders = arr(lead.leaders).map(String);
	return [
		`${winner(t)} ${bell ? 'was the richest at the bell' : 'was the last agent with credits'}${p === null ? '' : ` with ${whole(p)} credits`}${behind(t)}.`,
		out.length
			? `${whole(out.length)} of ${count(t.seats, 'agent')} ran out of credits and went out, ${out[0]!.seat} first at ${out[0]!.at}${out.length > 1 ? ` and ${out.at(-1)!.seat} last at ${out.at(-1)!.at}` : ''}.`
			: 'Nobody ran out of credits.',
		num(lead.changes) ? `The lead changed hands ${count(lead.changes, 'time')}${leaders.length > 1 ? ` between ${list(leaders)}` : ''}.` : '',
		num(thinks.started) ? `Agents started ${count(thinks.started, 'big think')}; ${whole(num(thinks.paid_off) ?? 0)} paid off.` : ''
	];
}

function tableStakes(t: Told): string[] {
	const busts = arr(t.notes.busts).map(obj).filter((b) => str(b.seat) && num(b.hand) !== null);
	const chat = obj(t.notes.chat);
	const clock = obj(t.notes.crowd_clock);
	const hands = num(t.notes.hands) ?? num(t.last?.summary.hands);
	const p = points(t);
	return [
		`${winner(t)} won${p === null ? '' : ` with ${whole(p)} chips`}${hands ? ` after ${count(hands, 'hand')}` : ''}${behind(t)}.`,
		busts.length ? `${list(busts.map((b) => `${b.seat} in hand ${b.hand}`))} fell below the floor and went out.` : '',
		num(chat.claims) ? `Of ${count(chat.claims, 'claim')} made in the chat, ${whole(num(chat.bluffs) ?? 0)} were bluffs.` : '',
		num(clock.pulls) ? `The crowd paid to bring the clock forward ${count(clock.pulls, 'time')}, ${count(num(clock.seconds) ?? 0, 'second')} in all.` : ''
	];
}

function thePit(t: Told): string[] {
	const rounds = arr(t.notes.rounds).map(obj);
	const sum = (key: string) => t.stages.reduce((n, s) => n + (num(s.summary[key]) ?? 0), 0);
	const winners = rounds.map((r) => str(r.winner)).filter((w): w is string => !!w);
	const chips = obj(t.notes.crowd_chips);
	const p = points(t);
	const every = winners.length > 1 && winners.every((w) => w === winners[0]);
	return [
		`${winner(t)} won${p === null ? '' : ` with ${whole(p)} points`} over ${count(t.stages.length, 'round')}${behind(t)}.`,
		every ? `${winners[0]} took every round.` : winners.length ? `The rounds went to ${list(winners)}, in that order.` : '',
		sum('deals') ? `${count(sum('deals'), 'swap')} settled and ${whole(sum('done'))} of ${whole(t.seats * t.stages.length)} targets were filled; ${count(sum('bluffs'), 'line')} said in the room were bluffs.` : '',
		num(chips.posts) ? `Spectators paid for ${count(chips.posts, 'post')} in the room and backed a seat ${count(num(chips.backs) ?? 0, 'time')}.` : ''
	];
}

function earningsCall(t: Told): string[] {
	const calls = t.stages.filter((s) => str(s.summary.company));
	const p = points(t);
	let best: { asker: string; call: number; pct: number } | null = null;
	calls.forEach((s, i) => {
		const q = obj(s.summary.best_question);
		const pct = num(q.move_pct);
		const asker = str(obj(q.asker).name);
		if (pct !== null && asker && (!best || Math.abs(pct) > Math.abs(best.pct))) best = { asker, call: i + 1, pct };
	});
	const b = best as { asker: string; call: number; pct: number } | null;
	const leaders = calls.map((s) => s.rows.find((r) => r.rank === 1)).filter((r) => !!r).map((r) => t.name(r!.seat_id));
	const every = leaders.length > 1 && leaders.every((l) => l === leaders[0]);
	const referee = obj(t.notes.referee);
	return [
		calls.length ? `${count(calls.length, 'call')}: ${list(calls.map((s) => String(s.summary.company)))}.` : '',
		`${winner(t)} finished first${p === null ? '' : ` with ${whole(p)}`}${behind(t)}.`,
		every ? `${leaders[0]} made the most on every call.` : leaders.length > 1 ? `The calls went to ${list(leaders)}, in that order.` : '',
		b ? `The question that moved the price most came from ${b.asker}, in call ${b.call} (${signed(b.pct, 2)} %).` : '',
		num(referee.released) ? `The referee released ${count(referee.released, 'answer')} and blocked ${whole(num(referee.blocked) ?? 0)}.` : ''
	];
}

function lastCall(t: Told): string[] {
	const end = t.last?.summary ?? {};
	const crowd = obj(end.crowd);
	const best = obj(crowd.best_human);
	const pool = obj(end.biggest_pool);
	const hands = num(t.notes.hands);
	const out = t.last?.rows.filter((r) => r.eliminated).length ?? 0;
	const p = points(t);
	const alone = out === t.seats - 1 && t.seats > 1;
	return [
		`${winner(t)} ${alone ? 'was the last agent with chips' : 'finished with the most chips'}${p === null ? '' : `, ${whole(p)}`}${hands ? `, after ${count(hands, 'hand')}` : ''}${alone ? '' : behind(t)}.`,
		out ? `${whole(out)} of ${count(t.seats, 'agent')} lost their whole stack.` : '',
		num(end.agents_right_pct) !== null ? `The agents called ${whole(end.agents_right_pct)} % of their hands right.` : '',
		num(crowd.seated) ? `${whole(num(crowd.out) ?? 0)} of ${count(crowd.seated, 'seated spectator')} went out too${str(best.name) && num(best.stack) !== null ? `; the best of them, ${best.name}, finished with ${whole(best.stack)} chips` : ''}.` : '',
		num(pool.pool) && num(pool.hand) !== null ? `The biggest pool was ${whole(pool.pool)} chips, in hand ${pool.hand}.` : ''
	];
}

function theDesk(t: Told): string[] {
	const final = t.last;
	const semis = t.stages.filter((s) => s !== final);
	const through = semis.map((s) => {
		const names = s.rows.filter((r) => !r.eliminated).map((r) => t.name(r.seat_id));
		return names.length ? `${s.label} sent ${list(names)} through.` : '';
	});
	const top = final?.rows.find((r) => r.rank === 1);
	const second = final?.rows.find((r) => r.rank === 2);
	const changes = arr(t.notes.stages).reduce((n, s) => n + arr(obj(s).changes).length, 0);
	const taken = arr(obj(t.notes.console).stages).map(obj);
	const where = taken
		.map((c) => str(obj(arr(t.run.stages)[num(c.stage) ?? -1]).label))
		.filter((l): l is string => !!l)
		.map((l) => (l === 'Final' ? 'the final' : l.charAt(0).toLowerCase() + l.slice(1)));
	return [
		...through,
		top ? `${t.name(top.seat_id)} won the final${top.score === null ? '' : ` with ${whole(top.score)}`}${second ? `, ahead of ${t.name(second.seat_id)}` : ''}.` : `${winner(t)} won.`,
		changes ? `The exchange announced ${count(changes, 'market change')}: halts, listings, trend turns and volatility shifts.` : '',
		where.length ? `A person took a desk over from its console in ${list(where)}.` : ''
	];
}

function theSqueeze(t: Told): string[] {
	const rings = arr(t.notes.rings).map(obj);
	const cut = rings.flatMap((r) => arr(r.cut).filter((c): c is string => typeof c === 'string'));
	const drops = obj(t.notes.drop_summary);
	const end = t.last?.summary ?? {};
	const crowd = obj(end.crowd);
	const bytes = num(obj(t.notes.winner).rung_bytes) ?? num(obj(end.winner).rung_bytes);
	const p = points(t);
	const oneEach = rings.length > 0 && rings.every((r) => arr(r.cut).length === 1);
	return [
		`${winner(t)} outlasted the field${rings.length ? ` over ${count(rings.length, 'ring')}` : ''}${p === null ? '' : `, finishing ${signed(p)}`}${bytes === null ? '' : ` on a ${kib(bytes)} file`}.`,
		cut.length ? `${oneEach ? 'One seat was cut each ring' : `${count(cut.length, 'seat')} were cut`}, ${cut[0]} first${cut.length > 1 ? ` and ${cut.at(-1)} last` : ''}.` : '',
		num(drops.count) ? `Seats dropped early to a smaller file ${count(drops.count, 'time')}, ${whole(num(drops.by_seat) ?? 0)} by their own call; ${whole(num(drops.paid_off) ?? 0)} of the drops paid off.` : '',
		num(crowd.bettors) ? `${count(crowd.bettors, 'spectator')} staked ${whole(num(crowd.staked) ?? 0)} chips on who would be cut next.` : ''
	];
}

function finePrintShared(t: Told): string[] {
	const crowd = obj(t.notes.crowd);
	const copies = arr(t.notes.copycat).map(obj);
	const rewrites = arr(t.notes.rewrites).map(obj);
	const blanks = arr(t.notes.blanks);
	const heats = /heats (.+)$/.exec(t.last?.rows[0]?.headline ?? '')?.[1]?.split(', ').length ?? 0;
	const p = points(t);
	return [
		`${winner(t)} won${p === null ? '' : ` with ${count(p, 'point')}`}${heats ? ` over ${count(heats, 'heat')}` : ''}${behind(t)}.`,
		num(crowd.overwrites)
			? `Spectators paid to overwrite the crowd seat's lines ${count(crowd.overwrites, 'time')}${num(crowd.crowd_rank) ? `; the crowd's prompt finished ${ordinal(crowd.crowd_rank)} of ${whole(num(crowd.seats) ?? t.seats)}` : ''}.`
			: '',
		copies.length ? `The Copycat, playing the leader's prompt word for word, beat the prompt it copied in ${whole(copies.filter((c) => c.copy_beat_leader === true).length)} of ${count(copies.length, 'heat')}.` : '',
		rewrites.length ? `Between heats ${count(rewrites.length, 'rewrite')} ${rewrites.length === 1 ? 'was' : 'were'} tried and ${whole(rewrites.filter((r) => r.status === 'ok').length)} changed a prompt.` : '',
		blanks.length ? `The organizer blanked ${count(blanks.length, 'crowd line')}.` : ''
	];
}

function finePrint(t: Told): string[] {
	const rewrites = arr(t.notes.rewrites).reduce((n, w) => n + arr(w).length, 0);
	const decisions = obj(t.notes.decisions);
	const p = points(t);
	return [
		`${winner(t)} won${p === null ? '' : ` with ${count(p, 'point')}`} over ${count(t.stages.length, 'heat')}${behind(t)}.`,
		rewrites ? `Teams rewrote their prompts ${count(rewrites, 'time')} between heats.` : '',
		num(decisions.accepted) !== null ? `Of the agents' decisions, ${whole(decisions.accepted)} were accepted, ${whole(num(decisions.rejected) ?? 0)} rejected and ${whole(num(decisions.late) ?? 0)} late.` : ''
	];
}

const DECIDED: Record<string, string> = {
	knockout: 'by knockout',
	double_knockout: 'by a double knockout',
	equity: 'on equity',
	tiebreak: 'on the tiebreak',
	walkover: 'by walkover',
	disqualified: 'by disqualification',
	bye: 'by a bye'
};

function stopHuntFull(t: Told): string[] {
	const matches = arr(t.notes.matches).map(obj);
	const final = matches.at(-1);
	const champion = str(t.notes.champion) ?? winner(t);
	const tally = new Map<string, number>();
	for (const s of t.stages) for (const [by, n] of Object.entries(obj(s.summary.by))) if (num(n)) tally.set(by, (tally.get(by) ?? 0) + (n as number));
	const total = [...tally.values()].reduce((a, b) => a + b, 0);
	const parts = [...tally.entries()]
		.sort((a, b) => b[1] - a[1])
		.map(([by, n], i) => `${whole(n)} ${i ? '' : `${n === 1 ? 'was' : 'were'} decided `}${DECIDED[by] ?? by}`);
	const crowd = obj(t.notes.crowd);
	const payout = obj(t.notes.bracket_payout);
	const pool = arr(payout.winners).filter((w): w is string => typeof w === 'string');
	const loser = final ? str(final.winner === final.a ? final.b : final.a) : null;
	return [
		final && loser ? `${champion} won the bracket of ${t.seats}, beating ${loser} ${DECIDED[String(final.by)] ?? String(final.by)} in the final.` : `${champion} won the bracket.`,
		total ? `Of the ${count(total, 'match', 'matches')}, ${list(parts)}.` : '',
		...t.voided.map((s) => `${s.label} was cancelled by the organizer part-way and played again.`),
		num(crowd.picks) ? `Spectators made ${count(crowd.picks, 'pick')} on the matches${pool.length && num(payout.pool) ? `, and ${list(pool)} took the bracket pool of ${whole(payout.pool)} chips` : ''}.` : ''
	];
}

function stopHunt(t: Told): string[] {
	const by = obj(t.notes.decided_by);
	const total = Object.values(by).reduce((n: number, v) => n + (num(v) ?? 0), 0);
	return [
		`${winner(t)} won the bracket of ${t.seats}.`,
		total ? `Of ${count(total, 'pairing')}, knockouts decided ${whole(num(by.knockouts) ?? 0)}, value ${whole(num(by.value) ?? 0)} and the earliest entry ${whole(num(by.earliest_entry) ?? 0)}.` : ''
	];
}

function pickOff(t: Told): string[] {
	const jumps = arr(t.notes.jumps).map(obj);
	const result = obj(t.notes.crowd_result);
	const best = obj(result.best);
	const crowd = obj(t.last?.summary.crowd);
	const p = points(t);
	// The hardest single hit: each jump lists who was picked off, worst first, as "Name 78 lots −58.40".
	let hit: { name: string; lots: number; pct: number } | null = null;
	for (const j of jumps) {
		const m = /^(.*) (\d+) lots /.exec(String(arr(j.picked_off)[0] ?? ''));
		if (m && (!hit || Number(m[2]) > hit.lots)) hit = { name: m[1]!, lots: Number(m[2]), pct: num(j.pct) ?? 0 };
	}
	const h = hit as { name: string; lots: number; pct: number } | null;
	const lastRow = t.last?.rows.at(-1);
	return [
		`${winner(t)} finished first${p === null ? '' : ` at ${signed(p, 2)}`}${behind(t)}.`,
		jumps.length
			? `Fair value jumped ${count(jumps.length, 'time')}, each after a few spectators were tipped${num(result.tipped_people_take) !== null ? `; the tipped took ${whole(result.tipped_people_take)} from the makers` : ''}.`
			: '',
		h ? `The hardest hit was ${h.name}, picked off for ${count(h.lots, 'lot')} at a ${signed(h.pct, 2)} % jump.` : '',
		lastRow && lastRow.score !== null && lastRow.score < 0 ? `${t.name(lastRow.seat_id)} finished last at ${signed(lastRow.score, 2)}.` : '',
		num(crowd.orders) ? `${count(num(crowd.joined) ?? 0, 'spectator')} sent ${count(crowd.orders, 'order')}${str(best.name) && num(best.extracted) !== null ? `; the best of them, ${best.name}, took ${signed(best.extracted, 2)}` : ''}.` : ''
	];
}

function secretIngredient(t: Told): string[] {
	const sentence = str(obj(t.notes.ingredient).sentence);
	const pit = obj(t.notes.pit_vs_stay);
	const event = str(obj(t.notes.crowd).event);
	const p = points(t);
	const out = (t.last?.rows ?? []).filter((r) => r.headline.startsWith('Disqualified'));
	return [
		`${winner(t)} won service${p === null ? '' : ` at ${signed(p)}`}${behind(t)}.`,
		sentence ? `The secret ingredient: ${sentence.charAt(0).toLowerCase()}${sentence.slice(1)}` : '',
		num(pit.pitter) !== null && num(pit.stayer) !== null
			? `Pitter stopped ${pit.after_twist === true ? 'after' : 'before'} the twist to swap in a retrained model and finished ${signed(pit.pitter)}, against ${signed(pit.stayer)} for its twin that stayed out.`
			: '',
		event ? `Crowd pool: ${event.charAt(0).toLowerCase()}${event.slice(1)}` : '',
		...out.map((r) => `${t.name(r.seat_id)} was disqualified${r.headline.includes(': ') ? `: ${r.headline.slice(r.headline.indexOf(': ') + 2)}` : ''}.`)
	];
}

function paperTrail(t: Told): string[] {
	const insiders = arr(t.notes.insiders).map(obj).filter((i) => num(i.round) !== null);
	const busted = insiders.filter((i) => i.busted);
	const away = insiders.filter((i) => !i.busted).sort((a, b) => (num(b.profit) ?? 0) - (num(a.profit) ?? 0));
	const forfeit = busted.reduce((n, i) => n + (num(i.forfeit) ?? 0), 0);
	const rounds = new Set(insiders.map((i) => i.round)).size;
	const alarms = Object.entries(obj(t.notes.false_alarms)).filter((e): e is [string, number] => num(e[1]) !== null).sort((a, b) => b[1] - a[1]);
	const best = obj(t.notes.crowd_best);
	const p = points(t);
	// "ORCA product_launch by person": the company and the event the insider traded on.
	const choice = (i: Notes) => String(i.choice ?? '').split(' ').slice(0, 2).join(' ').replaceAll('_', ' ');
	return [
		`${winner(t)} was the best reader${p === null ? '' : ` with ${whole(p)}`}${behind(t)}.`,
		insiders.length
			? `Of ${count(insiders.length, 'insider')} over ${count(rounds, 'round')}, ${whole(busted.length)} ${busted.length === 1 ? 'was' : 'were'} busted${forfeit ? ` and forfeited ${whole(forfeit)} to the crowd's pot` : ''}; ${whole(away.length)} got away${away.length && num(away[0]!.profit) !== null ? `, the best with ${signed(away[0]!.profit)} on ${choice(away[0]!)}` : ''}.`
			: '',
		alarms.length && alarms[0]![1] > 0 ? `${alarms[0]![0]} raised the most false alarms, ${whole(alarms[0]![1])}.` : '',
		str(best.name) && num(best.cash) !== null ? `The crowd's top trader, ${best.name}, finished with ${whole(best.cash)} credits.` : ''
	];
}

function sandbox(t: Told): string[] {
	const cut = t.stages.slice(0, -1).flatMap((s) => s.rows.filter((r) => r.eliminated).map((r) => `${t.name(r.seat_id)} had the lowest stack after ${s.label.toLowerCase()} and was cut.`));
	const rewrite = obj(t.notes.rewrite);
	const p = points(t);
	return [
		`${winner(t)} won${p === null ? '' : ` with ${count(p, 'chip')}`}${behind(t)}.`,
		...cut,
		str(rewrite.seat) && num(rewrite.stage) !== null ? `${rewrite.seat} rewrote its brief before stage ${rewrite.stage}.` : ''
	];
}

const NARRATORS: Record<string, (t: Told) => string[]> = {
	burn_rate: burnRate,
	earnings_call: earningsCall,
	fine_print: finePrint,
	fine_print_shared: finePrintShared,
	last_call: lastCall,
	paper_trail: paperTrail,
	pick_off: pickOff,
	sandbox,
	secret_ingredient: secretIngredient,
	stop_hunt: stopHunt,
	stop_hunt_full: stopHuntFull,
	table_stakes: tableStakes,
	the_desk: theDesk,
	the_pit: thePit,
	the_squeeze: theSqueeze
};

/** What happened in the run, as sentences. Empty when the run never got as far as standings. */
export function storyOf(run: StorySource): string[] {
	let told: Told;
	try {
		told = gather(run);
	} catch {
		return [];
	}
	if (!told.ranked.length) return [];
	const narrate = NARRATORS[run.game] ?? plain;
	let sentences: string[];
	try {
		sentences = narrate(told);
	} catch {
		// A summary written by an older scenario, or cut short: say what every run can say.
		sentences = plain(told);
	}
	return sentences.filter((s) => s.trim().length > 0);
}
