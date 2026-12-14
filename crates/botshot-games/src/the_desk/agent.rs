//! The house desk head: its prompt, what it is shown, the answer it must give, and the offline
//! heuristic the `test` model answers with.
//!
//! Nothing a rival wrote reaches the prompt: rivals appear only as numbers and their agents'
//! roles and targets. The brief is the seat's own; the radio of other desks is never shown.

use botshot_kit::Rng;
use serde_json::{Value, json};

use super::bots::Role;
use super::desk::{LETTERS, Op, Status};
use super::doc;
use super::house::Params;
use super::money::Cents;
use super::settings::Rules;
use super::stage::Table;
use super::world::{PAIRS, SECTORS, SPECS, pair_legs};

/// Every target the answer may name: the twelve markets, the two pairs, the four sectors.
pub(crate) fn targets() -> Vec<Value> {
    let mut out: Vec<Value> = SPECS.iter().map(|s| json!(s.sym)).collect();
    out.extend(PAIRS.iter().map(|p| json!(p)));
    out.extend(SECTORS.iter().map(|s| json!(s)));
    out.push(Value::Null);
    out
}

pub(crate) fn answer_schema(max_orders: usize) -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["radio", "orders"],
        "properties": {
            "radio": {"type": "string"},
            "orders": {"type": "array", "maxItems": max_orders, "items": {
                "type": "object", "additionalProperties": false,
                "required": ["op", "agent_id", "role", "target", "amount"],
                "properties": {
                    // A model often pads the list with an empty order; a null op is skipped
                    // rather than costing the desk its whole turn.
                    "op": {"type": ["string", "null"], "enum": ["hire", "fund", "withdraw", "move", "recall", null]},
                    "agent_id": {"type": ["string", "null"]},
                    "role": {"type": ["string", "null"], "enum": ["maker", "trend", "arb", "scout", null]},
                    "target": {"type": ["string", "null"], "enum": targets()},
                    "amount": {"type": ["integer", "null"], "minimum": 0, "maximum": 1_000_000}
                }
            }}
        }
    })
}

/// The radio line and the orders of an answer that met the schema. An order with a null op is
/// skipped; fields an op does not use are ignored; one missing becomes an order the desk refuses, as a person's would be.
pub(crate) fn read_answer(answer: &Value, max_orders: usize) -> (String, Vec<Op>) {
    let radio = answer
        .get("radio")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut ops = Vec::new();
    let orders = answer.get("orders").and_then(Value::as_array);
    for o in orders.into_iter().flatten().take(max_orders) {
        let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let amount = o.get("amount").and_then(Value::as_i64).unwrap_or(0) as Cents * 100;
        let op = match o.get("op").and_then(Value::as_str) {
            Some("hire") => Op::Hire {
                role: s("role"),
                target: s("target"),
                capital: amount,
            },
            Some("fund") => Op::Fund {
                agent_id: s("agent_id"),
                amount,
            },
            Some("withdraw") => Op::Withdraw {
                agent_id: s("agent_id"),
                amount,
            },
            Some("move") => Op::Move {
                agent_id: s("agent_id"),
                target: s("target"),
            },
            Some("recall") => Op::Recall {
                agent_id: s("agent_id"),
            },
            _ => continue,
        };
        ops.push(op);
    }
    (radio, ops)
}

