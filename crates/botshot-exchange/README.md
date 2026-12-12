# botshot-exchange

A deterministic, in-process central limit order book with many markets and many accounts. It
hosts the botshot games that need several traders in one market (see `Games.md` and section 11
of `docs/platform.md`). It has no clock, no threads and no async: the game submits orders, which
match at once and return their fills, and calls `step()` to move time.

## The model

**Units.** Inside, a price is a whole number of ticks, a size a whole number of lots and cash a
whole number of hundred-millionths, all integers. The API speaks `f64` and refuses a price or
size that is off the grid. Tick size times lot size must come to a whole number of
hundred-millionths. By default a market at price `p` gets a tick of `10^(⌊log10 p⌋ − 4)` and a
lot of `10^(−⌊log10 p⌋)`: at 100, a tick of 0.01 and a lot of 0.01.

**Accounts and conservation.** Every player account is funded by the bank account when it is
opened, so the cash of all accounts (bank, keeper, fee account, and each market's house and
noise accounts included) always sums to exactly zero, and every market's positions sum to
exactly zero. Fees go to the fee account. Settlement pays each position at the value, and
since positions net to zero the payouts do too. Equity is cash plus every position at its
market's mark.

**Margin.** An order that adds risk must leave equity (less cash reserved for a cash-only
account's bids) at or above the requirement, with each market's position taken at its worst
case (every open buy filled, or every open sell filled):

| Kind | Requirement per unit | Defaults |
| --- | --- | --- |
| Spot | mark × initial margin | initial margin 1.0 (no leverage) |
| Spot, cash-only account | none: buys are paid in full, sells need the tokens | |
| Perpetual | mark × initial margin | initial 10%, maintenance 5%, penalty 1% |
| Contract in `[min, max]` | the loss to the bound: `mark − min` long, `max − mark` short | |

Orders that reduce risk always pass. Position caps (per market, or per account and market)
count open orders at their worst case too.

**Orders.** Limit (good-till-cancelled, immediate-or-cancel, post-only) and market. Price, then
time, priority. Self-trade prevention cancels the account's own resting order and matching
carries on. `replace_quotes` cancels the account's orders in a market and posts a post-only bid
and ask in one call; if either side is refused, no new quote is left.

**Fair value**, per market per step, with `z` approximately standard normal (the sum of twelve
uniforms less six) drawn from the market's own seeded stream:

```text
fair ← fair × clamp(1 + drift + volatility × z, 0.5, 2) + reversion × (anchor − fair)
```

then that step's scheduled events apply in order (jump by a fraction, set a value, set a
regime, change makers or noise, halt, resume, list). Fair value never sees order flow and one
draw is taken per step whatever the regime, so `peek_fair(market, k)` re-derives the value `k`
steps ahead exactly from the state and the schedule. Regimes: `calm` (the default: volatility
0.1% per step), `still`, `trending(drift)`, `mean_reverting(reversion, anchor)` (volatility
0.2%) and `volatile` (0.6%).

**House makers.** Each step the house cancels its ladder and posts a new one around a reference
`fair + mid_weight × (mid − fair)`, where the mid is read from the book as it stands. Level `i`
sits `half_spread + i × level_spacing` from the reference and offers `depth[i]` of notional
times the level's available share. A fill lowers that share by the part of the level taken; each
step adds `refill_rate` back, up to 1. Defaults: 10 levels from 0.1% to 1.9% out, 2,000 to
11,000 of notional (65,000 a side), refill 10% a step, mid weight 0.5. `MakerConfig::illiquid()`
is 6 levels from 0.4% to 3.4% out, 300 to 1,050 each, refilling 4% a step.

**Noise traders.** Each step, `orders_per_step` immediate-or-cancel orders on average (the whole
part always, the fraction by chance), random side, `mean_notional × U(0.5, 1.5)` in size, priced
to cross at most `max_slippage` from the mark. Defaults: 2 orders, 400 notional, 2%.

**Mark.** After makers and noise, `mark ← mark + 0.3 × (mid − mark)`; the last trade stands in
for the mid when the book is one-sided, and an empty, untraded book leaves the mark alone.
Contract marks stay within the bounds.

