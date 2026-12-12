import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// Where `bun run dev` sends API and feed traffic: the mock (`bun run mock`) or a real
// botshot-server.
const api = process.env.BOTSHOT_API ?? 'http://localhost:8080';

export default defineConfig({
	plugins: [
		sveltekit({
			// A static single-page app. botshot-server serves `build/` and answers unknown paths
			// with `index.html`, so every route of the app works on reload.
			adapter: adapter({ fallback: 'index.html' })
		})
	],
	server: {
		port: 5173,
		proxy: {
			'/api': { target: api, changeOrigin: true, ws: true },
			'/health': { target: api, changeOrigin: true }
		}
	},
	preview: {
		proxy: {
			'/api': { target: api, changeOrigin: true, ws: true },
			'/health': { target: api, changeOrigin: true }
		}
	}
});