pub(crate) fn system_prompt(rules: &Rules, brief: &str) -> String {
    let w = rules.wages;
    let c = |x: Cents| x / 100;
    format!(
        "You are the head of a trading desk in The Desk, a contest between four desks on one simulated exchange. \
You do not trade yourself. You hire stock agents, fixed trading programs, and give them capital from your treasury. \
The desk worth the most at the bell wins: worth is the treasury plus the equity of every agent still working.

Roles. A maker (works one market) quotes both sides and earns the spread in a calm, ranging market, best \
when it is the only maker there: makers crowding one book share its flow and earn about nothing. It loses in \
trends, at halt gaps and in volatility shifts. \
A trend agent (one market) follows moving averages; it is the desk's biggest earner on a market whose look is \
trending and on a new listing, and loses heavily on a ranging or volatile one and when a trend turns. \
An arb (a pair, OIL/GAS or CUP/TIN) trades the follower against its leader; alone on a quiet OIL/GAS it earns a \
little, but it cannot beat the spreads of the thin CUP/TIN, it loses heavily when a pair comes apart (decouple) or \
a leg halts, and with trend agents pushing OIL around it often loses even while linked: at most one arb, pulled at \
every warning on its pair. \
A scout (a sector: energy, metals, farm or tech) trades nothing and holds no capital; it tells you about changes in \
its sector {scout}s ahead, with details, where everyone else gets {public}s of warning without details. It pays \
for itself only if you act on its reports and keep your agents in its sector: a halt reopens with a gap of 5% to \
12%, and the report says which way, so pull an agent the gap will hurt and keep one it will pay; move a maker \
off a market about to turn or get volatile. A scout you do not act on is a wage for nothing.

Money, in credits. Every agent draws a wage per minute while it works: maker {wm}, trend {wt}, arb {wa}, scout {ws} \
(times the match's speed, {tempo}). Orders cost a fee: hire {fh}, fund {ff}, withdraw {fw}, move {fm}, recall {fr}. \
Capital per agent {minc} to {maxc}; agents trade with up to {lev}x leverage. A desk may have {ma} agents at once, \
{mr} per role and {msc} scouts. An agent that loses {blow}% of its capital is recalled for you. \
If wages take your treasury below zero you cannot hire, fund or move, and after {grace} s your agents walk out \
one by one. A recall closes the agent's positions and sweeps its cash back to the treasury.

Orders. Answer with JSON: a radio line and up to {mo} orders, applied in order. \
hire: role, target, amount = capital in whole credits (0 for a scout). fund and withdraw: agent_id, amount. \
move: agent_id, target (same role). recall: agent_id. Set fields an order does not use to null. \
A refused order costs nothing; you will see why next turn. The radio line (at most 160 characters) is broadcast \
to everyone watching: say what you are doing in a few plain words, or leave it empty.

Changes land on a committed schedule: listings, halts that reopen with a gap, volatility shifts, trends that turn, \
pairs that come apart. Each market's look (ranging, trending, volatile) shows its character only once it has \
traded about {ready} s (clock.traded_s); before that every market looks ranging and a hire is a guess. \
Put makers where the look is ranging, one to a book, and trend agents where it is trending; keep both off \
volatile markets and off the followers GAS and TIN, which jump around their leader. Give each agent real \
capital (10,000 to 25,000): a small agent earns little but pays the full wage and fees. An idle treasury earns \
nothing, but a misplaced agent loses more.

How to run the desk. A change touches only the market or pair it names. Act on a warning or a scout report \
only for an agent working that market or a leg of that pair: recall it before a halt, a volatility shift, a \
turn or a decouple there. Changes elsewhere are not your agents' business. Otherwise leave working agents \
alone: a hire and its recall cost {churn} in fees, an agent needs about {ready} s of trading to earn that \
back, and an agent recalled sooner after its hire has almost always lost money. Recall a working agent only when its \
market's look has turned against its role or it has lost a tenth of its capital. On most turns the right \
answer is no orders. Before an order, check it can work: your free slots are in you.slots, an agent whose \
status is closing or moving is already leaving, an unlisted market cannot be hired on until it lists, and a \
hire needs its capital plus the fee in the treasury.

Your team's brief:
{brief}",
        ready = ready_s(rules.tempo).round(),
        churn = c(rules.fee_hire + rules.fee_recall),
        scout = rules.scout_lead_ms / 1000,
        public = rules.public_lead_ms / 1000,
        wm = w[0],
        wt = w[1],
        wa = w[2],
        ws = w[3],
        tempo = rules.tempo,
        fh = c(rules.fee_hire),
        ff = c(rules.fee_fund),
        fw = c(rules.fee_withdraw),
        fm = c(rules.fee_move),
        fr = c(rules.fee_recall),
        minc = c(rules.min_capital),
        maxc = c(rules.max_capital),
        lev = rules.leverage,
        ma = rules.max_agents,
        mr = rules.max_per_role,
        msc = rules.max_scouts,
        blow = ((1.0 - rules.blowout_frac) * 100.0).round(),
        grace = rules.arrears_grace_ms / 1000,
        mo = rules.max_orders_per_turn,
        brief = brief,
    )
}

/// Seconds of trading before a market's look means something: a minute of show clock at tempo 1,
/// never under 20 s.
pub(crate) fn ready_s(tempo: f64) -> f64 {
    (60.0 / tempo).max(20.0)
}

pub(crate) fn user_message(observation: &Value) -> String {
    format!(
        "The desk now (money in whole credits; changes and volatility in percent):\n{observation}\n\nAnswer with your radio line and orders."
    )
}

fn whole(c: Cents) -> i64 {
    c.div_euclid(100)
}

/// What the desk head sees: the public picture, its own desk, its scout's reports.
pub(crate) fn observation(t: &Table, desk: usize) -> Value {
    let now = t.now();
    let o = &t.office;
    let r = &t.rules;
    let left = t.bell_ms.saturating_sub(now);
    let agents: Vec<Value> = o
        .desk_agents(desk)
        .filter(|(_, a)| a.active())
        .map(|(i, a)| {
            json!({"agent_id": a.id, "role": a.role.as_str(), "target": a.target,
                   "status": a.status.as_str(), "capital": whole(a.capital),
                   "equity": whole(o.equity(i)), "pnl": whole(o.pnl(i)), "pnl_60s": whole(o.pnl_60s(i)),
                   "exposure": super::money::round_to(o.exposure(i), 2),
                   "wage": a.wage(r), "age_s": now.saturating_sub(a.hired_ms) / 1000})
        })
        .collect();
    let markets: Vec<Value> = (0..o.world.mkts.len())
        .map(|m| {
            let s = doc::stats(t, m);
            let spec = o.world.mkts[m].spec;
            let here: Vec<String> = o
                .agents
                .iter()
                .filter(|a| a.active() && super::doc::works_on(&a.target, spec.sym))
                .map(|a| format!("{}:{}", LETTERS[a.desk], a.role.as_str()))
                .collect();
            let k = SPECS.iter().position(|x| x.sym == spec.sym).unwrap_or(0);
            let last = t.last_change[k].as_ref().map(
                |(kind, _, at)| json!({"kind": kind, "ago_s": now.saturating_sub(*at) / 1000}),
            );
            json!({"sym": spec.sym, "sector": spec.sector, "book": spec.book.as_str(),
                   "pair": super::world::pair_of(spec.sym), "status": s.status, "mark": s.mark,
                   "change_60s": s.change_60s, "change_5m": s.change_5m, "vol_60s": s.vol_60s,
                   "spread_bps": s.spread_bps, "look": s.look, "agents_here": here,
                   "last_change": last})
        })
        .collect();
    let upcoming = doc::upcoming(t, now)
        .into_iter()
        .map(|(id, kind, target, lands_in)| {
            json!({"id": id, "kind": kind, "target": target, "lands_in_s": lands_in.div_ceil(1000)})
        })
        .collect::<Vec<_>>();
    let reports: Vec<Value> = t.heads[desk]
        .reports
        .iter()
        .filter(|rep| rep["lands_at_ms"].as_u64().unwrap_or(0) + 30_000 > now)
        .map(|rep| {
            let at = rep["lands_at_ms"].as_u64().unwrap_or(0);
            json!({"kind": rep["kind"], "target": rep["target"],
                   "lands_in_s": (at as i64 - now as i64) / 1000, "detail": rep["detail"]})
        })
        .collect();
    let rivals: Vec<Value> = (0..t.heads.len())
        .filter(|d| *d != desk)
        .map(|d| {
            let agents: Vec<String> = o
                .desk_agents(d)
                .filter(|(_, a)| a.active())
                .map(|(i, a)| format!("{}@{} {:+}", a.role.as_str(), a.target, whole(o.pnl(i))))
                .collect();
            json!({"desk": LETTERS[d], "worth": whole(o.worth(d)), "treasury": whole(o.treasury(d)),
                   "agents": agents})
        })
        .collect();
    let last: Vec<Value> = t.heads[desk]
        .turns
        .iter()
        .map(|turn| {
            json!({"s_ago": now.saturating_sub(turn.at_ms) / 1000, "radio": turn.radio,
                   "orders": turn.orders.iter().map(|(o, r)| json!({"order": o, "outcome": r})).collect::<Vec<_>>()})
        })
        .collect();
    let treasury = o.treasury(desk);
    json!({
        "clock": {"phase": t.phase, "stage": t.stage_title(), "left_s": left / 1000,
                  "traded_s": now.saturating_sub(t.setup_ms) / 1000},
        "you": {"desk": LETTERS[desk], "treasury": whole(treasury), "worth": whole(o.worth(desk)),
                "start": whole(r.start_treasury), "rank": t.live_rank(desk),
                "wages_per_min": o.wages_per_min(desk) as f64 * r.tempo, "arrears": treasury < 0,
                "slots": o.slots(desk)},
        "agents": agents,
        "markets": markets,
        "upcoming": upcoming,
        "scout_reports": reports,
        "rivals": rivals,
        "fees": {"hire": whole(r.fee_hire), "fund": whole(r.fee_fund), "withdraw": whole(r.fee_withdraw),
                 "move": whole(r.fee_move), "recall": whole(r.fee_recall)},
        "wages": {"maker": r.wages[0], "trend": r.wages[1], "arb": r.wages[2], "scout": r.wages[3],
                  "per": "minute at tempo 1", "tempo": r.tempo},
        "limits": {"min_capital": whole(r.min_capital), "max_capital": whole(r.max_capital),
                   "max_agents": r.max_agents, "max_per_role": r.max_per_role,
                   "max_scouts": r.max_scouts, "max_orders": r.max_orders_per_turn,
                   "leverage": r.leverage},
        "last_answers": last,
    })
}

/// What the offline heuristic needs from the settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OfflineLimits {
    pub max_orders: usize,
    pub fee_hire: i64,
}