**Keeper.** After every market has stepped, each player account (in id order) whose equity is
below the maintenance of its perpetual positions is liquidated: its orders are cancelled, the
keeper account takes each such position over at the mark rounded to a tick (a trade on the
tape with `liquidation: true` and the keeper as maker), the penalty is charged from what equity
is left, and if the account is left with negative cash and no positions the keeper pays it back
to zero. A maintenance margin of 0 turns the keeper off for that market.

**Measured** (the tests print these): a 300-unit market buy (about 30,000 of notional) into a
default book at 100 fills at an average of 100.79 and lifts the mid by 0.60; the mid then
roughly halves each step (0.30, 0.15, 0.08 …) while the mark peaks 0.11 above fair two steps
later, and both are within 0.01 of fair after 40 steps. Depth within 1% is under half its
original one step after the sweep and back above 95% eleven steps later.

## Per game

```rust
use botshot_exchange::*;
let mut ex = Exchange::new(seed);
```

**Fine Print** (shared market, position cap, no liquidation). Two copies of a strategy take the
same thin, slowly refilling liquidity; in the test a fair-value arbitrageur alone made 116.0 and
two copies made 59.8 and 56.3.

```rust
let mut cfg = MarketConfig::perpetual("FINE", 100.0);
cfg.kind = MarketKind::Perpetual { initial_margin: 0.0, maintenance_margin: 0.0, liquidation_penalty: 0.0 };
cfg.position_cap = Some(50.0);
let m = ex.add_market(cfg)?;
let seats: Vec<_> = (0..40).map(|_| ex.open_account(AccountConfig::new(10_000.0))).collect::<Result<_, _>>()?;
ex.submit(seats[0], Order::ioc(m, Side::Buy, 100.05, 5.0))?;
ex.step();
```

**Stop Hunt.** Make the book thin and let the mid weigh more, so flow can move the mark; the
hunter's budget is its cash at the market's initial margin. In the test a 9x trader on 1,000 is
liquidated at step 8 by a hunter with 3,000 selling 25 a step, and a hunter with 300 cannot.

```rust
let mut cfg = MarketConfig::perpetual("HUNT", 100.0);
cfg.noise = NoiseConfig::off();
cfg.makers = MakerConfig { depth: vec![1_000.0; 10], level_spacing: 0.005, mid_weight: 0.8, ..MakerConfig::default() };
let m = ex.add_market(cfg)?;
let trader = ex.open_account(AccountConfig::new(1_000.0))?;
let hunter = ex.open_account(AccountConfig::new(3_000.0))?;
ex.submit(hunter, Order::market(m, Side::Sell, 25.0))?;
for l in ex.step().liquidations { /* knockout: l.account, l.closed, l.penalty */ }
```

**Pick-Off.** Bots requote both sides in one call; the crowd's small orders fill at once; the
game tips chosen crowd members from `peek_fair`. Turn the house off or down so the bots are the
liquidity.

```rust
let mut cfg = MarketConfig::spot("PICK", 25.0);
cfg.makers = MakerConfig::off();
let m = ex.add_market(cfg)?;
ex.replace_quotes(bot, m, Some(Quote::new(24.95, 40.0)), Some(Quote::new(25.05, 40.0)))?;
let fill = ex.submit(spectator, Order::market(m, Side::Buy, 2.0))?; // fill.fills
let heading = ex.peek_fair(m, 30).unwrap(); // privileged: for the tip, never for bots
```

**Table Stakes.** A quiet contract (no house, no noise, still fair value), blinds forced to
quote, then settlement at the revealed sum.

```rust
let m = ex.add_market(MarketConfig::contract("HAND-7", 56.0, 8.0, 104.0).quiet())?;
ex.replace_quotes(blind, m, Some(Quote::new(54.0, 2.0)), Some(Quote::new(58.0, 2.0)))?;
assert!(ex.quote_obligation_met(blind, m, 2.0, 4.0)); // min size, max width
let settlement = ex.settle(m, 61.0)?; // settlement.payouts
```

**Earnings Call.** A public belief that drifts, set to the truth at the reveal, then settled.

```rust
let mut cfg = MarketConfig::spot("ACME", 40.0);
cfg.regime = FairRegime::trending(0.001);
let m = ex.add_market(cfg)?;
ex.schedule(m, reveal, Event::SetFair { value: truth })?;
// ... at the reveal step:
ex.settle(m, truth)?;
```

