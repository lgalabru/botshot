// A single-page app: nothing is rendered on the server or at build time. botshot-server serves
// the built files and answers unknown paths with index.html.
export const ssr = false;
export const prerender = false;
