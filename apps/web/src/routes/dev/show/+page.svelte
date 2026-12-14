<script lang="ts">
	// The show kit gallery: every component in src/lib/show with fake data, and buttons that
	// trigger the moments games use. For designing, and for checking motion and both themes.
	import { onMount } from 'svelte';
	import Banner from '#lib/show/Banner.svelte';
	import Board, { type BoardRow } from '#lib/show/Board.svelte';
	import Bracket, { type BracketRound } from '#lib/show/Bracket.svelte';
	import ChatFeed, { type ChatMessage } from '#lib/show/ChatFeed.svelte';
	import Confetti from '#lib/show/Confetti.svelte';
	import Countdown from '#lib/show/Countdown.svelte';
	import DepthChart from '#lib/show/DepthChart.svelte';
	import PriceChart from '#lib/show/PriceChart.svelte';
	import Reveal from '#lib/show/Reveal.svelte';
	import SeatAvatar from '#lib/show/SeatAvatar.svelte';
	import SeatBadge from '#lib/show/SeatBadge.svelte';
	import Sparkline from '#lib/show/Sparkline.svelte';
	import StageStrip from '#lib/show/StageStrip.svelte';
	import Stat from '#lib/show/Stat.svelte';
	import Ticker, { type TickerItem } from '#lib/show/Ticker.svelte';
	import TickNumber from '#lib/show/TickNumber.svelte';
	import { compact } from '#lib/show/format.ts';
	import type { MomentKind } from '#lib/show/moments.ts';
	import { assignSeats } from '#lib/show/seats.ts';

	const NAMES = ['Night Owls', 'Delta Force', 'Quant Pandas', 'Gamma Ray', 'Hodl Crew', 'Bid Wall', 'Spread Eagles', 'Tail Risk', 'Mean Revert', 'Black Swans', 'Alpha Dogs', 'Iron Condor'];
	const SEATS = NAMES.map((name, i) => ({ id: `seat_${(i * 7919 + 13).toString(36)}`, name }));
	// One roster on screen: twelve seats, twelve colours.
	assignSeats(SEATS.map((s) => s.id));
	const seatName = (id: string | null) => SEATS.find((s) => s.id === id)?.name ?? id ?? '';

	// --- Bracket: eight seats, the first round decided, a semi-final live ---
	let mirror = $state(true);
	const team = (i: number, won: boolean | null, health: number | null = null) => ({ seatId: SEATS[i]!.id, name: SEATS[i]!.name, seed: i + 1, won, health });
	const none = { seatId: null, name: '', seed: null, won: null };
	const bracketRounds: BracketRound[] = [
		{
			label: 'Quarter-finals',
			games: [
				{ key: 'q1', a: team(0, true), b: team(7, false), tag: 'KO' },
				{ key: 'q2', a: team(3, false), b: team(4, true), tag: 'EQ' },
				{ key: 'q3', a: team(1, true), b: team(6, false), tag: 'EQ' },
				{ key: 'q4', a: team(2, true), b: team(5, false), tag: 'KO' }
			]
		},
		{ label: 'Semi-finals', current: true, games: [{ key: 's1', a: team(0, null, 0.82), b: team(4, null, 0.31), live: true, featured: true }, { key: 's2', a: team(1, null, 0.9), b: team(2, null, 0.64), live: true }] },
		{ label: 'Final', games: [{ key: 'f', a: none, b: none }] }
	];

	// --- Board ---
	let values = $state(SEATS.slice(0, 8).map(() => 1000));
	let deltas = $state(SEATS.slice(0, 8).map(() => 0));
	let out = $state<Set<number>>(new Set());
	let winner = $state<number | null>(null);
	const rows = $derived<BoardRow[]>(
		SEATS.slice(0, 8)
			.map((s, i) => ({ seat_id: s.id, value: values[i]!, delta: deltas[i], label: values[i]!.toLocaleString('en-US'), status: (winner === i ? 'winner' : out.has(i) ? 'out' : 'in') as BoardRow['status'], rank: null as number | null }))
			.sort((a, b) => (a.status === 'out' ? 1 : 0) - (b.status === 'out' ? 1 : 0) || b.value - a.value)
			.map((r, i) => ({ ...r, rank: r.status === 'out' ? null : i + 1 }))
	);
	function shuffle() {
		for (let i = 0; i < values.length; i++) {
			if (out.has(i)) {
				deltas[i] = 0;
				continue;
			}
			const d = Math.round((Math.random() - 0.45) * 260);
			values[i] = Math.max(0, values[i]! + d);
			deltas[i] = d;
		}
	}
	function bust() {
		const alive = values.map((_, i) => i).filter((i) => !out.has(i) && i !== winner);
		if (alive.length < 2) return;
		const i = alive.reduce((lo, j) => (values[j]! < values[lo]! ? j : lo), alive[0]!);
		values[i] = 0;
		out = new Set([...out, i]);
		banner?.push({ id: `b${Date.now()}`, kind: 'eliminated', title: 'ELIMINATED', subtitle: SEATS[i]!.name, seatId: SEATS[i]!.id, ms: 2600 });
	}
	function crown() {
		const best = values.map((_, i) => i).filter((i) => !out.has(i)).reduce((hi, j) => (values[j]! > values[hi]! ? j : hi), 0);
		winner = best;
		banner?.push({ id: `w${Date.now()}`, kind: 'winner', title: 'WINNER', subtitle: SEATS[best]!.name, seatId: SEATS[best]!.id, ms: 4000 });
	}
	function resetBoard() {
		values = SEATS.slice(0, 8).map(() => 1000);
		deltas = values.map(() => 0);
		out = new Set();
		winner = null;
	}

	// --- Banner and confetti ---
	let banner = $state<ReturnType<typeof Banner> | null>(null);
	let fire = $state(0);
	const MOMENTS: { kind: MomentKind; title: string; subtitle: string }[] = [
		{ kind: 'stage', title: 'ROUND 3', subtitle: 'Stacks double, the clock halves' },
		{ kind: 'eliminated', title: 'ELIMINATED', subtitle: 'Tail Risk busts on a coin flip' },
		{ kind: 'winner', title: 'WINNER', subtitle: 'Night Owls take the table' },
		{ kind: 'ruling', title: 'RULING', subtitle: 'The judge voids the last trade' },
		{ kind: 'info', title: 'MARKET HALT', subtitle: 'Volatility pause, 30 seconds' },
		{ kind: 'alert', title: 'TIP OUT', subtitle: 'Six traders know where the price goes next' },
		{ kind: 'hit', title: 'PICKED OFF', subtitle: 'Tight quoter sold 70 into the jump: −62.30' }
	];
	let momentNo = 0;
	function moment(i: number) {
		const m = MOMENTS[i]!;
		banner?.push({ id: `m${++momentNo}`, ...m, seatId: m.kind === 'stage' || m.kind === 'info' ? null : SEATS[i]!.id, ms: 2600 });
	}

	// --- Countdown ---
	let cdMs = $state(30_000);
	let cdTotal = $state(30_000);
	let cdRunning = $state(true);
	let cdRate = $state(1);
	function setCountdown(seconds: number) {
		cdMs = seconds * 1000;
		cdTotal = seconds * 1000;
		cdRunning = true;
	}

	// --- Stage strip ---
	let stage = $state(1);
	const STAGES = ['Heat 1', 'Heat 2', 'Semi-final', 'Final'];

	// --- Reveal ---
	let revealed = $state(false);

	// --- Ticker and chat ---
	let tickerId = $state(0);
	let items = $state<TickerItem[]>([]);
	let chatId = $state(0);
	let chat = $state<ChatMessage[]>([]);
	const LINES = ['calls heads', 'goes all in', 'sells into the spike', 'cancels every order', 'doubles down', 'takes profit', 'is short the open'];
	const CHAT = ['gg', 'that was a bluff', 'all in, no fear', 'whoever is spoofing the book: we see you', 'heads never fails', 'this market is cursed', 'nice fill'];
	const pick = <T,>(xs: readonly T[]) => xs[Math.floor(Math.random() * xs.length)]!;
	function addTicker() {
		const s = pick(SEATS);
		items = [...items, { id: ++tickerId, kind: pick(['trade', 'call', 'fill', 'note']), text: `${s.name} ${pick(LINES)}`, seat_id: s.id, at_ms: tickerId * 4100 }].slice(-40);
	}
	function addChat() {
		const s = pick(SEATS);
		chat = [...chat, { id: ++chatId, seat_id: s.id, from: s.name, text: pick(CHAT), at_ms: chatId * 3700 }].slice(-40);
	}

	// --- Charts ---
	let t = 0;
	let priceA = $state<[number, number][]>([]);
	let priceB = $state<[number, number][]>([]);
	let bids = $state<[number, number][]>([]);
	let asks = $state<[number, number][]>([]);
	let spark = $state<number[]>([]);
	let statValue = $state(10_000);
	let statDelta = $state(0);
	function step() {
		t += 1000;
		const a = (priceA.at(-1)?.[1] ?? 100) * (1 + (Math.random() - 0.49) * 0.01);
		const b = (priceB.at(-1)?.[1] ?? 100) * (1 + (Math.random() - 0.5) * 0.014);
		priceA = [...priceA, [t, a] as [number, number]].slice(-180);
		priceB = [...priceB, [t, b] as [number, number]].slice(-180);
		const mid = a;
		bids = Array.from({ length: 14 }, (_, i) => [mid - 0.05 - i * 0.08, 5 + Math.random() * 30 + i * 2] as [number, number]);
		asks = Array.from({ length: 14 }, (_, i) => [mid + 0.05 + i * 0.08, 5 + Math.random() * 30 + i * 2] as [number, number]);
		statDelta = Math.round((Math.random() - 0.45) * 400);
		statValue += statDelta;
		spark = [...spark, statValue].slice(-40);
	}

	let auto = $state(true);
	onMount(() => {
		for (let i = 0; i < 60; i++) step();
		for (let i = 0; i < 6; i++) addTicker(), addChat();
		const timer = setInterval(() => {
			if (!auto) return;
			step();
			if (Math.random() < 0.5) shuffle();
			if (Math.random() < 0.35) addTicker();
			if (Math.random() < 0.25) addChat();
		}, 1200);
		return () => clearInterval(timer);
	});
