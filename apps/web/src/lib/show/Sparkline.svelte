<script lang="ts">
	// A small trend line with a soft fill and a dot on the latest value.
	let {
		values,
		width = 120,
		height = 32,
		color = 'var(--accent)',
		label = null
	}: { values: number[]; width?: number; height?: number; color?: string; label?: string | null } = $props();

	const uid = $props.id();
	const shape = $derived.by(() => {
		const v = values.filter((x) => Number.isFinite(x));
		if (v.length < 2) return null;
		const min = Math.min(...v);
		const max = Math.max(...v);
		const span = max - min || 1;
		const pad = 3;
		const pts = v.map((y, i) => [pad + (i / (v.length - 1)) * (width - pad * 2), pad + (1 - (y - min) / span) * (height - pad * 2)] as const);
		const line = pts.map(([x, y], i) => `${i ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`).join('');
		const area = `${line}L${pts[pts.length - 1][0].toFixed(1)},${height}L${pts[0][0].toFixed(1)},${height}Z`;
		return { line, area, last: pts[pts.length - 1] };
	});
</script>

<svg class="spark" {width} {height} viewBox="0 0 {width} {height}" role={label ? 'img' : undefined} aria-label={label ?? undefined} aria-hidden={label ? undefined : 'true'} style:--c={color}>
	<defs>
		<linearGradient id="{uid}-g" x1="0" x2="0" y1="0" y2="1">
			<stop offset="0" stop-color={color} stop-opacity="0.35" />
			<stop offset="1" stop-color={color} stop-opacity="0" />
		</linearGradient>
	</defs>
	{#if shape}
		<path d={shape.area} fill="url(#{uid}-g)" />
		<path d={shape.line} fill="none" stroke={color} stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round" />
		<circle cx={shape.last[0]} cy={shape.last[1]} r="2.6" fill={color} />
	{:else}
		<line x1="3" x2={width - 3} y1={height / 2} y2={height / 2} stroke="var(--grid)" stroke-dasharray="3 3" />
	{/if}
</svg>

<style>
	.spark {
		display: block;
		overflow: visible;
	}
</style>
