//! The market `SI` on the exchange (section 2, "Service"), the rows it writes (section 2,
//! "Dataset and validation"), the observation (section 5) and the action-to-order rule.
//!
//! The dataset and the validation slices are written by this same market run alone, with house
//! makers and noise and no seats; service runs it with the seats. Each step the game schedules
//! the path's return as a jump, so fair value follows the committed path exactly.

use std::collections::VecDeque;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, Fees, MakerConfig, MarketConfig,
    MarketId, MarketKind, NoiseConfig, Order, OrderId, OrderReport, Side, StepReport,
};

use super::ingredient::{FEEDS, Tick};

/// Length of the observation (section 5).
pub const OBS_LEN: usize = 24;
/// Returns the observation carries.
pub const LAGS: usize = 8;
/// Returns `vol16` is taken over.
pub const VOL_WINDOW: usize = 16;
/// Rows of history before a slice, and exchange steps before service.
pub const HISTORY: usize = 16;
pub const WARMUP_STEPS: u64 = 20;
/// Cash per credit in the exchange's units.
pub const UNITS: i128 = 100_000_000;

const NAME: &str = "SI";
pub const FAIR: f64 = 100.0;
pub const TICK: f64 = 0.01;
/// The house's half spread: a 0.04 % spread, as the page's worked example.
const HALF_SPREAD: f64 = 0.0002;
const LEVEL_SPACING: f64 = 0.0004;
/// The house ladder's depth as a multiple of the exchange's default, so twelve seats at their
/// cap do not empty it.
const DEPTH: f64 = 32.0;
/// The share of a taken level the house puts back each step.
const REFILL: f64 = 1.0;
/// Credits the house accounts are funded with by the exchange's bank, whatever they lose.
const SCRATCH_EXCHANGE_LABEL: u64 = 0x5EC2E7;

/// The rules a market needs from the settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarketRules {
    pub taker_fee_bps: i64,
}

/// One row of a tape, in the dataset's columns. Values are kept at the precision the CSV
/// writes, so a reader of the file sees exactly what the host tastes and trains on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub episode: u32,
    pub step: u32,
    /// One-step log return of the mark, in percent.
    pub ret: f64,
    /// (ask − bid) / mark × 100.
    pub spread: f64,
    pub imbalance: f64,
    /// Standard deviation of the last 16 returns, in percent.
    pub vol16: f64,
    pub feeds: [f64; FEEDS],
    /// `r_t` in percent.
    pub fair_ret: f64,
    pub mark: f64,
}

/// The CSV header every tape shares.
pub fn csv_header() -> String {
    let mut cols = vec![
        "episode".to_string(),
        "step".into(),
        "ret".into(),
        "spread".into(),
        "imbalance".into(),
        "vol16".into(),
    ];
    cols.extend((0..FEEDS).map(|i| super::ingredient::letter(i).to_string()));
    cols.push("fair_ret".into());
    cols.push("mark".into());
    cols.join(",")
}

fn fixed(x: f64, places: usize) -> f64 {
    let text = format!("{x:.places$}");
    let value: f64 = text.parse().unwrap_or(0.0);
    // "-0.000000" reads back as negative zero; a file never shows the sign of nothing.
    if value == 0.0 { 0.0 } else { value }
}

impl Row {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        episode: u32,
        step: u32,
        ret: f64,
        spread: f64,
        imbalance: f64,
        vol16: f64,
        feeds: [f64; FEEDS],
        fair_ret: f64,
        mark: f64,
    ) -> Self {
        Self {
            episode,
            step,
            ret: fixed(ret, 6),
            spread: fixed(spread, 6),
            imbalance: fixed(imbalance, 4),
            vol16: fixed(vol16, 6),
            feeds: feeds.map(|f| fixed(f, 4)),
            fair_ret: fixed(fair_ret, 6),
            mark: fixed(mark, 4),
        }
    }

    pub fn to_csv(&self) -> String {
        let mut out = format!(
            "{},{},{:.6},{:.6},{:.4},{:.6}",
            self.episode, self.step, self.ret, self.spread, self.imbalance, self.vol16
        );
        for f in self.feeds {
            out.push_str(&format!(",{f:.4}"));
        }
        out.push_str(&format!(",{:.6},{:.4}", self.fair_ret, self.mark));
        out
    }

    pub fn parse(line: &str) -> Option<Self> {
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() != 8 + FEEDS {
            return None;
        }
        let num = |i: usize| cols[i].trim().parse::<f64>().ok();
        let mut feeds = [0.0; FEEDS];
        for (i, f) in feeds.iter_mut().enumerate() {
            *f = num(6 + i)?;
        }
        Some(Self {
            episode: cols[0].trim().parse().ok()?,
            step: cols[1].trim().parse().ok()?,
            ret: num(2)?,
            spread: num(3)?,
            imbalance: num(4)?,
            vol16: num(5)?,
            feeds,
            fair_ret: num(6 + FEEDS)?,
            mark: num(7 + FEEDS)?,
        })
    }
}

