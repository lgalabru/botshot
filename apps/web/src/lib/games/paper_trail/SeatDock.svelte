<script lang="ts">
	// A team's own reader: its case file as a strip of all 256 values (the answer as a map, the
	// reserved values, the notes shaded by sign and size), its last call and its timing.
	import MiniMap from './MiniMap.svelte';
	import type { PtPublic, SeatMine, SeatView } from './types.ts';
	import { decodeFile, kib, noteShade, ordinal, prob, scoreText } from './view.ts';

	let { mine, seat, pub, deadlineMs }: { mine: SeatMine; seat: SeatView | null; pub: PtPublic; deadlineMs: number } = $props();

	const values = $derived(seat ? decodeFile(seat.file) : []);
	const notes = $derived(values.slice(48));
	const rank = $derived(pub.board.find((b) => b.seat_id === mine.seat_id)?.rank ?? null);
	const micros = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)} ms` : `${n} µs`);
	const statusWords: Record<string, string> = { ok: 'answered in time', late: 'late: the file before it stands', invalid: 'invalid: a value was not a number', failed: 'failed: the file before it stands', dark: 'dark: reads the prior' };
</script>

<section class="dock" aria-label="Your reader">
	<header>
		<h3>Your reader{seat ? ` · ${seat.name}` : ''}</h3>
		{#if seat}<span class="num muted">{kib(seat.bytes)} · {rank ? `${ordinal(rank)} · ` : ''}{scoreText(seat.score)}</span>{/if}
	</header>
	{#if seat}
		<div class="body">
			<div class="answer">
				<span class="label">Answer · values 0–41</span>
				<MiniMap heat={seat.heat} prior={pub.prior} line={pub.threshold} cell={16} label="Your answer as a map" />
				<span class="tiny muted num">{pub.companies.length} companies × 7 outcomes · line {prob(pub.threshold)}</span>
			</div>
			<div class="file">
				<span class="label">Case file · all 256 values, notes included</span>
				<div class="strip" role="img" aria-label="The 256 values of your case file">
					{#each values as v, i (i)}
						<i class={i < 42 ? 'a' : i < 48 ? 'r' : 'n'} style:--v={i < 42 ? Math.min(1, Math.max(0, v)) : noteShade(v)} title="{i}: {Number.isFinite(v) ? v.toPrecision(4) : v}"></i>
					{/each}
				</div>
				<span class="tiny muted">blue · answer &nbsp; grey · reserved &nbsp; green / red · notes by sign, {notes.filter((v) => v !== 0).length} of {notes.length} in use</span>
			</div>
			<dl class="num">
				<div><dt>Last call</dt><dd class={mine.last.status === 'ok' ? '' : 'bad'}>{statusWords[mine.last.status] ?? mine.last.status}</dd></div>
				<div><dt>Tick</dt><dd>{mine.last.tick} · {mine.last.chunks} chunk{mine.last.chunks === 1 ? '' : 's'} · {mine.last.rows} rows{mine.last.dropped ? ` · ${mine.last.dropped} dropped` : ''}</dd></div>
				<div><dt>Took</dt><dd>{micros(mine.last.micros)} of {deadlineMs} ms</dd></div>
				<div><dt>All calls</dt><dd>{mine.timing.calls} · mean {micros(mine.timing.mean_micros)} · slowest {micros(mine.timing.max_micros)}</dd></div>
				<div><dt>Faults</dt><dd>{seat.faults.late} late · {seat.faults.invalid} invalid · {seat.faults.failed} failed</dd></div>
			</dl>
		</div>
	{:else}
		<p class="muted">Your reader is not on the board.</p>
	{/if}
</section>

<style>
	.dock {
		display: grid;
		gap: 0.6rem;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	h3 {
		margin: 0;
		font-size: 1rem;
	}
	.muted {
		color: var(--text-3);
	}
	.body {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) minmax(0, 20rem);
		gap: 1rem;
		align-items: start;
	}
	@container (max-width: 900px) {
		.body {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.answer,
	.file {
		display: grid;
		gap: 0.35rem;
		min-width: 0;
	}
	.label {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.strip {
		display: grid;
		grid-template-columns: repeat(32, minmax(0, 1fr));
		gap: 2px;
	}
	.strip i {
		aspect-ratio: 1;
		border-radius: 2px;
	}
	.strip .a {
		background: color-mix(in srgb, #4f8cff calc(var(--v) * 100%), var(--surface-3));
	}
	.strip .r {
		background: var(--surface-3);
		opacity: 0.5;
	}
	.strip .n {
		background: color-mix(in srgb, var(--up) calc(max(var(--v), 0) * 100%), color-mix(in srgb, var(--down) calc(max(calc(var(--v) * -1), 0) * 100%), var(--surface-2)));
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.35rem;
		font-size: 0.84rem;
	}
	dt {
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
	}
	.bad {
		color: var(--bad);
	}
	.tiny {
		font-size: 0.72rem;
	}
</style>
