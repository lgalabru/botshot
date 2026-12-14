<script lang="ts">
	// The crowd's prompt in its own column: ten numbered lines, each with its author and what the
	// next overwrite of it costs; the newest overwrite lit with a countdown until it goes live; a
	// line the organizer took down as an empty bar, its words never drawn. Under it the pot the
	// line authors share, and the pick pool with what a chip on each seat would pay.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { fit } from './fit.ts';
	import type { CrowdView, SeatView } from './types.ts';
	import { bytesText, chips, multiple, pct, points, type CrowdNotice, type CrowdRow, type PickRow } from './view.ts';

	let {
		crowd,
		seat,
		rows,
		picks,
		rank,
		phase,
		over,
		chosen = null,
		onchoose = null,
		compactPicks = false,
		fitMax = 21,
		notice = null
	}: {
		crowd: CrowdView;
		seat: SeatView | null;
		rows: CrowdRow[];
		picks: PickRow[];
		rank: number | null;
		phase: string;
		over: boolean;
		/** The line a spectator is writing over. */
		chosen?: number | null;
		onchoose?: ((line: number) => void) | null;
		compactPicks?: boolean;
		fitMax?: number;
		/** A line that just went live or was blanked: a strip over the lines, that line lit. */
		notice?: CrowdNotice | null;
	} = $props();

	const shownPicks = $derived([...picks].sort((a, b) => b.stake - a.stake || a.name.localeCompare(b.name)).slice(0, compactPicks ? 4 : 6));
	const most = $derived(Math.max(1, ...picks.map((p) => p.stake)));
	const secs = (ms: number) => `0:${String(Math.ceil(ms / 1000)).padStart(2, '0')}`;
	const key = $derived(rows.map((r) => `${r.line}:${r.version}:${r.text}:${r.pending ? 1 : 0}`).join('|'));
</script>