/// Rows as a CSV file, header first.
pub fn to_csv(rows: &[Row]) -> Vec<u8> {
    let mut out = csv_header();
    out.push('\n');
    for row in rows {
        out.push_str(&row.to_csv());
        out.push('\n');
    }
    out.into_bytes()
}

/// Rows read back from a CSV file.
pub fn parse_csv(text: &str) -> Result<Vec<Row>, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(csv_header().as_str()) {
        return Err("the header is not the dataset's".into());
    }
    lines
        .filter(|line| !line.trim().is_empty())
        .enumerate()
        .map(|(i, line)| Row::parse(line).ok_or_else(|| format!("row {} cannot be read", i + 1)))
        .collect()
}

/// The book's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub bid_size: f64,
    pub ask_size: f64,
}

/// The market, with or without seats.
pub struct SiMarket {
    pub ex: Exchange,
    pub market: MarketId,
    pub idle: AccountId,
    returns: VecDeque<f64>,
    last_mark: f64,
    spread: f64,
    imbalance: f64,
    feeds: [f64; FEEDS],
    fair_ret: f64,
}

fn makers() -> MakerConfig {
    let default = MakerConfig::default();
    MakerConfig {
        half_spread: HALF_SPREAD,
        level_spacing: LEVEL_SPACING,
        mid_weight: 0.0,
        depth: default.depth.iter().map(|d| d * DEPTH).collect(),
        refill_rate: REFILL,
        ..default
    }
}

impl SiMarket {
    pub fn new(exchange_seed: u64, rules: MarketRules) -> Self {
        let mut ex = Exchange::new(exchange_seed ^ SCRATCH_EXCHANGE_LABEL);
        let mut cfg = MarketConfig::perpetual(NAME, FAIR);
        cfg.kind = MarketKind::Perpetual {
            initial_margin: 0.0,
            maintenance_margin: 0.0,
            liquidation_penalty: 0.0,
        };
        cfg.tick_size = TICK;
        cfg.lot_size = 1.0;
        cfg.regime = FairRegime::still();
        cfg.fees = Fees {
            maker: 0.0,
            taker: rules.taker_fee_bps as f64 / 10_000.0,
        };
        cfg.makers = makers();
        cfg.noise = NoiseConfig::default();
        cfg.mark_weight = 1.0;
        let market = ex
            .add_market(cfg)
            .expect("the market configuration is valid");
        let idle = ex
            .open_account(AccountConfig::new(0.0))
            .expect("the idle account opens");
        let last_mark = ex.mark(market).unwrap_or(FAIR);
        let mut out = Self {
            ex,
            market,
            idle,
            returns: VecDeque::from(vec![0.0; VOL_WINDOW]),
            last_mark,
            spread: 0.0,
            imbalance: 0.0,
            feeds: [0.0; FEEDS],
            fair_ret: 0.0,
        };
        out.read_book();
        out
    }

    pub fn open_seat(&mut self, start_equity: i64, max_position: i64) -> AccountId {
        let account = self
            .ex
            .open_account(AccountConfig::new(start_equity as f64))
            .expect("a seat's account opens");
        self.ex
            .set_position_cap(account, self.market, Some(max_position as f64))
            .expect("the cap is a whole number of lots");
        account
    }

    pub fn step_count(&self) -> u64 {
        self.ex.current_step()
    }

    pub fn mark(&self) -> f64 {
        self.ex.mark(self.market).unwrap_or(FAIR)
    }

    pub fn fair(&self) -> f64 {
        self.ex.fair_value(self.market).unwrap_or(FAIR)
    }

    pub fn touch(&self) -> Touch {
        let book = self.ex.book(self.market, 1);
        let (bid, bid_size) = book
            .as_ref()
            .and_then(|b| b.bids.first())
            .map_or((None, 0.0), |l| (Some(l.price), l.size));
        let (ask, ask_size) = book
            .as_ref()
            .and_then(|b| b.asks.first())
            .map_or((None, 0.0), |l| (Some(l.price), l.size));
        Touch {
            bid,
            ask,
            bid_size,
            ask_size,
        }
    }

