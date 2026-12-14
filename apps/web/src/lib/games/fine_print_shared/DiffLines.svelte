<script lang="ts">
	// Old against new, one row per line: kept lines plain, struck lines red and crossed out,
	// added lines green, a changed pair as one line with its words struck and added in place.
	// Numbers are the new text's; a struck line shows its old number. Plain text only.
	import type { DiffRow } from './view.ts';

	// `clampDel`: a struck line keeps its first two lines only, so a rewrite that strikes a whole
	// long prompt still leaves room for what replaced it.
	let { rows, clampDel = false }: { rows: DiffRow[]; clampDel?: boolean } = $props();
</script>

<ol class={['diff', { clamp: clampDel }]}>
	{#each rows as r, i (i)}
		<li class={r.kind}>
			<span class="mark" aria-hidden="true">{r.kind === 'del' ? '−' : r.kind === 'add' ? '+' : r.kind === 'change' ? '~' : ''}</span>
			<span class="no num">{r.kind === 'del' ? r.oldNo : r.newNo}</span>
			{#if r.kind === 'change' && r.words}
				<span class="t" dir="auto">{#each r.words as w, j (j)}{#if w.kind === 'same'}{w.text}{:else if w.kind === 'del'}<del>{w.text}</del>{:else}<ins>{w.text}</ins>{/if}{/each}</span>
			{:else if r.kind === 'del'}
				<del class="t" dir="auto">{r.old || ' '}</del>
			{:else}
				<span class="t" dir="auto">{r.new || ' '}</span>
			{/if}
			<span class="visually-hidden">{r.kind === 'del' ? 'struck' : r.kind === 'add' ? 'added' : r.kind === 'change' ? 'changed' : ''}</span>
		</li>
	{/each}
</ol>

<style>
	.diff {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.14em;
	}
	li {
		display: grid;
		grid-template-columns: 0.8em 1.5em minmax(0, 1fr);
		gap: 0.35em;
		align-items: baseline;
		padding: 0.05em 0.3em 0.08em 0.15em;
		border-radius: 3px;
	}
	.same {
		color: color-mix(in srgb, var(--text) 72%, transparent);
	}
	.del {
		background: color-mix(in srgb, var(--down) 15%, transparent);
		box-shadow: inset 3px 0 0 var(--down);
	}
	.add {
		background: color-mix(in srgb, var(--up) 15%, transparent);
		box-shadow: inset 3px 0 0 var(--up);
	}
	.change {
		background: color-mix(in srgb, var(--fp-window) 10%, transparent);
		box-shadow: inset 3px 0 0 var(--fp-window);
	}
	.mark {
		font-weight: 900;
		text-align: center;
	}
	.del .mark {
		color: var(--down);
	}
	.add .mark {
		color: var(--up);
	}
	.change .mark {
		color: var(--fp-window);
	}
	.no {
		text-align: right;
		font-size: 0.72em;
		font-weight: 800;
		color: var(--text-3);
	}
	.t {
		min-width: 0;
		overflow-wrap: anywhere;
		word-break: break-word;
		unicode-bidi: plaintext;
		white-space: pre-wrap;
		text-decoration: none;
	}
	del.t,
	.change del {
		color: color-mix(in srgb, var(--down) 70%, var(--text));
		text-decoration: line-through;
		text-decoration-color: var(--down);
		text-decoration-thickness: 2px;
	}
	.change del {
		background: color-mix(in srgb, var(--down) 22%, transparent);
		border-radius: 2px;
	}
	.clamp del.t {
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
	}
	ins {
		text-decoration: none;
		color: var(--text);
		background: color-mix(in srgb, var(--up) 30%, transparent);
		border-radius: 2px;
		box-shadow: 0 1px 0 var(--up);
	}
	.add .t {
		color: var(--text);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
</style>
