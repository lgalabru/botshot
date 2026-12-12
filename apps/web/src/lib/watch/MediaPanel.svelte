<script lang="ts">
	// What is stored with a match (docs/platform.md, section 8): recordings play in a native
	// player, everything else is a download.
	import { mediaUrl } from '../api/client.ts';
	import type { MediaInfo } from '../api/types.ts';
	import Empty from '../components/Empty.svelte';
	import Icon from '../components/Icon.svelte';
	import { ago, bytes } from '../format.ts';

	let { matchId, media }: { matchId: string; media: MediaInfo[] } = $props();

	const isVideo = (m: MediaInfo) => /^video\/(webm|mp4)/.test(m.content_type);
	const videos = $derived(media.filter(isVideo));
	const files = $derived(media.filter((m) => !isVideo(m)));
	const poster = $derived(media.find((m) => m.name === 'poster.png'));
</script>

<div class="stack">
	{#each videos as v (v.name)}
		<figure class="card video">
			<!-- svelte-ignore a11y_media_has_caption -->
			<video controls preload="metadata" poster={poster ? mediaUrl(matchId, poster.name) : undefined}>
				<source src={mediaUrl(matchId, v.name)} type={v.content_type} />
				Your browser cannot play this recording. <a href={mediaUrl(matchId, v.name)} download>Download it</a>.
			</video>
			<figcaption class="small muted">{v.name} · {bytes(v.bytes)} · recorded {ago(v.uploaded_at)} · <a href={mediaUrl(matchId, v.name)} download>download</a></figcaption>
		</figure>
	{:else}
		<Empty title="No recording">This match has no video stored with it.</Empty>
	{/each}

	{#if files.length}
		<section class="card">
			<h3>Files</h3>
			<ul class="files">
				{#each files as f (f.name)}
					<li>
						<a href={mediaUrl(matchId, f.name)} download={f.name}><Icon name="download" size={14} /> {f.name}</a>
						<span class="tiny muted">{f.content_type} · {bytes(f.bytes)} · {ago(f.uploaded_at)}</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
</div>

<style>
	.stack .card + .card {
		margin-top: 0;
	}
	.video {
		margin: 0;
		padding: 0.5rem;
	}
	video {
		width: 100%;
		max-height: 72vh;
		border-radius: var(--radius-sm);
		background: #000;
		display: block;
	}
	figcaption {
		padding: 0.4rem 0.2rem 0;
	}
	.files {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}
	.files li {
		display: flex;
		gap: 0.75rem;
		align-items: baseline;
		flex-wrap: wrap;
	}
</style>
