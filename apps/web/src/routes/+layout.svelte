<script lang="ts">
	import '../app.css';
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import Toasts from '#lib/components/Toasts.svelte';

	let { children }: { children: Snippet } = $props();
	// `?broadcast=1`: the page is being recorded; no app chrome at all.
	const broadcast = $derived(page.url.searchParams.get('broadcast') === '1');

	const nav = [
		{ href: '/', label: 'Watch', match: (p: string) => p === '/' || p.startsWith('/watch') },
		{ href: '/runs', label: 'Recorded runs', match: (p: string) => p.startsWith('/runs') },
		{ href: '/play', label: 'Play', match: (p: string) => p.startsWith('/play') || p.startsWith('/join') },
		{ href: '/admin', label: 'Organize', match: (p: string) => p.startsWith('/admin') }
	];
</script>

{#if broadcast}
	<main id="main" class="broadcast">{@render children()}</main>
{:else}
<a class="skip" href="#main">Skip to content</a>
<header class="top">
	<div class="inner">
		<a class="brand" href="/" aria-label="botshot home">
			<svg width="22" height="22" viewBox="0 0 32 32" aria-hidden="true"><rect width="32" height="32" rx="7" fill="var(--surface-3)" /><path d="M6 22 L12 14 L17 18 L26 8" fill="none" stroke="var(--accent)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" /><circle cx="26" cy="8" r="3" fill="var(--warn)" /></svg>
			botshot
		</a>
		<nav aria-label="Main">
			{#each nav as item (item.href)}
				<a href={item.href} aria-current={item.match(page.url.pathname) ? 'page' : undefined}>{item.label}</a>
			{/each}
		</nav>
		<ThemeToggle />
	</div>
</header>
<main id="main">
	{@render children()}
</main>
{/if}
<Toasts />

<style>
	.broadcast {
		width: 1600px;
		height: 900px;
		overflow: hidden;
	}
	.skip {
		position: absolute;
		left: -999px;
		top: 0.5rem;
		background: var(--surface);
		padding: 0.4rem 0.8rem;
		z-index: 10;
	}
	.skip:focus {
		left: 0.5rem;
	}
	.top {
		background: var(--surface);
		border-bottom: 1px solid var(--border);
	}
	.inner {
		max-width: 1280px;
		margin: 0 auto;
		padding: 0.5rem 1rem;
		display: flex;
		align-items: center;
		gap: 1.25rem;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		font-weight: 750;
		font-size: 1.05rem;
		color: var(--text);
		text-decoration: none;
		letter-spacing: -0.01em;
	}
	nav {
		display: flex;
		gap: 0.25rem;
		flex: 1;
	}
	nav a {
		color: var(--text-2);
		text-decoration: none;
		font-weight: 550;
		font-size: 0.92rem;
		padding: 0.35rem 0.65rem;
		border-radius: var(--radius-sm);
	}
	nav a:hover {
		color: var(--text);
		background: var(--surface-2);
	}
	nav a[aria-current='page'] {
		color: var(--text);
		background: var(--surface-3);
	}
	@media (max-width: 480px) {
		.inner {
			gap: 0.5rem;
		}
		nav a {
			padding: 0.35rem 0.45rem;
		}
	}
</style>
