<script lang="ts">
	// The reveal fills the screen with the card: the market's rules in words, the ten feeds by
	// name, how many structures, twist or not, the file size cap and the upload rules, the files
	// with their sizes, and the seal on everything hidden. Every rule is read from the settings.
	import { mediaUrl } from '../../api/client.ts';
	import Countdown from '../../show/Countdown.svelte';
	import { countdownText } from '../../show/format.ts';
	import type { SiPublic, SiSettings } from './types.ts';
	import { countWord, feedNames, kib } from './view.ts';

	let {
		pub,
		settings,
		matchId,
		ticking,
		rate,
		links = true
	}: {
		pub: SiPublic;
		settings: SiSettings;
		matchId: string;
		ticking: boolean;
		rate: number;
		/** Off in the broadcast: nobody can click a video. */
		links?: boolean;
	} = $props();

	const card = $derived(pub.card);
	const feeds = $derived(feedNames(card));
	const n = $derived(card?.structures ?? settings.structures);
	const twist = $derived(card?.twist ?? settings.twist);
	const secs = (ms: number) => countdownText(ms);
</script>

<section class="reveal" aria-label="The reveal: the card">
	<div class="head">
		<div>
			<span class="eyebrow">The reveal · a market nobody has seen</span>
			<h2>
				Ten feeds. {countWord(n)} hidden {n === 1 ? 'structure' : 'structures'}.
				<span class={['tw', { on: twist }]}>{twist ? 'A twist in service.' : 'No twist.'}</span>
			</h2>
		</div>
		{#if pub.clock.ends_in_ms != null && pub.clock.phase === 'reveal'}
			<div class="cd">
				<Countdown ms={pub.clock.ends_in_ms} total={settings.reveal_ms} label="kitchens open" running={ticking} {rate} size={92} urgentBelow={5000} />
			</div>
		{/if}
	</div>

	<p class="rules">
		Somewhere in these ten feeds, {countWord(n).toLowerCase()}
		{n === 1 ? 'structure moves' : 'structures move'} the fair value of one market. Teams train on the dataset on their own machines and upload model files of at most
		<b class="num">{kib(settings.max_model_bytes)}</b>, one every <b class="num">{settings.upload_gap_ms / 1000} s</b>, up to
		<b class="num">{settings.max_uploads}</b> times. Every <b class="num">{secs(settings.tasting_ms)}</b> a tasting opens a new slice of a hidden validation stream and scores
		every model on it. At the buzzer each kitchen's latest passing model is locked. In service the locked models trade one shared market and only profit counts{#if settings.pit_stops > 0}; once, a kitchen may go dark for <b class="num">{secs(settings.pit_ms)}</b> to retrain on what service has shown{/if}.
		{#if twist}Partway through service, something changes.{/if}
	</p>

	<ol class="feeds" aria-label="The ten feeds">
		{#each feeds as f, i (f.id)}
			<li style:--i={i}><span class="id">{f.id}</span><span class="nm">{f.name}</span></li>
		{/each}
	</ol>

	<div class="tiles">
		<div class="tile"><span class="k">Structures</span><b class="num">{n}</b><small>hidden until the end</small></div>
		<div class={['tile', { warn: twist }]}><span class="k">Twist</span><b>{twist ? 'Yes' : 'No'}</b><small>{twist ? 'in service, unannounced' : 'the market holds'}</small></div>
		<div class="tile"><span class="k">Size cap</span><b class="num">{kib(settings.max_model_bytes)}</b><small>ONNX, layout si/1</small></div>
		<div class="tile"><span class="k">Uploads</span><b class="num">{settings.max_uploads}</b><small class="num">one every {settings.upload_gap_ms / 1000} s</small></div>
		<div class="tile"><span class="k">Tastings</span><b class="num">{pub.tasting.of || Math.floor(settings.training_ms / settings.tasting_ms)}</b><small class="num">one every {secs(settings.tasting_ms)}</small></div>
		<div class="tile"><span class="k">Pit stops</span><b class="num">{settings.pit_stops}</b><small class="num">{settings.pit_stops ? `${secs(settings.pit_ms)} dark` : 'none'}</small></div>
	</div>

	<div class="foot">
		<ul class="files" aria-label="Files published with the reveal">
			{#each card?.files ?? [] as f (f.name)}
				<li>
					{#if links}<a href={mediaUrl(matchId, f.name)} download>{f.name}</a>{:else}<span class="fn">{f.name}</span>{/if}
					<span class="num muted">{kib(f.bytes)}</span>
				</li>
			{/each}
		</ul>
		<div class="seal" title={card?.commit ?? ''}>
			<span class="k">Sealed</span>
			<code class="num">{card?.commit ?? '—'}</code>
			<small>the ingredient, the validation stream and the service path, opened at the end</small>
		</div>
	</div>
</section>

<style>
	.reveal {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr) auto auto;
		gap: 1rem;
		padding: 1.3rem 1.6rem;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 70% at 0% 0%, color-mix(in srgb, var(--si-kitchen) 22%, transparent), transparent 70%),
			var(--stage-panel);
		border: 1px solid color-mix(in srgb, var(--si-kitchen) 45%, var(--stage-line));
		min-height: 0;
		overflow: hidden;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
	}
	.eyebrow,
	.k {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--si-kitchen);
	}
	h2 {
		margin: 0.25rem 0 0;
		font-family: var(--display);
		font-size: clamp(1.5rem, 3.2vw, 2.7rem);
		font-weight: 900;
		line-height: 1.08;
	}
	.tw {
		color: var(--text-2);
	}
	.tw.on {
		color: var(--gold);
	}
	.cd {
		flex: none;
	}
	.rules {
		margin: 0;
		max-width: 75rem;
		font-size: 1.05rem;
		line-height: 1.5;
		color: var(--text-2);
	}
	.rules b {
		color: var(--text);
	}
	.feeds {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		grid-auto-rows: minmax(0, 1fr);
		gap: 0.6rem;
		min-height: 0;
	}
	.feeds li {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		min-width: 0;
		animation: deal 0.5s ease-out both;
		animation-delay: calc(var(--i) * 70ms);
	}
	@keyframes deal {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.feeds li {
			animation: none;
		}
	}
	.id {
		flex: none;
		display: grid;
		place-items: center;
		width: 2.2rem;
		height: 2.2rem;
		border-radius: 0.5rem;
		font-family: var(--display);
		font-size: 1.25rem;
		font-weight: 900;
		color: #fff;
		background: color-mix(in srgb, var(--si-kitchen) 70%, #000);
	}
	.nm {
		font-size: 1.15rem;
		font-weight: 750;
		line-height: 1.15;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.tiles {
		display: grid;
		grid-template-columns: repeat(6, minmax(0, 1fr));
		gap: 0.6rem;
	}
	.tile {
		display: grid;
		gap: 0.1rem;
		padding: 0.55rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.tile b {
		font-family: var(--display);
		font-size: 1.7rem;
		font-weight: 900;
		line-height: 1.1;
	}
	.tile small {
		font-size: 0.78rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.tile.warn b {
		color: var(--gold);
	}
	.foot {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
		gap: 1rem;
		align-items: center;
	}
	.files {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.2rem;
	}
	.files li {
		display: flex;
		gap: 0.45rem;
		align-items: baseline;
		font-weight: 700;
	}
	.fn {
		font-family: var(--mono, monospace);
	}
	.seal {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		column-gap: 0.7rem;
		align-items: baseline;
		min-width: 0;
	}
	.seal code {
		font-size: 0.85rem;
		background: none;
		padding: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.seal small {
		grid-column: 2;
		color: var(--text-3);
		font-size: 0.78rem;
	}
	@container si (max-width: 1100px) {
		.feeds {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.tiles {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
		.foot {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@container si (max-width: 560px) {
		.reveal {
			padding: 0.9rem;
		}
		.head {
			flex-direction: column;
			align-items: flex-start;
		}
		.feeds {
			grid-template-columns: minmax(0, 1fr);
		}
		.tiles {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
</style>
