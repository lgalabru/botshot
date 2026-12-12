// The shape of summary.json, the one file that describes a run. The gallery reads only this.

import type { Json } from './contract.ts';
import type { CrowdStats } from './crowd.ts';
import type { Usage } from './llm.ts';
import type { CheckResult } from './scenario.ts';

export interface RunSummary {
	harness_version: 1;
	game: string;
	preset: string;
	passed: boolean;
	/** One line for the gallery: who won and how. */
	headline: string;
	started_at: string;
	ended_at: string;
	durations: { total_ms: number; setup_ms: number; match_ms: number; stages_ms: number[] };
	options: { seats: number; crowd: number; model: string | null; video: boolean; pov: string | null; seed: number; writer_model: string };
	settings: Json;
	server: { url_kind: 'started' | 'attached'; revision: string | null; binary_sha256: string | null; version: string | null; web_app: boolean };
	match: { id: string | null; name: string; phase: string | null; stage_count: number; record_head: Json };
	seats: { seat_id: string; name: string; kind: string; how: string; persona: string | null; temperament: string | null; entries: Json[] }[];
	standings: Json;
	stages: Json[];
	model_usage: { writer: Usage | null; match: Json };
	crowd: CrowdStats | null;
	feeds: { label: string; messages: number; gaps: number; repeats: number; errors: string[] }[];
	checks: CheckResult[];
	artefacts: Record<string, string | null>;
	scenario: Json;
	error: string | null;
}
