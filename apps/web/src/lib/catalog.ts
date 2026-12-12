// The catalog changes only when the server restarts, so one fetch serves the whole visit. A
// failed fetch is not kept, so the next caller tries again.

import { getCatalog } from './api/client.ts';
import type { Catalog } from './api/types.ts';

let pending: Promise<Catalog> | null = null;

export function loadCatalog(): Promise<Catalog> {
	pending ??= getCatalog().catch((error) => {
		pending = null;
		throw error;
	});
	return pending;
}
