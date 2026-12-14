// Words for phases and actions, and what each audience can do in each phase.

import type { AdminAction, Entry, GameId, MatchView, Phase, Seat } from './api/types.ts';
import { isArenaGame, nameOf } from './games/meta.ts';

export const PHASE_LABEL: Record<Phase, string> = {
	draft: 'Draft',
	registration: 'Registration open',
	locked: 'Locked',
	running: 'Live',
	paused: 'Paused',
	intermission: 'Between stages',
	finished: 'Finished',
	cancelled: 'Cancelled'
};

export const ACTION_LABEL: Record<AdminAction, string> = {
	open_registration: 'Open registration',
	lock: 'Lock entries',
	unlock: 'Unlock',
	start: 'Start',
	pause: 'Pause',
	resume: 'Resume',
	cancel_stage: 'Cancel stage',
	cancel: 'Cancel match'
};

/** Actions that throw work away; the console asks before sending them. */
export const DESTRUCTIVE: ReadonlySet<AdminAction> = new Set(['cancel_stage', 'cancel']);

export function actionConfirmation(action: AdminAction, stageName: string): string {
	if (action === 'cancel_stage') return `Void ${stageName} now? Its results are discarded and a ruling is written to the record. The stage can be started again.`;
	if (action === 'cancel') return 'Cancel the whole match? This cannot be undone.';
	return '';
}

/** "Heat 2 of 3", or "Heat 2" when the count is not known. */
export function stageName(match: Pick<MatchView, 'stage' | 'stage_label' | 'stage_count'>, withCount = true): string {
	const n = match.stage + 1;
	return withCount && match.stage_count > 0 ? `${match.stage_label} ${n} of ${match.stage_count}` : `${match.stage_label} ${n}`;
}

export function gameName(game: GameId): string {
	return nameOf(game);
}

export function isLivePhase(phase: Phase): boolean {
	return phase === 'running' || phase === 'paused';
}

/** Whether a player can write or change an entry right now. */
export function entriesOpen(match: Pick<MatchView, 'phase' | 'game' | 'results' | 'bracket'>): boolean {
	if (match.game === 'stop_hunt') return match.phase === 'registration';
	return match.phase === 'registration' || match.phase === 'intermission';
}

/** One line telling a player where the match is and what they can do. */
export function playerGuidance(match: MatchView, seat: Seat | null, mine: Entry | null = null): string {
	const stage = stageName(match, false);
	const entry = match.game === 'fine_print' ? 'prompt' : match.game === 'stop_hunt' ? 'model' : 'entry';
	// A module game checks what was sent. An entry that failed is on file, and is not "in".
	const check = mine?.kind === 'module' ? mine.check.status : 'passed';
	switch (match.phase) {
		case 'draft':
			return 'The organizer is still setting this match up.';
		case 'registration':
			if (seat?.has_entry && check === 'failed') return `Your ${entry} failed its check. Send a fixed one before the organizer locks entries.`;
			if (seat?.has_entry && check === 'pending') return `Your ${entry} is being checked. You can change it until the organizer locks entries.`;
			return seat?.has_entry
				? `Your ${entry} is in. You can change it until the organizer locks entries.`
				: `Entries are open. Submit your ${entry} before the organizer locks.`;
		case 'locked':
			return `Entries are locked. ${stage} starts when the organizer starts it.`;
		case 'running':
			if (!isArenaGame(match.game) && !seat?.eliminated) return `${stage} is live. Play from the Live tab.`;
			return seat?.eliminated ? `You are out of the bracket. ${stage} is live.` : `${stage} is live. Entries are frozen until it ends.`;
		case 'paused':
			return `${stage} is paused by the organizer.`;
		case 'intermission':
			if (!isArenaGame(match.game)) {
				return seat?.eliminated ? 'You are out. The match goes on without you; watch it live.' : `You are through. ${stage} is next; you may change your entry until it locks.`;
			}
			return match.game === 'fine_print'
				? `${stage} is next. You may post a rewrite now; if you post nothing your prompt carries over.`
				: seat?.eliminated
					? 'You are out of the bracket. The next round is being set up.'
					: `You are through. ${stage} starts when the organizer starts it.`;
		case 'finished':
			return 'The match is over. Final results are below.';
		case 'cancelled':
			return 'The organizer cancelled this match.';
	}
}