impl OfflineLimits {
    pub fn of(rules: &Rules) -> Self {
        Self {
            max_orders: rules.max_orders_per_turn,
            fee_hire: whole(rules.fee_hire),
        }
    }
}

struct Plan {
    orders: Vec<Value>,
    radio: Vec<String>,
    touched: Vec<String>,
    hired: Vec<String>,
    max: usize,
}

impl Plan {
    fn full(&self) -> bool {
        self.orders.len() >= self.max
    }

    fn push(&mut self, order: Value, agent: Option<&str>, radio: String) {
        if self.full() {
            return;
        }
        if let Some(a) = agent {
            if self.touched.iter().any(|t| t == a) {
                return;
            }
            self.touched.push(a.to_string());
        }
        if order["op"] == "hire" {
            let target = order["target"].as_str().unwrap_or("").to_string();
            if self.hired.contains(&target) {
                return;
            }
            self.hired.push(target);
        }
        self.orders.push(order);
        if self.radio.len() < 2 {
            self.radio.push(radio);
        }
    }
}

fn order(
    op: &str,
    agent_id: Option<&str>,
    role: Option<&str>,
    target: Option<&str>,
    amount: Option<i64>,
) -> Value {
    json!({"op": op, "agent_id": agent_id, "role": role, "target": target, "amount": amount})
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// A linked pair's follower jumps with its gap: no place for a maker or a trend agent.
fn follower(sym: &str) -> bool {
    SPECS.iter().any(|s| s.sym == sym && s.follows.is_some())
}

/// Whether an agent's target covers market `sym`.
fn covers(target: &str, sym: &str) -> bool {
    target == sym || pair_legs(target).is_some_and(|(l, f)| l == sym || f == sym)
}

/// The offline heuristic (the design page, section 5): a seeded function of the observation.
pub(crate) fn offline_answer(obs: &Value, p: &Params, limits: &OfflineLimits, seed: u64) -> Value {
    let mut rng = Rng::new(seed, "desk head");
    let mut plan = Plan {
        orders: Vec::new(),
        radio: Vec::new(),
        touched: Vec::new(),
        hired: Vec::new(),
        max: limits.max_orders,
    };
    let empty = Vec::new();
    let agents = obs["agents"].as_array().unwrap_or(&empty);
    let markets = obs["markets"].as_array().unwrap_or(&empty);
    let you = &obs["you"];
    let start = num(you, "start");
    let treasury = num(you, "treasury");
    let working: Vec<&Value> = agents
        .iter()
        .filter(|a| text(a, "status") == Status::Working.as_str() || text(a, "status") == "moving")
        .collect();
    let market = |sym: &str| markets.iter().find(|m| text(m, "sym") == sym);
    let tempo = num(&obs["wages"], "tempo").max(0.1);
    let ready = num(&obs["clock"], "traded_s") >= ready_s(tempo);

    // (1) Short of money: recall the worst agent.
    if (you["arrears"].as_bool().unwrap_or(false) || treasury < 0.05 * start)
        && let Some(a) = working
            .iter()
            .min_by(|a, b| num(a, "pnl").total_cmp(&num(b, "pnl")))
    {
        let id = text(a, "agent_id");
        plan.push(
            order("recall", Some(id), None, None, None),
            Some(id),
            format!("Cutting {id} to make payroll."),
        );
    }

    // (2) Warnings and scout reports that touch an agent.
    let mut warnings: Vec<(&str, &str)> = Vec::new();
    for list in ["scout_reports", "upcoming"] {
        for w in obs[list].as_array().unwrap_or(&empty) {
            warnings.push((text(w, "kind"), text(w, "target")));
        }
    }
    for (kind, target) in warnings {
        if plan.full() {
            break;
        }
        let legs: Vec<&str> = match pair_legs(target) {
            Some((l, f)) => vec![l, f],
            None => vec![target],
        };
        for a in &working {
            let id = text(a, "agent_id");
            let at = text(a, "target");
            let role = text(a, "role");
            let hit = legs.iter().any(|l| covers(at, l)) || at == target;
            if !hit || !rng.chance(p.heed) {
                continue;
            }
            match (kind, role) {
                ("halt", "maker" | "trend" | "arb") => plan.push(
                    order("recall", Some(id), None, None, None),
                    Some(id),
                    format!("Pulling {at} before the halt."),
                ),
                ("decouple", "arb") => plan.push(
                    order("recall", Some(id), None, None, None),
                    Some(id),
                    format!("Pulling the {at} arb before it comes apart."),
                ),
                ("vol_shift" | "trend_turn", "maker") => {
                    match calm_market(markets, &[at], &mut rng) {
                        Some(to) => plan.push(
                            order("move", Some(id), None, Some(&to), None),
                            Some(id),
                            format!("Moving the {at} maker to {to} before the change."),
                        ),
                        None => plan.push(
                            order("recall", Some(id), None, None, None),
                            Some(id),
                            format!("Pulling the {at} maker."),
                        ),
                    }
                }
                _ => {}
            }
        }
    }
    // A fresh listing is a trend agent's best minute.
    let slots = &you["slots"];
    let cap = ((p.cap_frac * start).round() as i64).clamp(
        num(&obs["limits"], "min_capital") as i64,
        num(&obs["limits"], "max_capital") as i64,
    );
    for m in markets {
        let fresh = m["last_change"]["kind"] == "listed"
            && m["last_change"]["ago_s"].as_u64().unwrap_or(999) < 30;
        let sym = text(m, "sym");
        let mine = working.iter().any(|a| text(a, "target") == sym);
        if fresh
            && !mine
            && num(slots, "trend") >= 1.0
            && treasury > (cap + limits.fee_hire) as f64
            && rng.chance(p.heed)
        {
            plan.push(
                order("hire", None, Some("trend"), Some(sym), Some(cap)),
                None,
                format!("Riding the {sym} listing."),
            );
        }
    }

    // (3) Cut losers.
    for a in &working {
        let id = text(a, "agent_id");
        if num(a, "age_s") > 60.0
            && num(a, "capital") > 0.0
            && num(a, "pnl") < -p.cut * num(a, "capital")
        {
            plan.push(
                order("recall", Some(id), None, None, None),
                Some(id),
                format!(
                    "{} on {} is not working; pulling it.",
                    id,
                    text(a, "target")
                ),
            );
        }
    }

    // (3b) A maker whose market no longer looks calm is moved or pulled; a trend agent on a
    // market gone flat is moved to one that is moving.
    if ready {
        for a in &working {
            let id = text(a, "agent_id");
            let at = text(a, "target");
            let look = market(at).map_or("", |m| text(m, "look"));
            if num(a, "age_s") < 30.0 || text(a, "status") != "working" {
                continue;
            }
            match text(a, "role") {
                "maker" if look != "ranging" && look != "halted" && rng.chance(p.heed) => {
                    match calm_market(markets, &[at], &mut rng) {
                        Some(to) => plan.push(
                            order("move", Some(id), None, Some(&to), None),
                            Some(id),
                            format!("{at} is no place for a maker now; over to {to}."),
                        ),
                        None => plan.push(
                            order("recall", Some(id), None, None, None),
                            Some(id),
                            format!("{at} is no place for a maker now."),
                        ),
                    }
                }
                "trend" if look == "ranging" && rng.chance(p.churn) => {
                    let taken: Vec<String> = working
                        .iter()
                        .map(|w| text(w, "target").to_string())
                        .collect();
                    if let Some(to) = moving_market(markets, &taken) {
                        plan.push(
                            order("move", Some(id), None, Some(&to), None),
                            Some(id),
                            format!("{at} has gone flat; {to} is moving."),
                        );
                    }
                }
                _ => {}
            }
        }
    }

    // (4) Move the slowest trend agent to the fastest market it is not on.
    if rng.chance(p.churn) {
        let trend: Vec<&&Value> = working
            .iter()
            .filter(|a| text(a, "role") == "trend")
            .collect();
        let slowest = trend.iter().min_by(|a, b| {
            let ma = market(text(a, "target")).map_or(0.0, |m| num(m, "change_5m").abs());
            let mb = market(text(b, "target")).map_or(0.0, |m| num(m, "change_5m").abs());
            ma.total_cmp(&mb)
        });
        if let Some(a) = slowest {
            let at = text(a, "target");
            let here = market(at).map_or(0.0, |m| num(m, "change_5m").abs());
            let best = markets
                .iter()
                .filter(|m| text(m, "status") == "trading" && !follower(text(m, "sym")))
                .filter(|m| {
                    !working
                        .iter()
                        .any(|w| covers(text(w, "target"), text(m, "sym")))
                })
                .max_by(|x, y| {
                    num(x, "change_5m")
                        .abs()
                        .total_cmp(&num(y, "change_5m").abs())
                });
            if let Some(m) = best
                && num(m, "change_5m").abs() > 2.0 * here + 0.3
            {
                let id = text(a, "agent_id");
                let to = text(m, "sym");
                plan.push(
                    order("move", Some(id), None, Some(to), None),
                    Some(id),
                    format!("{to} is the mover; switching from {at}."),
                );
            }
        }
    }

    // (5) Hire toward the desk's mix: roles furthest under their weight first, each where it
    // suits. Makers and trend agents wait until the markets have shown their character.
    let count = |role: &str| working.iter().filter(|a| text(a, "role") == role).count() as f64;
    let total: u32 = p.roles.iter().sum();
    let mut active = working.len();
    let mut spent = 0i64;
    while !plan.full() && active < p.agents && total > 0 {
        let hired_all = plan.orders.iter().filter(|o| o["op"] == "hire").count() as f64;
        if num(slots, "all") - hired_all < 1.0 {
            break;
        }
        let mut wanted: Vec<(f64, Role)> = Vec::new();
        for role in super::bots::ROLES {
            let w = p.roles[role.index()];
            let hired_now = plan
                .orders
                .iter()
                .filter(|o| o["op"] == "hire" && o["role"] == role.as_str())
                .count() as f64;
            if w == 0 || num(slots, role.as_str()) - hired_now < 1.0 {
                continue;
            }
            if matches!(role, Role::Maker | Role::Trend) && !ready {
                continue;
            }
            let gap = f64::from(w) / f64::from(total) * p.agents as f64
                - count(role.as_str())
                - hired_now;
            if gap > 0.0 {
                wanted.push((gap, role));
            }
        }
        wanted.sort_by(|a, b| b.0.total_cmp(&a.0));
        let taken: Vec<String> = plan
            .hired
            .iter()
            .cloned()
            .chain(working.iter().map(|a| text(a, "target").to_string()))
            .collect();
        let mut chosen = None;
        for (_, role) in wanted {
            let amount = if role == Role::Scout { 0 } else { cap };
            if treasury - (spent + amount + limits.fee_hire) as f64 <= 0.0 {
                continue;
            }
            let target = match role {
                Role::Maker => calm_market(
                    markets,
                    &taken.iter().map(String::as_str).collect::<Vec<_>>(),
                    &mut rng,
                ),
                Role::Trend => moving_market(markets, &taken),
                // The thin pair cannot beat its spreads (the design page, section 2).
                Role::Arb => PAIRS
                    .iter()
                    .filter(|pair| **pair == "OIL/GAS" && !taken.iter().any(|h| h == *pair))
                    .min_by_key(|pair| {
                        markets
                            .iter()
                            .filter(|m| text(m, "pair") == **pair)
                            .map(|m| {
                                m["agents_here"].as_array().map_or(0, |a| {
                                    a.iter()
                                        .filter(|x| x.as_str().is_some_and(|s| s.ends_with(":arb")))
                                        .count()
                                })
                            })
                            .max()
                            .unwrap_or(0)
                    })
                    .map(|pair| pair.to_string()),
                Role::Scout => scout_sector(markets, &working, &plan.hired, &mut rng),
            };
            if let Some(target) = target {
                chosen = Some((role, target, amount));
                break;
            }
        }
        let Some((role, target, amount)) = chosen else {
            break;
        };
        let line = match role {
            Role::Maker => format!("A maker on {target}, it's calm."),
            Role::Trend => format!("Trend agent on {target}, it's moving."),
            Role::Arb => format!("Arb on {target}."),
            Role::Scout => format!("Scout on {target}."),
        };
        let before = plan.orders.len();
        plan.push(
            order(
                "hire",
                None,
                Some(role.as_str()),
                Some(&target),
                Some(amount),
            ),
            None,
            line,
        );
        if plan.orders.len() == before {
            break;
        }
        spent += amount + limits.fee_hire;
        active += 1;
    }
    json!({"radio": plan.radio.join(" "), "orders": plan.orders})
}

/// The market trending hardest for its noise, among those that look trending.
fn moving_market(markets: &[Value], taken: &[String]) -> Option<String> {
    markets
        .iter()
        .filter(|m| {
            text(m, "status") == "trading"
                && text(m, "look").starts_with("trending")
                && !follower(text(m, "sym"))
                && !taken.iter().any(|t| t == text(m, "sym"))
        })
        .max_by(|x, y| {
            let sx = num(x, "change_5m").abs() / num(x, "vol_60s").max(0.01);
            let sy = num(y, "change_5m").abs() / num(y, "vol_60s").max(0.01);
            sx.total_cmp(&sy)
        })
        .map(|m| text(m, "sym").to_string())
}

/// The sector holding most of the desk's capital without a scout, else one at random.
fn scout_sector(
    markets: &[Value],
    working: &[&Value],
    hired: &[String],
    rng: &mut Rng,
) -> Option<String> {
    let mut by_sector: Vec<(f64, &str)> = SECTORS
        .iter()
        .filter(|s| {
            !working
                .iter()
                .any(|a| text(a, "role") == "scout" && text(a, "target") == **s)
                && !hired.iter().any(|h| h == *s)
        })
        .map(|s| {
            let held: f64 = working
                .iter()
                .filter(|a| {
                    markets.iter().any(|m| {
                        text(m, "sector") == *s && covers(text(a, "target"), text(m, "sym"))
                    })
                })
                .map(|a| num(a, "capital"))
                .sum();
            (held, *s)
        })
        .collect();
    by_sector.sort_by(|a, b| b.0.total_cmp(&a.0));
    match by_sector.first() {
        Some((held, s)) if *held > 0.0 => Some(s.to_string()),
        _ => rng.pick(&by_sector).map(|(_, s)| s.to_string()),
    }
}

/// The calmest ranging market without one of `avoid`'s agents: fewest makers, thick first.
fn calm_market(markets: &[Value], avoid: &[&str], rng: &mut Rng) -> Option<String> {
    let makers = |m: &Value| {
        m["agents_here"].as_array().map_or(0, |a| {
            a.iter()
                .filter(|x| x.as_str().is_some_and(|s| s.ends_with(":maker")))
                .count()
        })
    };
    let mut ok: Vec<&Value> = markets
        .iter()
        .filter(|m| text(m, "status") == "trading" && text(m, "look") == "ranging")
        .filter(|m| !follower(text(m, "sym")))
        .filter(|m| !avoid.iter().any(|a| covers(a, text(m, "sym"))))
        .collect();
    if ok.is_empty() {
        return None;
    }
    rng.shuffle(&mut ok);
    ok.sort_by_key(|m| (makers(m), text(m, "book") != "thick"));
    ok.first().map(|m| text(m, "sym").to_string())
}
