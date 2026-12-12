<script lang="ts" module>
	export type IconName =
		| 'dot'
		| 'lock'
		| 'unlock'
		| 'play'
		| 'pause'
		| 'check'
		| 'x'
		| 'flag'
		| 'pencil'
		| 'clock'
		| 'copy'
		| 'download'
		| 'alert'
		| 'trophy'
		| 'sun'
		| 'moon'
		| 'door'
		| 'eye'
		| 'bolt'
		| 'plus'
		| 'trash'
		| 'upload';
</script>

<script lang="ts">
	// Small line icons drawn inline, so the app needs no icon font or network.
	let { name, size = 16, label = null }: { name: IconName; size?: number; label?: string | null } = $props();
</script>

<svg
	class="icon"
	width={size}
	height={size}
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width="2"
	stroke-linecap="round"
	stroke-linejoin="round"
	role={label ? 'img' : undefined}
	aria-label={label ?? undefined}
	aria-hidden={label ? undefined : 'true'}
>
	{#if name === 'dot'}<circle cx="12" cy="12" r="5" fill="currentColor" stroke="none" />
	{:else if name === 'lock'}<rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" />
	{:else if name === 'unlock'}<rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 7.5-2" />
	{:else if name === 'play'}<path d="M7 4.5v15l12-7.5z" fill="currentColor" />
	{:else if name === 'pause'}<path d="M8 5v14M16 5v14" stroke-width="3" />
	{:else if name === 'check'}<path d="M4.5 12.5l5 5L20 7" />
	{:else if name === 'x'}<path d="M6 6l12 12M18 6L6 18" />
	{:else if name === 'flag'}<path d="M5 21V4M5 4h11l-2 4 2 4H5" />
	{:else if name === 'pencil'}<path d="M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3" />
	{:else if name === 'clock'}<circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
	{:else if name === 'copy'}<rect x="8" y="8" width="12" height="12" rx="2" /><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3" />
	{:else if name === 'download'}<path d="M12 4v11M7 10l5 5 5-5M5 20h14" />
	{:else if name === 'upload'}<path d="M12 20V9M7 14l5-5 5 5M5 4h14" />
	{:else if name === 'alert'}<path d="M12 3l10 18H2z" /><path d="M12 10v5M12 18v.5" />
	{:else if name === 'trophy'}<path d="M8 4h8v6a4 4 0 0 1-8 0zM8 6H4v2a4 4 0 0 0 4 4M16 6h4v2a4 4 0 0 1-4 4M12 14v4M8 21h8M9 18h6" />
	{:else if name === 'sun'}<circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
	{:else if name === 'moon'}<path d="M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z" />
	{:else if name === 'door'}<path d="M6 21V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v17M3 21h18M14 12v.5" />
	{:else if name === 'eye'}<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" /><circle cx="12" cy="12" r="3" />
	{:else if name === 'bolt'}<path d="M13 2L4 14h7l-1 8 9-12h-7z" />
	{:else if name === 'plus'}<path d="M12 5v14M5 12h14" />
	{:else if name === 'trash'}<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" />
	{/if}
</svg>

<style>
	.icon {
		flex: none;
		vertical-align: -0.15em;
	}
</style>
