//! The live document: `public`, each seat's and spectator's `mine`, and `admin` (the design
//! page's `LcPublic`, `LcSeatMine`, `LcSpectatorMine` and `LcAdmin`).
//!
//! Sealed means sealed: until the close, `public` holds no stake, answer or pool size, only
//! how many have staked; a spectator's `mine` holds only its own stake. Lists are capped
//! (`LIST_SHOWN`, `HISTORY_SHOWN`, `TOP_SHOWN`, `WRONG_SHOWN`) so the document stays small
//! whatever the crowd.

use std::collections::HashMap;

use botshot_kit::StageCtx;
use serde_json::{Value, json};

use super::bank::Split;
use super::entry::thousands;
use super::stage::{Phase, Stage, Who, round2};

/// Rows in `crowd_board` and `field`.
pub(crate) const LIST_SHOWN: usize = 10;
/// The clock is refreshed this often when nothing else changed; viewers count down between.
const CLOCK_REFRESH_MS: u64 = 1000;
/// The public part is rebuilt at most this often while stakes come in.
const PUBLIC_GAP_MS: u64 = 100;

impl Stage {
    fn agent_status(&self, a: usize, winner: Option<usize>) -> &'static str {
        if winner == Some(a) {
            "winner"
        } else if self.is_in(self.agents[a].player)
            && self.players[self.agents[a].player].out.is_none()
        {
            "in"
        } else {
            "out"
        }
    }

    fn hand_ms(&self) -> u64 {
        let r = &self.rules;
        r.deal_ms + r.betting_ms + r.closed_ms + r.playback_ms + r.payout_ms + r.break_ms
    }

    /// A rough time to the end of the stage: what is left of this hand, then whole hands.
    fn stage_ends_in(&self) -> Option<u64> {
        if self.phase == Phase::Over {
            return None;
        }
        let r = &self.rules;
        let left_here = self.phase_ends.map_or(0, |e| e.saturating_sub(self.now_ms));
        let after = match self.phase {
            Phase::Deal => r.betting_ms + r.closed_ms + r.playback_ms + r.payout_ms + r.break_ms,
            Phase::Betting => r.closed_ms + r.playback_ms + r.payout_ms + r.break_ms,
            Phase::Closed => r.playback_ms + r.payout_ms + r.break_ms,
            Phase::Playback => r.payout_ms + r.break_ms,
            Phase::Payout => r.break_ms,
            Phase::Break | Phase::Over => 0,
        };
        let hands_left = self.deck.len().saturating_sub(self.dealt as usize) as u64;
        Some(left_here + after + hands_left * self.hand_ms())
    }

    fn clock_json(&self) -> Value {
        let ends_in = self.phase_ends.map(|end| end.saturating_sub(self.now_ms));
        let label = match (self.phase, self.hand.as_ref()) {
            (Phase::Over, _) => "Over".to_string(),
            (Phase::Break, _) | (_, None) => {
                if self.dealt == 0 {
                    "Starting".to_string()
                } else {
                    "Break".to_string()
                }
            }
            (Phase::Deal, Some(h)) => format!("Hand {} · Deal", h.number),
            (Phase::Betting, Some(h)) => format!("Hand {} · Betting", h.number),
            (Phase::Closed, Some(h)) => format!("Hand {} · Closed", h.number),
            (Phase::Playback, Some(h)) => format!("Hand {} · Playback", h.number),
            (Phase::Payout, Some(h)) => format!("Hand {} · Payout", h.number),
        };
        json!({"phase": self.phase.as_str(), "label": label, "ends_in_ms": ends_in,
               "stage_ends_in_ms": self.stage_ends_in()})
    }

    fn level_json(&self) -> Value {
        let index = self
            .hand
            .as_ref()
            .map_or(u64::from(self.dealt), |h| h.index);
        let level = self
            .hand
            .as_ref()
            .map_or_else(|| self.blind.level(index), |h| h.level);
        let next = (level + 1).min(self.blind.top());
        json!({"level": level + 1, "blind": self.blind.value(level),
               "next_blind": self.blind.value(next),
               "hands_to_next": self.blind.hands_to_next(index)})
    }

    /// Who has staked, without how much or on what.
    fn staked(&self) -> (usize, usize) {
        let Some(hand) = self.hand.as_ref() else {
            return (0, 0);
        };
        if hand.closed {
            let agents = hand
                .taken
                .iter()
                .filter(|(p, s, _)| s.is_some() && self.players[*p].is_agent())
                .count();
            let humans = hand
                .taken
                .iter()
                .filter(|(p, s, _)| s.is_some() && !self.players[*p].is_agent())
                .count();
            return (agents, humans);
        }
        let mut agents = 0;
        let mut humans = 0;
        for &p in &hand.players {
            match self.players[p].who {
                Who::Agent(a) => agents += usize::from(self.agent_has_answer(a)),
                Who::Human(_) => humans += usize::from(self.players[p].stake.is_some()),
            }
        }
        (agents, humans)
    }

    pub(super) fn public_json(&self) -> Value {
        let winner = (self.phase == Phase::Over)
            .then(|| self.agent_ranking().first().copied())
            .flatten();
        let ranking = self.agent_ranking();
        let board: Vec<Value> = ranking
            .iter()
            .enumerate()
            .map(|(i, &a)| {
                let agent = &self.agents[a];
                let stack = self.stack(agent.player);
                let delta = self.players[agent.player]
                    .last
                    .as_ref()
                    .filter(|l| {
                        Some(l.hand)
                            == self
                                .hand
                                .as_ref()
                                .filter(|h| h.settled.is_some())
                                .map(|h| h.number)
                    })
                    .map(|l| l.won - l.staked);
                let mut row = json!({"seat_id": agent.seat_id, "rank": i + 1, "value": stack,
                                     "label": thousands(stack),
                                     "status": self.agent_status(a, winner)});
                if let Some(delta) = delta {
                    row["delta"] = json!(delta);
                }
                row
            })
            .collect();
        let closed = self.hand.as_ref().is_some_and(|h| h.closed);
        let hand_json = self.hand.as_ref().map(|h| {
            let b = &self.bank.hands[h.bank_index];
            json!({"number": h.number, "of": self.deck.len(), "shown_min": b.shown_min,
                   "candles": b.candles, "flow": b.flow})
        });
        let (staked_agents, staked_humans) = self.staked();
        let humans_seated = self.humans_seated();
        let counts = json!({
            "agents_in": self.agents_in(), "agents_total": self.agents.len(),
            "humans_in": self.humans_in(), "humans_seated": humans_seated,
            "staked_agents": staked_agents, "staked_humans": staked_humans,
            "late_join_open": self.late_join_open(),
        });
        let pool = self.hand.as_ref().filter(|h| h.closed).map(|h| {
            let (mut agents, mut crowd, mut players, mut dead) =
                (Split::default(), Split::default(), Split::default(), 0);
            for &(p, stake, d) in &h.taken {
                dead += d;
                if let Some(s) = stake {
                    if self.players[p].is_agent() {
                        agents = agents.plus(&s);
                    } else {
                        crowd = crowd.plus(&s);
                    }
                    for a in super::bank::ANSWERS {
                        if s.get(a) > 0 {
                            players.add(a, 1);
                        }
                    }
                }
            }
            json!({"total": h.pool(), "agents": agents, "crowd": crowd, "dead": dead,
                   "players": players})
        });
        let reveal = self.hand.as_ref().filter(|h| h.revealed).map(|h| {
            let b = &self.bank.hands[h.bank_index];
            json!({"id": b.id, "answer": b.outcome.answer, "ratio": b.outcome.ratio,
                   "drained_at_min": b.outcome.drained_at_min})
        });
        let payout = self.hand.as_ref().and_then(|h| {
            let s = h.settled.as_ref()?;
            let winners = h
                .taken
                .iter()
                .filter(|(_, stake, _)| stake.is_some_and(|st| st.get(s.answer) > 0))
                .count();
            Some(
                json!({"answer": s.answer, "pool": s.pool, "winning": s.winning,
                        "multiple": s.multiple().map(round2), "rolled": s.rolled,
                        "returned": s.returned,
                        "winners": if s.returned { 0 } else { winners },
                        "top": h.top, "confidently_wrong": h.wrong}),
            )
        });
        let settled_hand = self
            .hand
            .as_ref()
            .filter(|h| h.settled.is_some())
            .map(|h| h.number);
        let agents: Vec<Value> = (0..self.agents.len())
            .map(|a| {
                let agent = &self.agents[a];
                let p = agent.player;
                let player = &self.players[p];
                let in_hand = self.in_hand(p);
                let taken = self
                    .hand
                    .as_ref()
                    .and_then(|h| h.taken.iter().find(|t| t.0 == p));
                let stakes = closed.then(|| taken.and_then(|t| t.1)).flatten();
                let last_net = player
                    .last
                    .as_ref()
                    .filter(|l| Some(l.hand) == settled_hand)
                    .map(|l| l.won - l.staked);
                json!({
                    "seat_id": agent.seat_id, "name": agent.name, "entry": agent.summary,
                    "stack": self.stack(p), "status": self.agent_status(a, winner),
                    "staked": in_hand && (if closed { stakes.is_some() } else { self.agent_has_answer(a) }),
                    "stakes": stakes,
                    "dead": closed && in_hand && agent.dead,
                    "reason": if closed { agent.reason.clone() } else { None },
                    "say": if closed { agent.say.clone() } else { None },
                    "last_net": last_net,
                    "busted_hand": player.out.as_ref().map(|o| o.hand),
                    "stats": {"right": player.stats.right, "wrong": player.stats.wrong,
                              "dead": player.stats.dead},
                })
            })
            .collect();
        let crowd_board: Vec<Value> = self
            .crowd_ranking()
            .iter()
            .take(LIST_SHOWN)
            .enumerate()
            .map(|(i, &p)| {
                let player = &self.players[p];
                let id = match &player.who {
                    Who::Human(id) => id.clone(),
                    Who::Agent(_) => String::new(),
                };
                json!({"spectator_id": id, "name": player.name, "rank": i + 1,
                       "stack": self.stack(p),
                       "status": if self.is_in(p) && player.out.is_none() { "in" } else { "out" }})
            })
            .collect();
        let field: Vec<Value> = self
            .field_ranking()
            .iter()
            .take(LIST_SHOWN)
            .map(|&p| {
                let player = &self.players[p];
                json!({"pid": player.pid, "name": player.name,
                       "kind": if player.is_agent() { "agent" } else { "human" },
                       "stack": self.stack(p)})
            })
            .collect();
        let history: Vec<Value> = self
            .history
            .iter()
            .map(|h| {
                json!({"hand": h.hand, "answer": h.answer, "ratio": h.ratio, "pool": h.pool,
                       "multiple": h.multiple.map(round2),
                       "split_agents": h.split_agents.percent(),
                       "split_crowd": h.split_crowd.percent()})
            })
            .collect();
        json!({
            "clock": self.clock_json(),
            "board": board,
            "hand": hand_json,
            "level": self.level_json(),
            "counts": counts,
            "prior": self.prior,
            "carry": self.ledger.balance(super::stage::CARRY),
            "pool": pool,
            "reveal": reveal,
            "payout": payout,
            "agents": agents,
            "crowd_board": crowd_board,
            "field": field,
            "history": history,
        })
    }

    fn seat_json(&self, a: usize) -> Value {
        let agent = &self.agents[a];
        json!({"seat_id": agent.seat_id,
               "usage": {"calls": agent.usage.calls, "tokens": agent.usage.tokens,
                         "cost_usd": agent.usage.cost_usd},
               "last_call": agent.last_call})
    }

    fn spectator_json(
        &self,
        id: &str,
        name: &str,
        crowd_rank: &HashMap<usize, usize>,
        field_rank: &HashMap<usize, usize>,
    ) -> Value {
        let pid = format!("spec:{id}");
        let Some(&p) = self.by_pid.get(&pid) else {
            let (min, _) = self.hand.as_ref().map_or(
                (self.blind.value(self.blind.level(u64::from(self.dealt))), 0),
                |h| (h.blind, 0),
            );
            return json!({"spectator_id": id, "name": name, "status": "watching", "stack": 0,
                          "stake": null, "changes_left": 0,
                          "min_stake": min.min(self.rules.crowd_start),
                          "max_stake": self.rules.crowd_start,
                          "from_hand": null, "last": null, "rank_crowd": null,
                          "rank_field": null});
        };
        let player = &self.players[p];
        let (min, max) = self.limits(p);
        let in_now = self.is_in(p) && player.out.is_none();
        let last = player.last.as_ref().map(
            |l| json!({"hand": l.hand, "staked": l.staked, "won": l.won, "net": l.won - l.staked}),
        );
        let changes_left = if self.in_hand(p) {
            self.rules.max_changes.saturating_sub(player.changes)
        } else {
            self.rules.max_changes
        };
        json!({
            "spectator_id": id, "name": player.name,
            "status": if in_now { "in" } else { "out" },
            "stack": self.stack(p),
            "stake": if self.in_hand(p) { player.stake } else { None },
            "changes_left": changes_left, "min_stake": min, "max_stake": max,
            "from_hand": player.from_hand, "last": last,
            "rank_crowd": crowd_rank.get(&p), "rank_field": field_rank.get(&p),
        })
    }

    fn admin_json(&self) -> Value {
        let deck: Vec<&str> = self
            .deck
            .iter()
            .map(|&i| self.bank.hands[i].id.as_str())
            .collect();
        let outcome = self
            .hand
            .as_ref()
            .map(|h| json!(self.bank.hands[h.bank_index].outcome));
        let mut stakes = serde_json::Map::new();
        if let Some(hand) = self.hand.as_ref() {
            for &p in &hand.players {
                let stake = match self.players[p].who {
                    Who::Agent(a) => self.agent_stake(a),
                    Who::Human(_) => self.players[p].stake,
                };
                if let Some(s) = stake {
                    stakes.insert(self.players[p].pid.clone(), json!(s));
                }
            }
        }
        let stacks: i64 = self
            .players
            .iter()
            .map(|p| self.ledger.balance(&p.pid))
            .sum();
        let pool = self.ledger.balance(super::stage::POOL);
        let carry = self.ledger.balance(super::stage::CARRY);
        let minted = self.ledger.minted();
        let ok = stacks + pool + carry == minted && self.ledger.check().is_ok();
        let usage: serde_json::Map<String, Value> = self
            .agents
            .iter()
            .map(|a| {
                (
                    a.seat_id.clone(),
                    json!({"calls": a.usage.calls, "tokens": a.usage.tokens,
                           "cost_usd": a.usage.cost_usd, "late": a.usage.late,
                           "invalid": a.usage.invalid}),
                )
            })
            .collect();
        json!({
            "deck": deck, "hand_outcome": outcome, "stakes": stakes,
            "ledger": {"stacks": stacks, "pool": pool, "carry": carry, "minted": minted,
                       "ok": ok},
            "usage": usage,
        })
    }

    /// Rebuilds what changed: the public and admin parts (at once after a phase change,
    /// otherwise at most every tick), the seats' parts, and the parts of spectators who acted or
    /// joined (everyone's after a phase change, with fresh ranks).
    pub(super) fn refresh(&mut self, ctx: &mut StageCtx) {
        let tick_due = self.now_ms >= self.last_public_ms + PUBLIC_GAP_MS;
        let clock_due = self.now_ms >= self.last_public_ms + CLOCK_REFRESH_MS;
        if self.force || (self.dirty && tick_due) || clock_due {
            self.last_public_ms = self.now_ms;
            self.force = false;
            self.dirty = false;
            let public = self.public_json();
            ctx.doc().set_public(public);
            let admin = self.admin_json();
            ctx.doc().set_admin(admin);
            for a in 0..self.agents.len() {
                let mine = self.seat_json(a);
                let seat = self.agents[a].seat_id.clone();
                ctx.doc().set_seat(&seat, mine);
            }
            let spectators = ctx.spectators();
            if self.seen_spectators(spectators.len()) {
                for s in &spectators {
                    if !self.known.contains(&s.id) {
                        self.mine_dirty.insert(s.id.clone());
                    }
                }
            }
        }
        if !self.all_mine && self.mine_dirty.is_empty() {
            return;
        }
        if self.all_mine {
            self.ranks = (
                self.crowd_ranking()
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| (p, i + 1))
                    .collect(),
                self.field_ranking()
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| (p, i + 1))
                    .collect(),
            );
        }
        let spectators = ctx.spectators();
        for s in &spectators {
            if self.all_mine || self.mine_dirty.contains(&s.id) {
                let mine = self.spectator_json(&s.id, &s.name, &self.ranks.0, &self.ranks.1);
                ctx.doc().set_spectator(&s.id, mine);
                self.known.insert(s.id.clone());
            }
        }
        self.all_mine = false;
        self.mine_dirty.clear();
    }
}
