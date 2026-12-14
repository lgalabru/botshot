<script lang="ts">
	// Before the first stage: the format in three lines, the bracket with every seat and how it
	// plays (house desk head or brief), and the catalogue of stock agents with their wages, the
	// fees and the clock.
	import type { ModuleEntry } from '../../api/types.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import Bracket from './Bracket.svelte';
	import { bracket, credits, plural, readSettings, ROLE_HINT, ROLE_SHORT, ROLE_WORDS, ROLES } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const stages = $derived(bracket({ ...match, stage_count: seats.length > 4 ? 3 : 1 }, null));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const summary = (id: string, house: boolean) => {
		const e = entryOf(id);
		if (e?.house_id) return `House: ${game?.house.find((x) => x.id === e.house_id)?.label ?? e.house_id}`;
		return e?.summary ?? (house ? 'house desk head' : 'no entry yet');
	};
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Seats are filling up.',
		locked: 'Entries are locked. Semi-final tables are drawn when the clock starts.'
	};
	const wage = (r: string) => Number(match.settings[`wage_${r}`] ?? { maker: 30, trend: 30, arb: 50, scout: 100 }[r]) * settings.tempo;
	const fee = (k: string, d: number) => Number(match.settings[`fee_${k}`] ?? d);
	const mins = (s: number) => (s >= 60 ? `${Math.round(s / 6) / 10} min` : `${s} s`);
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format 8 · {game?.name ?? 'The Desk'}</div>
		<h2>{game?.tagline ?? 'Hire the swarm. Pay the wages. Beat the other desks.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>Four desks, one exchange.</b> Each desk starts with {credits(settings.start_treasury)} and hires stock trading agents into twelve markets. Every agent draws a wage; every order costs a fee.</li>
		<li><b>The market changes on a schedule.</b> Halts, gaps, listings, turning trends and pairs that come apart, sealed before the stage starts. Everyone is warned {settings.public_lead_s} s ahead; a scout warns its own desk {settings.scout_lead_s} s ahead.</li>
		<li><b>A person can take the desk.</b> A house desk head runs each desk from its brief; the seat's person can take the console at any moment and give orders live. The richest desk at the bell wins.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The bracket <span class="muted">{plural(seats.length, 'seat')} · {seats.length > 4 ? 'two semi-finals, top two of each to the final' : 'one table'} · empty places go to house desks</span></h3>
			{#if seats.length}
				<ul class="seats">
					{#each seats as s (s.id)}
						<li style:--c={seatColor(s.id)}>
							<SeatAvatar seatId={s.id} size={26} />
							<span class="name" title={s.name}>{s.name}</span>
							<span class="policy" title={summary(s.id, s.kind === 'house')}>{summary(s.id, s.kind === 'house')}</span>
						</li>
					{/each}
				</ul>
				<Bracket {stages} compact />
			{:else}
				<p class="muted">No seats yet.</p>
			{/if}
		</section>

		<section class="panel side">
			<h3>The catalogue <span class="muted">wage a minute on the show clock</span></h3>
			<ul class="roles">
				{#each ROLES as r (r)}
					<li class={r}><span class="chip">{ROLE_SHORT[r]}</span><b>{ROLE_WORDS[r]}</b><span class="hint">{ROLE_HINT[r]}</span><span class="num w">{credits(wage(r))}</span></li>
				{/each}
			</ul>
			<table>
				<tbody>
					<tr><td>Hire · move</td><td class="r num">{credits(fee('hire', 100))} · {credits(fee('move', 100))}</td></tr>
					<tr><td>Fund · withdraw · recall</td><td class="r num">{credits(fee('fund', 50))} · {credits(fee('withdraw', 50))} · {credits(fee('recall', 50))}</td></tr>
					<tr><td>Capital per agent</td><td class="r num">{credits(settings.min_capital)} to {credits(settings.max_capital)}</td></tr>
					<tr><td>Agents at once</td><td class="r num">{settings.max_agents} · {settings.max_per_role} a role · {settings.max_scouts} {settings.max_scouts === 1 ? 'scout' : 'scouts'}</td></tr>
					<tr><td>A stage</td><td class="r num">{mins(settings.setup_s)} hiring, then {mins(settings.semi_s)} trading{seats.length > 4 ? ` (final ${mins(settings.final_s)})` : ''}</td></tr>
				</tbody>
			</table>
		</section>
	</div>
</section>

<style>
	.lobby {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 0.9rem;
		height: 100%;
		min-height: 0;
		padding: 1.2rem 1.5rem;
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, #3fa7d6 16%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
		overflow: hidden;
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #5cc0ea;
	}
	h2 {
		margin: 0.2rem 0;
		font-family: var(--display);
		font-size: 2.2rem;
		line-height: 1.1;
	}
	.hero p {
		margin: 0;
		color: var(--text-2);
	}
	.rules {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.8rem;
	}
	.rules li {
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid #3fa7d6;
		color: var(--text-2);
		font-size: 0.92rem;
		line-height: 1.45;
	}
	.rules b {
		display: block;
		color: var(--text);
		font-size: 1.05rem;
		margin-bottom: 0.2rem;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr);
		gap: 0.9rem;
		min-height: 0;
	}
	.panel {
		display: grid;
		align-content: start;
		gap: 0.6rem;
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.74rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	h3 .muted {
		margin-left: 0.4rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.3rem 0.8rem;
	}
	.seats li {
		display: grid;
		grid-template-columns: auto minmax(0, max-content) minmax(4rem, 1fr);
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
	}
	.name {
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--c);
	}
	.policy {
		font-size: 0.75rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.roles {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.roles li {
		display: grid;
		grid-template-columns: 2rem 3.6rem minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.88rem;
	}
	.chip {
		display: grid;
		place-items: center;
		height: 1.3rem;
		border-radius: 4px;
		font-size: 0.66rem;
		font-weight: 900;
		color: #0b0e13;
		background: var(--rc);
	}
	.maker {
		--rc: #5fc4a8;
	}
	.trend {
		--rc: #f2c037;
	}
	.arb {
		--rc: #7aa7ff;
	}
	.scout {
		--rc: #c9a3ff;
	}
	.hint {
		font-size: 0.76rem;
		color: var(--text-3);
	}
	.w {
		font-weight: 800;
	}
	table {
		width: 100%;
		font-size: 0.86rem;
	}
	.r {
		text-align: right;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (max-width: 900px) {
		.rules,
		.cols,
		.seats {
			grid-template-columns: minmax(0, 1fr);
		}
		.lobby {
			height: auto;
		}
	}
</style>
