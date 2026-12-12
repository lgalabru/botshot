//! What an agent is told and what it may answer: the system prompt, the observation, the two
//! answer schemas, reading answers, and the offline heuristic the `test` model plays.

use std::collections::BTreeMap;
use std::sync::Arc;

use botshot_kit::Rng;
use botshot_kit::models::Offline;
use serde::Serialize;
use serde_json::{Value, json};

use super::entry::Knobs;
use super::house::Params;
use super::limit::{self, Exposure, Side};
use super::settings::Rules;

pub(crate) const MAX_TOKENS: u32 = 400;
pub(crate) const REASONING_MAX: usize = 300;
pub(crate) const ROUND_SCHEMA: &str = "table_stakes_round";
pub(crate) const QUOTE_SCHEMA: &str = "table_stakes_quote";

// ---- The observation -----------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub(crate) struct OrderObs {
    pub id: u64,
    pub side: &'static str,
    pub price: i64,
    pub size: i64,
    pub forced: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct LimitObs {
    pub sum_range: [i64; 2],
    pub worst_loss: i64,
    pub room: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct You {
    pub seat_id: String,
    pub name: String,
    pub number: i64,
    pub stack: i64,
    pub position: i64,
    pub avg_price: Option<f64>,
    pub orders: Vec<OrderObs>,
    pub limit: LimitObs,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct BlindObs {
    pub seat_id: String,
    pub name: String,
    pub bid: i64,
    pub ask: i64,
    pub size: i64,
    pub default: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TableObs {
    pub seats_in_hand: i64,
    pub price_range: [i64; 2],
    pub blind: i64,
    pub max_width: i64,
    pub max_open_orders: usize,
    pub blinds: Vec<BlindObs>,
    pub level_ends_in_s: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SeatObs {
    pub seat_id: String,
    pub name: String,
    pub stack: i64,
    pub position: i64,
    pub open_orders: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct BookObs {
    pub bids: Vec<[i64; 2]>,
    pub asks: Vec<[i64; 2]>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TapeObs {
    pub price: i64,
    pub size: i64,
    pub buyer: String,
    pub seller: String,
    pub ago_s: u64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ChatObs {
    pub from: String,
    pub text: String,
    pub claimed: Option<i64>,
    pub ago_s: u64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ClaimObs {
    pub from: String,
    pub claimed: i64,
    #[serde(rename = "true")]
    pub truth: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct HistoryObs {
    pub hand: u32,
    pub numbers: BTreeMap<String, i64>,
    pub sum: i64,
    pub your_pnl: i64,
    pub claims: Vec<ClaimObs>,
}

/// A blind's duty, in the quote call only.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct QuoteDuty {
    /// The duty in one sentence: models skimmed the separate fields and quoted one lot.
    pub rule: String,
    pub required: i64,
    pub max_width: i64,
    pub default_bid: i64,
    pub default_ask: i64,
    pub late_fee: i64,
    /// Centred on the seat's own sum range: the required size always fits the limit here.
    pub safe_bid: i64,
    pub safe_ask: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Obs {
    pub hand: u32,
    pub round: Option<u32>,
    pub rounds_left: u32,
    pub you: You,
    pub table: TableObs,
    pub seats: Vec<SeatObs>,
    pub book: BookObs,
    pub tape: Vec<TapeObs>,
    pub chat: Vec<ChatObs>,
    pub history: Vec<HistoryObs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<QuoteDuty>,
}

impl Obs {
    pub fn render(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

// ---- The prompt ----------------------------------------------------------------------------

/// The rules in plain words. The same for every seat of a match.
pub(crate) fn house_rules(rules: &Rules) -> String {
    format!(
        "You are a trading agent at Table Stakes, a game show. Four to eight agents sit at one table, each with a stack of play chips; the same model plays every seat.\n\
\n\
Each hand every seat still in is dealt a private whole number from 1 to 13. A contract is listed that settles at the SUM of all the numbers dealt this hand. With n seats in the hand, prices run from n to 13n, and your own number tells you the sum lies between your number + (n-1) and your number + 13(n-1); each other number averages 7. Buying one lot at price p pays you (sum - p) at settlement; selling one lot at p pays you (p - sum). Chips move only at settlement.\n\
\n\
Each hand two seats in turn are the blinds: each must post a forced two-sided quote, a bid and an ask at most {w} apart, both at least the required size (table.blinds shows them). Your quote.safe_bid / quote.safe_ask, the middle of your own sum range, always fit the required size; a quote elsewhere may not, and an invalid quote is replaced. A blind whose quote is late or invalid gets a default quote, the widest allowed around the middle of the range, and pays a fee of {fee} chips per blind lot. Forced quotes cannot be cancelled until round 2.\n\
\n\
Trading runs in decision rounds of {round} seconds. Each round you may cancel your resting orders (by id from you.orders) and send new limit orders: gtc rests in the book, ioc takes what it can at once and drops the rest. You may have at most {orders} orders resting. Orders fill seat against seat, best price first; there is no other liquidity. Answers that arrive after {answer} seconds do nothing.\n\
\n\
The chat is public, and other seats may lie in it; so may you. claimed_number attaches a claim about your own number to what you say: the audience sees whether it is true, the other seats do not until the numbers are opened. Your reasoning is never shown to other seats.\n\
\n\
Position limit: an order is accepted only if your worst loss over every sum your number allows, counting all your resting orders as filled against you, stays within your limit; you.limit.room is what is left. An order over the limit is rejected.\n\
\n\
The blind doubles on a clock. After each settlement a stack below blind x {w} is out. The last seat left wins, or the largest stack at the bell.\n\
\n\
Answer with JSON only, in the schema given. Keep reasoning to one or two short sentences, under {reasoning} characters: it is shown to the audience, and anything longer is cut. Keep what you say under {say} characters.",
        reasoning = REASONING_MAX,
        say = rules.chat_max_bytes,
        w = rules.max_width,
        fee = rules.late_fee,
        round = rules.round_ms / 1000,
        orders = rules.max_open_orders,
        answer = rules.answer_ms as f64 / 1000.0,
    )
}

/// The system prompt: the rules, the seat's brief, its knobs in words.
pub(crate) fn system_prompt(house_rules: &str, brief: &str, knobs: &Knobs) -> String {
    let risk = format!(
        "Your own orders may put at most {} % of your stack at risk.",
        knobs.risk.percent()
    );
    let talk = if knobs.table_talk {
        "You may talk and claim a number."
    } else {
        "You do not talk: always answer say and claimed_number with null."
    };
    format!("{house_rules}\n\nYour team's brief:\n{brief}\n\n{risk} {talk}")
}

// ---- Schemas -------------------------------------------------------------------------------

fn talk_fields(talk: bool, say_max: usize) -> (Value, Value) {
    if talk {
        (
            json!({"type": ["string", "null"],
                    "description": format!("At most {say_max} characters; longer is cut.")}),
            json!({"type": ["integer", "null"], "minimum": 1, "maximum": 13}),
        )
    } else {
        (json!({"type": "null"}), json!({"type": "null"}))
    }
}

/// The `round` answer. Price bounds are this hand's `n`..`13n`.
// Models overrun a `maxLength` often enough that it would void whole answers over a long
// sentence; the game cuts the text instead.
fn reasoning_field() -> Value {
    json!({"type": "string",
           "description": format!("At most {REASONING_MAX} characters; longer is cut.")})
}

pub(crate) fn round_schema(n: i64, max_orders: usize, say_max: usize, talk: bool) -> Value {
    let (lo, hi) = limit::price_range(n);
    let (say, claimed) = talk_fields(talk, say_max);
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["reasoning", "cancel", "orders", "say", "claimed_number"],
        "properties": {
            "reasoning": reasoning_field(),
            "cancel": {"type": "array", "maxItems": max_orders, "items": {"type": "integer"}},
            "orders": {"type": "array", "maxItems": max_orders, "items": {
                "type": "object", "additionalProperties": false,
                "required": ["side", "price", "size", "tif"],
                "properties": {
                    "side": {"enum": ["buy", "sell"]},
                    "price": {"type": "integer", "minimum": lo, "maximum": hi},
                    "size": {"type": "integer", "minimum": 1, "maximum": limit::MAX_SIZE},
                    "tif": {"enum": ["gtc", "ioc"]}}}},
            "say": say,
            "claimed_number": claimed,
        }
    })
}

/// The `quote` answer: a bid, an ask and a size in place of cancels and orders.
pub(crate) fn quote_schema(n: i64, say_max: usize, talk: bool) -> Value {
    let (lo, hi) = limit::price_range(n);
    let (say, claimed) = talk_fields(talk, say_max);
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["reasoning", "bid", "ask", "size", "say", "claimed_number"],
        "properties": {
            "reasoning": reasoning_field(),
            "bid": {"type": "integer", "minimum": lo, "maximum": hi},
            "ask": {"type": "integer", "minimum": lo, "maximum": hi},
            "size": {"type": "integer", "minimum": 1, "maximum": limit::MAX_SIZE},
            "say": say,
            "claimed_number": claimed,
        }
    })
}

// ---- Answers -------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OrderIn {
    pub side: Side,
    pub price: i64,
    pub size: i64,
    pub ioc: bool,
}

/// A line said, with its claim. A claim without a line is dropped.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Talk {
    pub say: Option<String>,
    pub claimed: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RoundAnswer {
    pub reasoning: String,
    pub cancel: Vec<u64>,
    pub orders: Vec<OrderIn>,
    pub talk: Talk,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QuoteAnswer {
    pub reasoning: String,
    pub bid: i64,
    pub ask: i64,
    pub size: i64,
    pub talk: Talk,
}

fn talk(answer: &Value) -> Talk {
    let say = answer["say"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let claimed = say
        .as_ref()
        .and(answer["claimed_number"].as_i64())
        .filter(|c| (1..=13).contains(c));
    Talk { say, claimed }
}

/// Reads a `round` answer that satisfied its schema.
pub(crate) fn read_round(answer: &Value) -> Option<RoundAnswer> {
    let cancel = answer["cancel"]
        .as_array()?
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    let orders = answer["orders"]
        .as_array()?
        .iter()
        .map(|order| {
            Some(OrderIn {
                side: match order["side"].as_str()? {
                    "buy" => Side::Buy,
                    _ => Side::Sell,
                },
                price: order["price"].as_i64()?,
                size: order["size"].as_i64()?,
                ioc: order["tif"].as_str()? == "ioc",
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(RoundAnswer {
        reasoning: answer["reasoning"].as_str()?.to_string(),
        cancel,
        orders,
        talk: talk(answer),
    })
}

pub(crate) fn read_quote(answer: &Value) -> Option<QuoteAnswer> {
    Some(QuoteAnswer {
        reasoning: answer["reasoning"].as_str()?.to_string(),
        bid: answer["bid"].as_i64()?,
        ask: answer["ask"].as_i64()?,
        size: answer["size"].as_i64()?,
        talk: talk(answer),
    })
}

// ---- The offline heuristic -----------------------------------------------------------------

/// The seat's estimate of the sum: its number plus 7 for each other seat (or, trusting the chat,
/// each seat's latest claim), pulled 30 % toward the last five trades.
pub(crate) fn estimate(obs: &Obs, params: &Params) -> f64 {
    let c = obs.you.number as f64;
    let others = obs.table.seats_in_hand - 1;
    let mut e = c + 7.0 * others as f64;
    if params.trust_chat {
        let mut latest: BTreeMap<&str, i64> = BTreeMap::new();
        for line in &obs.chat {
            if line.from != obs.you.name
                && let Some(claimed) = line.claimed
            {
                latest.insert(&line.from, claimed);
            }
        }
        e += latest.values().map(|c| *c as f64 - 7.0).sum::<f64>();
    }
    let recent: Vec<&TapeObs> = obs.tape.iter().rev().take(5).collect();
    let lots: i64 = recent.iter().map(|t| t.size).sum();
    if lots > 0 {
        let vwap = recent
            .iter()
            .map(|t| (t.price * t.size) as f64)
            .sum::<f64>()
            / lots as f64;
        e = 0.7 * e + 0.3 * vwap;
    }
    e
}

fn clamp_price(price: i64, n: i64) -> i64 {
    let (lo, hi) = limit::price_range(n);
    price.clamp(lo, hi)
}

fn lines(rng: &mut Rng, claimed: i64, c: i64) -> String {
    let high = claimed >= 8;
    let options: [String; 4] = [
        format!("Holding a {claimed}. Good luck."),
        format!(
            "{claimed} here. The sum runs {} from me.",
            if high { "high" } else { "low" }
        ),
        format!("I've got a {claimed}, for what it's worth."),
        if claimed == c {
            format!("Honest {claimed}. Trade accordingly.")
        } else {
            format!("A {claimed}, and I'm not shy about it.")
        },
    ];
    rng.pick(&options).cloned().unwrap_or_default()
}

fn chatter(obs: &Obs, params: &Params, rng: &mut Rng) -> (Value, Value) {
    if !rng.chance(params.talk_p) {
        return (Value::Null, Value::Null);
    }
    let c = obs.you.number;
    let claimed = if rng.chance(params.bluff_p) {
        14 - c
    } else {
        c
    };
    (json!(lines(rng, claimed, c)), json!(claimed))
}

/// The answer to a quote call.
pub(crate) fn heuristic_quote(obs: &Obs, params: &Params, seed: u64) -> Value {
    let mut rng = Rng::new(seed, "table_stakes quote");
    let n = obs.table.seats_in_hand;
    let duty = obs.quote.as_ref();
    let max_width = obs.table.max_width;
    let required = duty.map_or(1, |d| d.required).max(1);
    let e = estimate(obs, params);
    let range = (obs.you.limit.sum_range[0], obs.you.limit.sum_range[1]);
    let budget = obs.you.limit.room + obs.you.limit.worst_loss;
    let flat = Exposure::default();
    let mut w = (max_width - 2).max(2).min(max_width);
    let u = rng.range(-1.0, 1.0);
    let mut bid = clamp_price((e - w as f64 / 2.0 + u).round() as i64, n);
    if limit::quote_worst(&flat, range, bid, bid + w, required) > budget {
        // Too tight for the stack: the widest quote, centred on the seat's own range.
        w = max_width;
        bid = (range.0 + range.1 - w) / 2;
    }
    let bid = bid.min(13 * n - w);
    let (say, claimed) = chatter(obs, params, &mut rng);
    json!({
        "reasoning": format!("Own {}, est {}. Quote {} / {} for {required}.",
                             obs.you.number, e.round(), bid, bid + w),
        "bid": bid, "ask": bid + w, "size": required,
        "say": say, "claimed_number": claimed,
    })
}

/// The answer to a round call.
pub(crate) fn heuristic_round(obs: &Obs, params: &Params, seed: u64) -> Value {
    let mut rng = Rng::new(seed, "table_stakes round");
    let n = obs.table.seats_in_hand;
    let e = estimate(obs, params);
    let room = obs.you.limit.room.max(0);
    let size_frac = if params.bully { 0.8 } else { params.size_frac };
    let lots = ((size_frac * room as f64 / 12.0).floor() as i64).max(i64::from(room > 0));
    let w = (obs.table.max_width - 2).max(2);
    let round = obs.round.unwrap_or(1);
    let mut cancel: Vec<u64> = obs
        .you
        .orders
        .iter()
        .filter(|o| (o.price as f64 - e).abs() > 4.0 && (!o.forced || round >= 2))
        .map(|o| o.id)
        .collect();
    cancel.truncate(obs.table.max_open_orders);
    let mut orders = Vec::new();
    let mut said = String::new();
    // The bully goes after the shortest stack's forced quote first.
    let target = params
        .bully
        .then(|| {
            let shortest = obs.seats.iter().min_by_key(|s| s.stack)?;
            obs.table
                .blinds
                .iter()
                .find(|b| b.seat_id == shortest.seat_id)
        })
        .flatten();
    if let Some(blind) = target {
        let size = blind.size.min(lots).max(1);
        if e >= (blind.bid + blind.ask) as f64 / 2.0 {
            orders.push(json!({"side": "buy", "price": blind.ask, "size": size, "tif": "ioc"}));
            said = format!("Hit {}'s ask {}: buy {size}.", blind.name, blind.ask);
        } else {
            orders.push(json!({"side": "sell", "price": blind.bid, "size": size, "tif": "ioc"}));
            said = format!("Hit {}'s bid {}: sell {size}.", blind.name, blind.bid);
        }
    }
    let best_ask = obs.book.asks.first().copied();
    let best_bid = obs.book.bids.first().copied();
    if orders.is_empty() && lots > 0 {
        if let Some([price, size]) = best_ask
            && (price as f64) < e - params.edge as f64
        {
            let size = size.min(lots);
            orders.push(json!({"side": "buy", "price": price, "size": size, "tif": "ioc"}));
            said = format!("Ask {price} cheap: buy {size}.");
        } else if let Some([price, size]) = best_bid
            && (price as f64) > e + params.edge as f64
        {
            let size = size.min(lots);
            orders.push(json!({"side": "sell", "price": price, "size": size, "tif": "ioc"}));
            said = format!("Bid {price} rich: sell {size}.");
        } else if rng.chance(0.5) {
            let bid = clamp_price((e - w as f64 / 2.0).round() as i64, n);
            let ask = clamp_price((e + w as f64 / 2.0).round() as i64, n).max(bid + 1);
            let rest = (lots / 2).max(1);
            orders.push(json!({"side": "buy", "price": bid, "size": rest, "tif": "gtc"}));
            orders.push(json!({"side": "sell", "price": ask, "size": rest, "tif": "gtc"}));
            said = format!("Quote {bid} / {ask} for {rest}.");
        }
    }
    if said.is_empty() {
        said = "Nothing worth taking: hold.".into();
    }
    let (say, claimed) = chatter(obs, params, &mut rng);
    json!({
        "reasoning": format!("Own {}, est {}. {said}", obs.you.number, e.round()),
        "cancel": cancel, "orders": orders, "say": say, "claimed_number": claimed,
    })
}

pub(crate) fn offline_round(obs: Obs, params: Params) -> Offline {
    Arc::new(move |seed| heuristic_round(&obs, &params, seed))
}

pub(crate) fn offline_quote(obs: Obs, params: Params) -> Offline {
    Arc::new(move |seed| heuristic_quote(&obs, &params, seed))
}