    /// Moves one step along the path: the tick's return is scheduled as a jump for the step,
    /// the exchange steps, and the market's numbers are read.
    pub fn step(&mut self, tick: &Tick) -> StepReport {
        let next = self.ex.current_step() + 1;
        self.ex
            .schedule(self.market, next, Event::Jump { fraction: tick.ret })
            .expect("a jump scheduled for the next step is valid");
        let report = self.ex.step();
        let mark = self.mark();
        let r = if self.last_mark > 0.0 && mark > 0.0 {
            (mark / self.last_mark).ln() * 100.0
        } else {
            0.0
        };
        self.last_mark = mark;
        self.returns.pop_back();
        self.returns.push_front(r);
        self.feeds = tick.feeds;
        self.fair_ret = tick.ret * 100.0;
        self.read_book();
        report
    }

    fn read_book(&mut self) {
        let touch = self.touch();
        let mark = self.mark();
        if let (Some(bid), Some(ask)) = (touch.bid, touch.ask) {
            self.spread = (ask - bid) / mark * 100.0;
        }
        let total = touch.bid_size + touch.ask_size;
        self.imbalance = if total > 0.0 {
            (touch.bid_size - touch.ask_size) / total
        } else {
            0.0
        };
    }

    /// The row the last step writes.
    pub fn row(&self, episode: u32, step: u32) -> Row {
        let n = VOL_WINDOW as f64;
        let mean = self.returns.iter().sum::<f64>() / n;
        let var = self.returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / n;
        Row::new(
            episode,
            step,
            self.returns[0],
            self.spread,
            self.imbalance,
            var.sqrt(),
            self.feeds,
            self.fair_ret,
            self.mark(),
        )
    }

    pub fn position(&self, account: AccountId) -> i64 {
        self.ex.position_lots(account, self.market).unwrap_or(0)
    }

    pub fn equity_units(&self, account: AccountId) -> i128 {
        self.ex.equity_units(account).unwrap_or(0)
    }

    /// Replaces a seat's working order with the one its action asks for.
    pub fn work(
        &mut self,
        account: AccountId,
        working: &mut Option<OrderId>,
        target: f64,
        urgency: f64,
        max_position: i64,
    ) -> Option<(OrderReport, Side, f64, i64)> {
        if let Some(id) = working.take() {
            let _ = self.ex.cancel(account, id);
        }
        let touch = self.touch();
        let (side, price, size) = order_for(
            target,
            urgency,
            self.position(account),
            touch.bid,
            touch.ask,
            self.mark(),
            max_position,
        )?;
        let report = self
            .ex
            .submit(account, Order::limit(self.market, side, price, size as f64))
            .ok()?;
        if report.resting > 0.0 {
            *working = Some(report.order_id);
        }
        Some((report, side, price, size))
    }

    /// Cancels a seat's orders and sends one immediate-or-cancel order at the touch for its
    /// whole position: a pit stop's flatten.
    pub fn flatten(&mut self, account: AccountId) -> Option<OrderReport> {
        let _ = self.ex.cancel_market(account, self.market);
        let position = self.position(account);
        if position == 0 {
            return None;
        }
        let touch = self.touch();
        let (side, price) = if position > 0 {
            (Side::Sell, touch.bid?)
        } else {
            (Side::Buy, touch.ask?)
        };
        self.ex
            .submit(
                account,
                Order::ioc(self.market, side, price, position.unsigned_abs() as f64),
            )
            .ok()
    }

    pub fn cancel_all(&mut self, account: AccountId) {
        let _ = self.ex.cancel_market(account, self.market);
    }

    /// Charges a seat `units` of idle fee, to the idle account, whatever it holds.
    pub fn charge_idle(&mut self, account: AccountId, units: i128) {
        if units > 0 {
            self.ex
                .charge(account, self.idle, units as f64 / UNITS as f64)
                .expect("both accounts exist and the amount is positive");
        }
    }

    /// Exchange cash, the bank's and the idle account's included: zero while conserved.
    pub fn cash_sum(&self) -> i128 {
        self.ex
            .account_ids()
            .into_iter()
            .map(|id| self.ex.cash_units(id).unwrap_or(0))
            .sum()
    }