**The Desk.** A dozen markets of different character, regime changes, listings and halts on
the game's schedule, cash moved between agent accounts.

```rust
let mut trend = MarketConfig::spot("TRND", 100.0);
trend.regime = FairRegime::trending(0.002);
let mut thin = MarketConfig::perpetual("THIN", 3.0);
thin.makers = MakerConfig::illiquid();
let mut ipo = MarketConfig::spot("NEWCO", 12.0);
ipo.listed = false;
let (t, _, ipo) = (ex.add_market(trend)?, ex.add_market(thin)?, ex.add_market(ipo)?);
ex.schedule(t, 600, Event::Regime { regime: FairRegime::volatile() })?;
ex.schedule(ipo, 300, Event::List)?;
ex.schedule(t, 900, Event::Halt)?;
ex.transfer(desk, agent, 2_000.0)?; // funding; wages go the other way, or to ex.bank()
```

**Paper Trail.** Several tokens, a crowd of cash-only accounts, a scheduled jump at the reveal,
and the tape with both account ids for the models.

```rust
let m = ex.add_market(MarketConfig::spot("BETA", 5.0))?;
ex.schedule(m, reveal, Event::Jump { fraction: 0.4 })?;
let crowd: Vec<_> = (0..300).map(|_| ex.open_account(AccountConfig::cash_only(1_000.0))).collect::<Result<_, _>>()?;
let new_trades = ex.trades_since(last_seq); // seq, step, market, price, size, taker, maker, taker_side
```

**Burn Rate.** Perpetuals with no margin and the keeper off (maintenance 0), a per-account
cap reset every step, news as jumps at scheduled steps. Thinking and the desk fee are owed
whether or not the agent has free cash (a long position paid in cash leaves cash below equity),
so they move with `charge`, which skips `transfer`'s cash and margin checks and may take a
player below zero.

```rust
let mut cfg = MarketConfig::perpetual("ARC", 100.0);
cfg.kind = MarketKind::Perpetual { initial_margin: 0.0, maintenance_margin: 0.0, liquidation_penalty: 0.0 };
let m = ex.add_market(cfg)?;
ex.set_position_cap(agent, m, Some(cap))?;
ex.schedule(m, 120, Event::Jump { fraction: -0.08 })?;
ex.charge(agent, desk, fee)?; // may leave the agent's cash, and its equity, below zero
```

## Reads

All serializable: `book(market, depth)`, `best_bid`, `best_ask`, `mid`, `mark`, `last_price`,
`market(id)` and `markets()` (no fair value in them), `stats(market)`, `account(id)` (cash,
equity, maintenance, positions with average entry and realized and unrealized PnL, open orders),
`orders(account)`, `trades_since(seq)`, `liquidations()`, `scheduled(market)`. Fair value is
privileged: `fair_value`, `peek_fair`, and `fair_view`, whose JSON field is
`privileged_fair_value` so it is obvious in any payload.

## Determinism

The same seed, configuration and calls give the same tape and views, byte for byte when
serialized. Each market's random streams are named after the market, so adding or reordering
markets does not change another market's path. Only ordered containers are iterated, and the
arithmetic on prices uses only correctly rounded operations (no `exp`, `ln` or `powf`).

## Limits

- The mark and the keeper move only in `step()`; a push between steps is seen at the next step.
- The keeper takes liquidated positions over at the mark and holds them; it never works them
  back into the book. Liquidation is all or nothing per account.
- Margin values exposure at the mark, not at the order's price, so a fill far from the mark
  (a market order sweeping a thin book) can leave an account under its initial margin.
- Market orders have no price protection other than the book; a cash-only market buy stops at
  what the account can pay.
- `peek_fair` knows only the events scheduled when it is called.
- No funding, stop orders, order modification (cancel and resubmit), timed expiry, or fee
  rebates. Fee rates resolve to millionths and fees round down.
- Self-trade prevention always cancels the resting order; `replace_quotes` is always post-only.
- The house tracks depletion per ladder level (distance from its reference), not per price.
- The tape is kept whole in memory, roughly 100 bytes a trade.

## Tests

`cargo test -p botshot-exchange`; the speed figure wants
`cargo test --release -p botshot-exchange --test speed -- --nocapture`. On the development
machine, 2,000 orders plus a step across 12 markets and 300 accounts took a median of about
2 ms and at worst about 3.5 ms.
