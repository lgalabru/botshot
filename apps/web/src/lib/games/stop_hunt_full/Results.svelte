<script lang="ts">
	// The result: the champion and its road, the whole bracket as it was played, every match of
	// every round with how it was decided, the equities, the knockout and what each Hunter spent,
	// then the standings and each round in numbers.
	import Bracket, { type BracketRound } from '../../show/Bracket.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { BY_SHORT, BY_WORDS, SPENT_WORDS, chips, credits, pct, readSettings, readSummary, resultMatches, roundName, stepClock } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const settings = $derived(readSettings(match.settings));
	const played = $derived(match.module_results.filter((r) => !r.voided));
	const rounds = $derived(played.map((r) => ({ result: r, summary: readSummary(r.summary), matches: resultMatches(r) })));
	const total = $derived(Math.max(played.length, match.stage_count));
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : 'bye');
	$effect(() => assignSeats(match.seats.map((s) => s.id)));
	const champ = $derived(rounds.at(-1)?.summary.champion ?? null);
	const road = $derived(
		champ
			? rounds.map((r, i) => {
					const m = r.matches.find((x) => x.winner?.seat_id === champ);
					return { round: roundName(i + 1, total), opp: m?.loser?.seat_id ?? null, by: m?.by ?? null, step: m?.step ?? null };
				})
			: []
	);
	const standings = $derived([...match.standings].filter((s) => s.ranked).sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99)));
	const bracket = $derived.by((): BracketRound[] =>
		rounds.map((r, i) => ({
			label: roundName(i + 1, total),
			games: r.matches.map((m) => {
				const team = (side: typeof m.winner, won: boolean) => ({
					seatId: side?.seat_id ?? null,
					name: name(side?.seat_id ?? null),
					seed: null,
					won: side ? won : null,
					bye: !side,
					mine: !!mySeatId && side?.seat_id === mySeatId
				});
				return { key: `${i}-${m.match}`, a: team(m.winner, true), b: team(m.loser, false), tag: m.by ? BY_SHORT[m.by] : null };
			})
		}))
	);
	const how = (by: string | null, step: number | null) => {
		if (!by) return '';
		const w = BY_WORDS[by as keyof typeof BY_WORDS] ?? by;
		return (by === 'knockout' || by === 'double_knockout') && step != null ? `${w} at ${stepClock(step, settings.step_ms)}` : w;
	};
</script>

