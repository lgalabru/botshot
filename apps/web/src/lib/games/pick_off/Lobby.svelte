<script lang="ts">
	// Before the market opens: the format in three lines, every maker with its model file's size
	// against the cap and its digest, and the rules in numbers: the length, the jumps and their
	// tips, the flow bonus, and what one person may trade.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { credits, kib, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	$effect(() => assignSeats(seats.map((s) => s.id)));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Teams are uploading their makers.',
		locked: 'Makers are locked and their digests recorded. The market opens when the organizer starts the clock.'
	};
	const cap = $derived(settings.model_cap_bytes);
	const rows = $derived(
		seats.map((s) => {
			const e = entryOf(s.id);
			const file = e?.files.find((f) => f.slot === 'maker') ?? null;
			const house = e?.house_id ? (game?.house.find((h) => h.id === e.house_id) ?? null) : null;
			return { seat: s, entry: e ?? null, file, house, failed: e?.check.status === 'failed' };
		})
	);
	const largest = $derived(Math.max(cap / 4, ...rows.map((r) => r.file?.bytes ?? 0)));
	const tradingS = $derived(settings.duration_s - settings.warmup_s);
	const jumps = $derived(Math.max(1, Math.round(tradingS / settings.jump_every_s)));
</script>

<section class="lobby" style:--po="#2f9e8f">
	<header class="hero">
		<div class="eyebrow">Format {game?.number ?? 3} · {game?.name ?? 'Pick-Off'}</div>
		<h2>{game?.tagline ?? 'Models make markets and the audience is the order flow.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>The makers are the market.</b> Each team's model quotes a bid and an ask for PICK every step. There is no other liquidity: everyone else trades against them.</li>
		<li><b>Some of the crowd know.</b> PICK jumps about every {settings.jump_every_s} s at secret times. {settings.tip_lead_s} s before each jump a few traders are tipped which way. A maker that spots their flow pulls back; one that does not is picked off.</li>
		<li><b>Score = profit + flow bonus.</b> Every {settings.bonus_window_s} s a bonus of {credits(settings.flow_pool)} is shared by the lots each maker traded with the crowd, at most {settings.count_cap} a trader. People rank on what they take from the makers.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The makers <span class="muted">{seats.length} {seats.length === 1 ? 'team' : 'teams'} · {settings.maker_cash.toLocaleString('en-US')} credits and ±{settings.max_inventory} lots each · files up to {kib(cap)}</span></h3>
			<ol class={['makers', { two: rows.length > 6 }]}>
				{#each rows as r (r.seat.id)}
					<li style:--c={seatColor(r.seat.id)} class={{ failed: r.failed }}>
						<SeatAvatar seatId={r.seat.id} size={30} />
						<span class="nm">
							<b title={r.seat.name}>{r.seat.name}</b>
							<small>
								{#if r.house}built-in: {r.house.label}{:else if r.file}{r.entry?.check.status === 'passed' ? 'model passed its check' : r.failed ? 'model failed its check' : 'checking…'}{:else}no model yet{/if}{#if r.file}<code class="dg2"> · {r.file.digest.slice(0, 8)}</code>{/if}
							</small>
						</span>
						<span class="size">
							{#if r.file}
								<span class="bar"><i style:width="{Math.min(100, (r.file.bytes / largest) * 100)}%"></i></span>
								<span class="b num">{kib(r.file.bytes)}</span>
							{:else if r.house}
								<span class="b muted">built in</span>
							{:else}
								<span class="b muted">—</span>
							{/if}
						</span>
						<code class="dg" title={r.file?.digest ?? ''}>{r.file ? r.file.digest.slice(0, 12) : r.house ? 'house' : ''}</code>
					</li>
				{:else}
					<p class="none">No teams yet.</p>
				{/each}
			</ol>
			<p class="tiny muted">A built-in maker's size shows on the board once the market opens.</p>
		</section>

		<section class="panel facts">
			<h3>The market</h3>
			<dl>
				<div><dt>Length</dt><dd class="num">{showClock(settings.warmup_s * 1000)} warm-up, then {showClock(tradingS * 1000)} of trading</dd></div>
				<div><dt>PICK opens at</dt><dd class="num">{settings.start_ref.toFixed(2)}, one tick a cent</dd></div>
				<div><dt>Jumps</dt><dd class="num">about {jumps}, each {settings.jump_min_pct}–{settings.jump_max_pct} %, at secret times</dd></div>
				<div><dt>Tips</dt><dd class="num">{settings.tip_lead_s} s ahead, to about {Math.round(settings.tip_share * 100)} % of active traders (at least {settings.tip_min})</dd></div>
				<div><dt>Flow bonus</dt><dd class="num">{credits(settings.flow_pool)} every {settings.bonus_window_s} s</dd></div>
				<div><dt>You, in the crowd</dt><dd class="num">{settings.crowd_start.toLocaleString('en-US')} credits · {settings.crowd_max_order} lots an order · ±{settings.crowd_max_position} at most · one order every {settings.crowd_cooldown_ms / 1000} s</dd></div>
				<div><dt>Backfill</dt><dd class="num">up to {settings.backfill_target} bots keep trading when the crowd is thin</dd></div>
			</dl>
		</section>
	</div>
</section>

<style>
	.lobby {
		display: grid;
		gap: 1rem;
		padding: 1.2rem;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 70% at 0% 0%, color-mix(in srgb, var(--po) 14%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		min-height: 100%;
		align-content: start;
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--po);
	}
	.hero h2 {
		margin: 0.2rem 0;
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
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
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		font-size: 0.92rem;
		color: var(--text-2);
	}
	.rules b {
		display: block;
		margin-bottom: 0.2rem;
		font-size: 1.05rem;
		color: var(--text);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr);
		gap: 0.8rem;
		align-items: start;
	}
	.panel {
		display: grid;
		gap: 0.6rem;
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	h3 .muted {
		margin-left: 0.4rem;
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
	}
	.makers {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.makers li {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) minmax(0, 13rem) 7.5rem;
		align-items: center;
		gap: 0.7rem;
		padding: 0.4rem 0.6rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--c) 7%, var(--stage-bg));
		border-left: 4px solid var(--c);
	}
	.makers li.failed {
		background: color-mix(in srgb, var(--bad) 12%, var(--stage-bg));
	}
	.nm {
		display: grid;
		min-width: 0;
	}
	.nm b {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm small {
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.failed .nm small {
		color: var(--bad);
	}
	.size {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 4.6rem;
		align-items: center;
		gap: 0.5rem;
	}
	.bar {
		height: 9px;
		border-radius: 5px;
		background: color-mix(in srgb, var(--text-3) 18%, transparent);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		border-radius: 5px;
		background: var(--c);
	}
	.b {
		grid-column: 2;
		text-align: right;
		font-weight: 800;
		white-space: nowrap;
	}
	.dg {
		font-size: 0.75rem;
		color: var(--text-3);
		text-align: right;
	}
	.none {
		color: var(--text-3);
	}
	/* Past six makers the list takes two columns so a full field fits on one screen; the
	   digest moves under the name. */
	.dg2 {
		display: none;
		font-size: 0.7rem;
	}
	.makers.two {
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	.makers.two li {
		grid-template-columns: auto minmax(0, 1fr) minmax(0, 7rem);
		gap: 0.55rem;
	}
	.makers.two .size {
		grid-template-columns: minmax(0, 1fr);
		gap: 0.2rem;
	}
	.makers.two .size .b {
		grid-column: 1;
		grid-row: 1;
	}
	.makers.two .dg {
		display: none;
	}
	.makers.two .dg2 {
		display: inline;
	}
	.nm small {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.4rem;
	}
	dl div {
		display: grid;
		grid-template-columns: 9rem minmax(0, 1fr);
		gap: 0.6rem;
		padding-bottom: 0.35rem;
		border-bottom: 1px solid var(--stage-line);
	}
	dt {
		font-weight: 700;
		color: var(--text-2);
	}
	dd {
		margin: 0;
	}
	.muted {
		color: var(--text-3);
	}
	@media (max-width: 900px) {
		.rules,
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.makers li {
			grid-template-columns: auto minmax(0, 1fr) 5rem;
		}
		.size .bar,
		.dg {
			display: none;
		}
		.size {
			grid-template-columns: 1fr;
		}
		.b {
			grid-column: 1;
		}
	}
</style>