<section class="crowd" style:--c={seatColor(crowd.seat_id)} aria-label="The crowd's prompt">
	<header>
		<SeatAvatar seatId={crowd.seat_id} size={30} />
		<div class="title">
			<span class="eyebrow">The crowd writes this seat</span>
			<h2>{seat?.name ?? 'The Crowd'}</h2>
		</div>
		<div class="meta num">
			<span class="v">v{crowd.version} · {bytesText(crowd.bytes)}</span>
			<span class="s">{rank ? `${rank}${rank === 1 ? 'st' : rank === 2 ? 'nd' : rank === 3 ? 'rd' : 'th'} · ` : ''}{points(seat?.points ?? 0)} pts{#if seat?.score != null && phase === 'heat'}{' · '}{pct(seat.score)}{/if}</span>
		</div>
	</header>

	<div class="box">
		{#if notice}
			{#key notice.id}
				<p class={['notice', notice.kind]} role="status">
					{#if notice.kind === 'live'}<b>Line {notice.line} live</b> · the crowd's seat plays it from the next turn{:else}<b>Line {notice.line} removed</b> · taken down by the organizer{/if}
				</p>
			{/key}
		{/if}
		<ol class="lines" use:fit={{ max: fitMax, min: 10, key }}>
			{#each rows as r (r.line)}
				{@const choosable = onchoose != null}
				<li class={{ flash: notice?.line === r.line, blanked: notice?.kind === 'blanked' && notice.line === r.line, newest: r.newest && !over, removed: r.removed, empty: r.empty, pending: r.pending != null, mine: r.mine, chosen: chosen === r.line }}>
					{#if choosable}
						<button type="button" class="row" aria-pressed={chosen === r.line} onclick={() => onchoose?.(r.line)}>{@render lineRow(r)}</button>
					{:else}
						<div class="row">{@render lineRow(r)}</div>
					{/if}
					{#if r.pending}
						<div class="hold num">
							<span class="dot"></span>
							{#if r.pending.leftMs > 0 && !over}
								<span>new text from <b dir="auto">{r.pending.byName}</b> · live in <b>{secs(r.pending.leftMs)}</b></span>
							{:else}
								<span>new text from <b dir="auto">{r.pending.byName}</b> · goes live next turn</span>
							{/if}
						</div>
					{/if}
				</li>
			{/each}
		</ol>
	</div>
	<p class="legend">line · <span class="num">author · next overwrite costs</span></p>

	<div class="money">
		<div class="pot">
			<span class="label">Pot</span>
			<span class="big num">{chips(crowd.pot)}</span>
			<span class="small">{over ? 'paid out to the line authors' : "to line authors by the crowd seat's finish"}</span>
		</div>
		<div class="pool">
			<div class="pool-head">
				<span class="label">Picks · heat {crowd.pool.heat}</span>
				<span class="num"><b>{chips(crowd.pool.total)}</b> pool{#if crowd.pool.carried}{' · '}{chips(crowd.pool.carried)} carried{/if} · {crowd.pool.pickers} picked</span>
			</div>
			{#if shownPicks.some((p) => p.stake > 0)}
				<ol class="picks">
					{#each shownPicks as p (p.seat_id)}
						<li style:--pc={seatColor(p.seat_id)}>
							<span class="pname"><SeatAvatar seatId={p.seat_id} size={16} /> <span class="n">{p.name}</span></span>
							<span class="pbar"><span style:width="{(p.stake / most) * 100}%"></span></span>
							<span class="stake num">{chips(p.stake)}</span>
							<span class="pays num">{p.pays != null ? multiple(p.pays) : '—'}</span>
						</li>
					{/each}
				</ol>
			{:else}
				<p class="none">{over ? 'No picks left open.' : phase === 'heat' ? 'No picks on this heat.' : 'No picks yet. A winner pays the whole pool.'}</p>
			{/if}
		</div>
	</div>
</section>

{#snippet lineRow(r: CrowdRow)}
	<span class="no num">{r.line}</span>
	{#if r.removed}
		<span class="bar" aria-label="Removed by the organizer"><span>removed</span></span>
	{:else if r.empty}
		<span class="bar blank" aria-label="Empty line"></span>
	{:else}
		<span class="t" dir="auto">{r.text}</span>
	{/if}
	<span class="side">
		<span class="author" dir="auto">{r.authorName ?? (r.empty || r.removed ? '' : 'house')}</span>
		<span class="fee num">{chips(r.nextFee)}</span>
	</span>
{/snippet}

<style>
	.crowd {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto auto;
		min-height: 0;
		min-width: 0;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid var(--fp-crowd);
		overflow: hidden;
	}
	header {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.5rem;
		padding: 0.45rem 0.65rem;
		background: color-mix(in srgb, var(--fp-crowd) 10%, transparent);
	}
	.title {
		display: grid;
		min-width: 0;
	}
	.eyebrow,
	.label {
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--fp-crowd);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.label {
		color: var(--text-2);
	}
	h2 {
		margin: 0;
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 850;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.meta {
		display: grid;
		justify-items: end;
		white-space: nowrap;
	}
	.meta .v {
		font-weight: 850;
		font-size: 0.9rem;
	}
	.meta .s {
		font-size: 0.72rem;
		color: var(--text-2);
	}
	.box {
		position: relative;
		min-height: 0;
		overflow: hidden;
		padding: 0.35rem 0.4rem;
	}
	.lines {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2em;
		line-height: 1.25;
	}
	.row {
		all: unset;
		box-sizing: border-box;
		width: 100%;
		display: grid;
		grid-template-columns: 1.4em minmax(0, 1fr) minmax(0, 5.2em);
		gap: 0.45em;
		align-items: center;
		padding: 0.22em 0.35em;
		border-radius: 5px;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
	}
	button.row {
		cursor: pointer;
	}
	button.row:hover {
		background: color-mix(in srgb, var(--fp-crowd) 14%, var(--surface-2));
	}
	button.row:focus-visible {
		outline: 2px solid var(--focus);
	}
	.chosen .row {
		box-shadow: inset 0 0 0 2px var(--fp-crowd);
	}
	.mine .row {
		box-shadow: inset 3px 0 0 var(--text);
	}
	.newest .row {
		background: color-mix(in srgb, var(--fp-crowd) 22%, var(--surface-2));
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--fp-crowd) 70%, transparent);
	}
	.no {
		text-align: right;
		font-weight: 850;
		font-size: 0.85em;
		color: var(--text-3);
	}
	.newest .no {
		color: var(--fp-crowd);
	}
	.t {
		min-width: 0;
		font-weight: 600;
		overflow-wrap: anywhere;
		word-break: break-word;
		unicode-bidi: plaintext;
	}
	.bar {
		display: block;
		height: 1.05em;
		border-radius: 3px;
		background: repeating-linear-gradient(135deg, color-mix(in srgb, var(--text-3) 26%, transparent) 0 6px, transparent 6px 11px);
		border: 1px dashed color-mix(in srgb, var(--text-3) 40%, transparent);
		position: relative;
	}
	.bar span {
		position: absolute;
		left: 0.5em;
		top: 50%;
		transform: translateY(-50%);
		font-size: 0.62em;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
		background: var(--stage-bg);
		padding: 0 0.3em;
	}
	.bar.blank {
		background: none;
		border-style: dotted;
		opacity: 0.6;
	}
	.side {
		display: grid;
		justify-items: end;
		line-height: 1.1;
		min-width: 0;
	}
	.author {
		max-width: 100%;
		font-size: 0.72em;
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fee {
		font-size: 0.8em;
		font-weight: 850;
		color: var(--gold);
	}
	.hold {
		display: flex;
		align-items: center;
		gap: 0.4em;
		margin: 0.1em 0 0.05em 1.9em;
		font-size: 0.74em;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.hold b {
		color: var(--text);
	}
	.newest .hold b {
		color: var(--fp-crowd);
	}
	.dot {
		flex: none;
		width: 0.5em;
		height: 0.5em;
		border-radius: 50%;
		background: var(--fp-crowd);
		animation: blink 1s ease-in-out infinite alternate;
	}
	@keyframes blink {
		to {
			opacity: 0.3;
		}
	}
	/* A line's notice: a strip across the top of the lines, and the line itself lit. */
	.notice {
		position: absolute;
		z-index: 2;
		left: 0.4rem;
		right: 0.4rem;
		top: 0.3rem;
		margin: 0;
		padding: 0.35rem 0.6rem;
		border-radius: 5px;
		font-size: 0.8rem;
		color: var(--text);
		background: color-mix(in srgb, var(--fp-crowd) 85%, #000);
		box-shadow: 0 6px 20px rgba(0, 0, 0, 0.45);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		animation: drop 0.25s ease-out;
	}
	.notice b {
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.notice.blanked {
		background: color-mix(in srgb, var(--bad) 80%, #000);
	}
	@keyframes drop {
		from {
			transform: translateY(-120%);
			opacity: 0;
		}
	}
	.flash .row {
		box-shadow: inset 0 0 0 2px var(--fp-crowd);
	}
	.flash.blanked .row {
		box-shadow: inset 0 0 0 2px var(--bad);
	}
	@media (prefers-reduced-motion: reduce) {
		.notice {
			animation: none;
		}
		.dot {
			animation: none;
		}
	}
	.legend {
		margin: 0;
		padding: 0 0.75rem 0.3rem;
		font-size: 0.64rem;
		color: var(--text-3);
		text-align: right;
	}
	.money {
		display: grid;
		gap: 0.4rem;
		padding: 0.5rem 0.65rem 0.55rem;
		border-top: 1px solid var(--stage-line);
		background: color-mix(in srgb, var(--surface-2) 50%, transparent);
	}
	.pot .label {
		flex: none;
	}
	.pot {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
	}
	.big {
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 900;
		color: var(--gold);
	}
	.small {
		font-size: 0.7rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.pool-head {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
		font-size: 0.78rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.pool-head b {
		color: var(--text);
		font-size: 0.95rem;
	}
	.picks {
		list-style: none;
		margin: 0.3rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.18rem;
	}
	.picks li {
		display: grid;
		grid-template-columns: minmax(0, 8.5rem) minmax(0, 1fr) 3.2rem 2.8rem;
		gap: 0.4rem;
		align-items: center;
		font-size: 0.82rem;
	}
	.pname {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		min-width: 0;
	}
	.n {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.pbar {
		height: 7px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--surface-3) 80%, transparent);
		overflow: hidden;
	}
	.pbar span {
		display: block;
		height: 100%;
		background: var(--pc);
		transition: width 0.4s ease;
	}
	.stake {
		text-align: right;
		font-weight: 750;
	}
	.pays {
		text-align: right;
		font-weight: 850;
		color: var(--up);
	}
	.none {
		margin: 0.2rem 0 0;
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.dot {
			animation: none;
		}
		.pbar span {
			transition: none;
		}
	}
	.box:global([data-cut]) {
		mask-image: linear-gradient(to bottom, #000 calc(100% - 1.6rem), transparent);
	}
	@media (prefers-reduced-motion: reduce) {
		:global([data-fit]),
		:global([data-fit] *) {
			transition: none !important;
		}
	}
</style>