<section class="results" aria-label="Result">
	{#if champ}
		<div class="champ" style:--c={seatColor(champ)}>
			<SeatAvatar seatId={champ} size={56} ring />
			<div>
				<div class="kicker">Champion</div>
				<h2>{name(champ)}</h2>
				<p class="road">
					{#each road as r, i (i)}
						<span>{r.round}: {r.opp ? `beat ${name(r.opp)}` : 'a bye'}{r.by && r.by !== 'bye' ? ` · ${how(r.by, r.step).toLowerCase()}` : ''}</span>
					{/each}
				</p>
			</div>
			{#if download}<button class="small" onclick={download}>Download the record</button>{/if}
		</div>
	{:else if !played.length}
		<p class="muted">No round has finished yet.</p>
	{/if}

	{#if bracket.length}
		<div class={['bracket', { big: bracket[0].games.length > 4 }]}><Bracket rounds={bracket} champion={champ ? { seatId: champ, name: name(champ) } : null} dense={bracket[0].games.length > 4} /></div>
	{/if}

	{#each rounds as r, i (r.result.stage)}
		<section class="round" aria-label={roundName(i + 1, total)}>
			<header>
				<h3>{roundName(i + 1, total)}</h3>
				<span class="small muted num">
					{r.summary.matches} match{r.summary.matches === 1 ? '' : 'es'}
					{#each Object.entries(r.summary.by).filter(([, n]) => n) as [by, n] (by)} · {n} {BY_WORDS[by as keyof typeof BY_WORDS].toLowerCase()}{/each}
					· {r.summary.hunters_spent} Hunter{r.summary.hunters_spent === 1 ? '' : 's'} spent
					{#if r.summary.mean_ko_step != null}· knockouts at {stepClock(r.summary.mean_ko_step, settings.step_ms)} on average{/if}
					· {r.summary.crowd.pickers} picking, {chips(r.summary.crowd.staked)} staked, {chips(r.summary.crowd.paid_out)} paid
					{#if !r.summary.ledger_ok}· <b class="bad">ledger out of balance</b>{/if}
				</span>
			</header>
			<div class="matches">
				{#each r.matches as m (m.match)}
					<div class="m">
						<div class="mh"><span class="num">Match {m.match}</span><b>{how(m.by, m.step)}</b></div>
						{#each [m.winner, m.loser] as side, j (j)}
							{#if side}
								{@const d = side.detail}
								<div class={['side', { won: j === 0, mine: side.seat_id === mySeatId }]} style:--c={seatColor(side.seat_id)}>
									<SeatAvatar seatId={side.seat_id} size={22} out={j === 1} />
									<span class="nm"><b title={name(side.seat_id)}>{name(side.seat_id)}</b><small class="muted">{side.headline}</small></span>
									<span class="eq num">{d.equity != null ? credits(d.equity) : '—'}</span>
									<span class="dt small muted num">
										{#if d.min_health != null}low {pct(d.min_health)}{/if}
										{#if d.bleed_paid}· bleed {credits(d.bleed_paid)}{/if}
										{#if d.hunter}· Hunter used {chips(d.hunter.notional_used)}{d.hunter.spent ? `, ${SPENT_WORDS[d.hunter.spent.cause]}` : ''}{/if}
										{#if d.knockout}· liquidated at step {d.knockout.step}, equity {credits(d.knockout.equity)} under {credits(d.knockout.maintenance)}{/if}
									</span>
								</div>
							{:else}
								<div class="side bye"><span class="muted small">bye</span></div>
							{/if}
						{/each}
					</div>
				{/each}
			</div>
		</section>
	{/each}

	{#if standings.length}
		<section class="standings" aria-label="Standings">
			<h3>Standings</h3>
			<ol>
				{#each standings as s (s.seat_id)}
					<li class={{ mine: s.seat_id === mySeatId }} style:--c={seatColor(s.seat_id)}>
						<span class="rk num">{s.rank}</span>
						<SeatAvatar seatId={s.seat_id} size={20} out={s.eliminated} />
						<span class="sn" title={name(s.seat_id)}>{name(s.seat_id)}</span>
						<span class="small muted num">{s.points} round{s.points === 1 ? '' : 's'} won</span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}
</section>

<style>
	.results {
		display: grid;
		gap: 1.2rem;
		min-width: 0;
	}
	.champ {
		display: flex;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
		padding: 1rem 1.2rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--c) 18%, var(--surface)), var(--surface) 60%);
		border: 1px solid var(--border);
		border-left: 5px solid var(--c);
	}
	.champ > div {
		flex: 1 1 18rem;
		min-width: 0;
	}
	.kicker {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--warn);
	}
	h2 {
		margin: 0;
		font-size: 1.9rem;
		overflow-wrap: anywhere;
	}
	.road {
		margin: 0.2rem 0 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.2rem 1rem;
		color: var(--text-2);
		font-size: 0.9rem;
	}
	.bracket {
		height: 22rem;
		padding: 0.6rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		overflow: hidden;
	}
	/* Sixteen teams: sixteen rows in the first column. */
	.bracket.big {
		height: 31rem;
	}
	.round {
		display: grid;
		gap: 0.5rem;
	}
	.round header {
		display: flex;
		align-items: baseline;
		gap: 0.8rem;
		flex-wrap: wrap;
	}
	h3 {
		margin: 0;
	}
	.bad {
		color: var(--bad);
	}
	.matches {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 24rem), 1fr));
		gap: 0.6rem;
	}
	.m {
		display: grid;
		gap: 0.35rem;
		padding: 0.6rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.mh {
		display: flex;
		justify-content: space-between;
		gap: 0.6rem;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.mh b {
		color: var(--text);
	}
	.side {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-areas: 'av nm eq' 'dt dt dt';
		align-items: center;
		column-gap: 0.5rem;
		padding: 0.35rem 0.5rem;
		border-radius: 6px;
		border-left: 3px solid var(--c);
		background: var(--surface-2);
	}
	.side.won {
		background: color-mix(in srgb, var(--good) 10%, var(--surface-2));
	}
	.side.mine {
		outline: 1px solid var(--accent);
	}
	.side > :global(:first-child) {
		grid-area: av;
	}
	.nm {
		grid-area: nm;
		display: grid;
		min-width: 0;
	}
	.nm b,
	.nm small {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.eq {
		grid-area: eq;
		font-weight: 800;
	}
	.dt {
		grid-area: dt;
		overflow-wrap: anywhere;
	}
	.standings ol {
		list-style: none;
		margin: 0.4rem 0 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 16rem), 1fr));
		gap: 0.35rem;
	}
	.standings li {
		display: grid;
		grid-template-columns: 1.6rem auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.5rem;
		padding: 0.35rem 0.5rem;
		border-radius: 6px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-left: 3px solid var(--c);
	}
	.standings li.mine {
		outline: 1px solid var(--accent);
	}
	.rk {
		font-weight: 900;
		text-align: center;
	}
	.standings .sn {
		display: block;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-weight: 700;
	}
	@media (max-width: 560px) {
		.bracket,
		.bracket.big {
			height: auto;
			overflow-x: auto;
		}
	}
</style>