    /// Positions over every account: zero while conserved.
    pub fn positions_net(&self) -> i64 {
        self.ex
            .account_ids()
            .into_iter()
            .map(|id| self.position(id))
            .sum()
    }
}

/// What a seat's observation needs besides the rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Account {
    pub time_left: f64,
    /// Position / max_position.
    pub position: f64,
    /// Equity / start_equity.
    pub equity: f64,
}

/// The observation at row `at` of `rows` (section 5): returns from the rows up to `at`, newest
/// first, zero before the tape begins.
pub fn observe(rows: &[Row], at: usize, account: Account) -> [f32; OBS_LEN] {
    let row = &rows[at];
    let mut obs = [0.0f32; OBS_LEN];
    obs[0] = account.time_left as f32;
    for lag in 0..LAGS {
        if let Some(i) = at.checked_sub(lag) {
            obs[1 + lag] = rows[i].ret as f32;
        }
    }
    obs[9] = row.spread as f32;
    obs[10] = row.imbalance as f32;
    obs[11] = account.position as f32;
    obs[12] = account.equity as f32;
    for (i, f) in row.feeds.iter().enumerate() {
        obs[13 + i] = *f as f32;
    }
    obs[23] = row.vol16 as f32;
    obs
}

/// The action-to-order rule (section 5): one good-till-cancelled limit toward the target, or
/// nothing when the gap is under one lot. `(side, price, lots)`.
pub fn order_for(
    target: f64,
    urgency: f64,
    position: i64,
    bid: Option<f64>,
    ask: Option<f64>,
    mark: f64,
    max_position: i64,
) -> Option<(Side, f64, i64)> {
    let target = if target.is_finite() {
        target.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let urgency = if urgency.is_finite() {
        urgency.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let desired = (target * max_position as f64).round() as i64;
    let gap = desired - position;
    if gap == 0 {
        return None;
    }
    let bid = bid.unwrap_or(mark);
    let ask = ask.unwrap_or(mark);
    let ticks = |x: f64| x / TICK;
    if gap > 0 {
        let price = bid + urgency * (ask * 1.003 - bid);
        let t = (ticks(price) + 1e-6).floor().max(1.0);
        Some((Side::Buy, price_of(t), gap))
    } else {
        let price = ask - urgency * (ask - bid * 0.997);
        let t = (ticks(price) - 1e-6).ceil().max(1.0);
        Some((Side::Sell, price_of(t), -gap))
    }
}

/// A whole number of ticks as a price. Dividing by the exact inverse rounds correctly, so 10037
/// ticks read back as exactly 100.37.
fn price_of(ticks: f64) -> f64 {
    ticks / (1.0 / TICK).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_becomes_one_order_toward_the_target() {
        // Buy 200 at half urgency: bid + 0.5 × (ask × 1.003 − bid), down to the tick.
        let order = order_for(0.5, 0.5, 0, Some(99.98), Some(100.02), 100.0, 400).unwrap();
        assert_eq!(order.0, Side::Buy);
        assert_eq!(order.2, 200);
        assert_eq!(order.1, 100.15);
        // Passive sells rest at the ask; aggressive ones reach 0.3 % under the bid.
        assert_eq!(
            order_for(-0.25, 0.0, 0, Some(99.98), Some(100.02), 100.0, 400),
            Some((Side::Sell, 100.02, 100))
        );
        assert_eq!(
            order_for(-1.0, 1.0, 100, Some(100.0), Some(100.02), 100.0, 400),
            Some((Side::Sell, 99.7, 500))
        );
        // A gap under a lot cancels; a target past ±1 is held to it.
        assert_eq!(
            order_for(0.501, 0.5, 200, Some(99.0), Some(101.0), 100.0, 400),
            None
        );
        assert_eq!(
            order_for(3.0, 0.0, 0, Some(99.0), None, 100.0, 400)
                .unwrap()
                .2,
            400
        );
    }

    #[test]
    fn rows_survive_the_csv() {
        let row = Row::new(
            2,
            17,
            0.0123456789,
            0.04,
            -0.33333,
            0.1,
            std::array::from_fn(|i| i as f64 * -0.12345),
            -0.00000001,
            100.12345,
        );
        let text = String::from_utf8(to_csv(&[row])).unwrap();
        let back = parse_csv(&text).unwrap();
        assert_eq!(back, vec![row]);
        assert!(text.contains(",0.000000,"), "no negative zero: {text}");
    }
}