</script>

<svelte:head><title>Show kit · botshot</title></svelte:head>

<div class="page wide">
	<header class="head">
		<div>
			<div class="tiny muted">Developer</div>
			<h1>Show kit</h1>
			<p class="muted small">Every component in <code>src/lib/show/</code> with fake data. Motion follows your system’s reduced-motion setting.</p>
		</div>
		<label class="row small"><input type="checkbox" bind:checked={auto} /> Live data</label>
	</header>

	<div class="stage">
		<Banner bind:this={banner} onshow={(m) => m.kind === 'winner' && fire++} />
		<Confetti {fire} />

		<section class="panel span3" aria-labelledby="h-moments">
			<h2 id="h-moments">Moments</h2>
			<div class="row wrap">
				{#each MOMENTS as m, i (m.kind)}
					<button class="small" onclick={() => moment(i)}>{m.title.toLowerCase()}</button>
				{/each}
				<button class="small" onclick={() => fire++}>Confetti</button>
				<button class="small ghost" onclick={() => banner?.clear()}>Clear queue</button>
			</div>
			<p class="tiny muted">Banners queue: press several at once and they play in turn; a winner is never dropped.</p>
		</section>

		<section class="panel" aria-labelledby="h-board">
			<div class="spread"><h2 id="h-board">Board</h2></div>
			<Board {rows} seatName={(id) => seatName(id)} mySeatId={SEATS[2]!.id} valueLabel="Chips" title="Standings" />
			<div class="row wrap">
				<button class="small" onclick={shuffle}>Shuffle</button>
				<button class="small" onclick={bust}>Bust the last</button>
				<button class="small" onclick={crown}>Crown the leader</button>
				<button class="small ghost" onclick={resetBoard}>Reset</button>
			</div>
		</section>

		<section class="panel" aria-labelledby="h-clock">
			<h2 id="h-clock">Countdown and stages</h2>
			<div class="clocks">
				<Countdown ms={cdMs} total={cdTotal} label="Round" running={cdRunning} rate={cdRate} size={150} />
				<Countdown ms={cdMs} total={cdTotal} label="Small" running={cdRunning} rate={cdRate} size={72} />
			</div>
			<div class="row wrap">
				<button class="small" onclick={() => setCountdown(30)}>30 s</button>
				<button class="small" onclick={() => setCountdown(8)}>8 s (urgent)</button>
				<button class="small" onclick={() => (cdRunning = !cdRunning)}>{cdRunning ? 'Pause' : 'Run'}</button>
				<label class="small row">Rate
					<select bind:value={cdRate}>{#each [1, 2, 4, 8] as r (r)}<option value={r}>{r}×</option>{/each}</select>
				</label>
			</div>
			<StageStrip count={STAGES.length} current={stage} names={STAGES} phase="running" />
			<div class="row">
				<button class="small" onclick={() => (stage = Math.max(0, stage - 1))} aria-label="Previous stage">←</button>
				<button class="small" onclick={() => (stage = Math.min(STAGES.length - 1, stage + 1))} aria-label="Next stage">→</button>
			</div>
		</section>

		<section class="panel" aria-labelledby="h-stats">
			<h2 id="h-stats">Stats and numbers</h2>
			<div class="stats">
				<Stat label="Bankroll" value={statValue} delta={statDelta} format={(n) => `$${compact(n)}`} deltaFormat={(n) => `$${compact(n)}`} spark={spark} size="lg" />
				<Stat label="Calls" value={tickerId} size="md" />
				<Stat label="Crowd" value={1284 + chatId} size="sm" />
			</div>
			<div class="row">
				<span class="big"><TickNumber value={statValue} format={(n) => Math.round(n).toLocaleString('en-US')} /></span>
				<Sparkline values={spark} width={160} height={36} label="Bankroll trend" />
			</div>
		</section>

		<section class="panel" aria-labelledby="h-seats">
			<h2 id="h-seats">Seats</h2>
			<p class="tiny muted">The colour and glyph come from the seat id, so a seat looks the same on every screen.</p>
			<div class="avatars">
				{#each SEATS as s, i (s.id)}<SeatAvatar seatId={s.id} name={s.name} size={40} out={i === 9} ring={i === 0} />{/each}
			</div>
			<div class="badges">
				{#each SEATS.slice(0, 4) as s, i (s.id)}<SeatBadge seatId={s.id} name={s.name} sub={i === 1 ? 'house' : `${900 + i * 77} chips`} you={i === 2} out={i === 3} />{/each}
			</div>
		</section>

		<section class="panel" aria-labelledby="h-reveal">
			<h2 id="h-reveal">Reveal</h2>
			<div class="row">
				{#each SEATS.slice(0, 3) as s, i (s.id)}
					<Reveal {revealed} label={`${s.name}'s call`} width="6.5rem" height="8.5rem">
						<div class="face"><SeatAvatar seatId={s.id} name={s.name} size={30} /><strong>{i === 1 ? 'TAILS' : 'HEADS'}</strong></div>
					</Reveal>
				{/each}
			</div>
			<button class="small" onclick={() => (revealed = !revealed)}>{revealed ? 'Hide' : 'Reveal'}</button>
		</section>

		<section class="panel" aria-labelledby="h-ticker">
			<h2 id="h-ticker">Ticker</h2>
			<Ticker {items} mode="log" limit={8} label="Event log" />
			<button class="small" onclick={addTicker}>Add an event</button>
		</section>

		<section class="panel" aria-labelledby="h-chat">
			<h2 id="h-chat">Chat</h2>
			<ChatFeed messages={chat} mySeatId={SEATS[2]!.id} limit={8} />
			<button class="small" onclick={addChat}>Add a message</button>
		</section>

		<section class="panel span2" aria-labelledby="h-price">
			<h2 id="h-price">Price chart</h2>
			<PriceChart label="Two markets" height={240} lines={[{ label: 'SOL', points: priceA, color: 'var(--seat-0)', fill: true }, { label: 'BTC', points: priceB, color: 'var(--seat-3)' }]} yFormat={(v) => v.toFixed(2)} />
		</section>

		<section class="panel" aria-labelledby="h-depth">
			<h2 id="h-depth">Depth chart</h2>
			<DepthChart {bids} {asks} height={220} label="Order book depth" />
		</section>

		<section class="panel span3" aria-labelledby="h-bracket">
			<div class="spread">
				<h2 id="h-bracket">Bracket</h2>
				<label class="small"><input type="checkbox" bind:checked={mirror} /> Two halves facing the final</label>
			</div>
			<Bracket rounds={bracketRounds} {mirror} />
		</section>

		<section class="panel span3" aria-labelledby="h-crawl">
			<h2 id="h-crawl">Crawl</h2>
			<Ticker {items} mode="crawl" label="Crawl" />
		</section>
	</div>
</div>

<style>
	.wide {
		max-width: 1400px;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: 1rem;
		margin-bottom: 1rem;
	}
	.stage {
		position: relative;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(22rem, 1fr));
		gap: 1rem;
		padding: 1rem;
		border-radius: var(--radius);
		background: var(--stage-bg);
		min-height: 600px;
	}
	.panel {
		display: grid;
		gap: 0.7rem;
		align-content: start;
		padding: 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.panel h2 {
		margin: 0;
		font-size: 0.8rem;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.span2 {
		grid-column: span 2;
	}
	.span3 {
		grid-column: 1 / -1;
	}
	@media (max-width: 760px) {
		.span2 {
			grid-column: auto;
		}
	}
	.wrap {
		flex-wrap: wrap;
	}
	.clocks {
		display: flex;
		align-items: center;
		gap: 1.5rem;
	}
	.stats {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.8rem;
	}
	.stats > :global(:first-child) {
		grid-column: 1 / -1;
	}
	.big {
		font: 800 2rem/1 var(--display);
		font-variant-numeric: tabular-nums;
	}
	.avatars {
		display: flex;
		flex-wrap: wrap;
		gap: 0.45rem;
	}
	.badges {
		display: grid;
		gap: 0.5rem;
	}
	.face {
		display: grid;
		place-items: center;
		gap: 0.4rem;
		height: 100%;
		font-family: var(--display);
		letter-spacing: 0.08em;
	}
	.face strong {
		font-size: 1rem;
	}
</style>
