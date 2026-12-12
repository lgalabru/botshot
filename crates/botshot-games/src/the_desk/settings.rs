//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::money::Cents;

/// The settings, read once they are checked. Money is in hundredths of a credit.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub model: String,
    pub semi_ms: u64,
    pub final_ms: u64,
    pub setup_ms: u64,
    pub step_ms: u64,
    pub tempo: f64,
    pub max_agents: usize,
    pub max_per_role: usize,
    pub max_scouts: usize,
    pub start_treasury: Cents,
    pub min_capital: Cents,
    pub max_capital: Cents,
    pub leverage: f64,
    pub blowout_frac: f64,
    /// Credits per minute at tempo 1: maker, trend, arb, scout.
    pub wages: [i64; 4],
    pub fee_hire: Cents,
    pub fee_fund: Cents,
    pub fee_withdraw: Cents,
    pub fee_move: Cents,
    pub fee_recall: Cents,
    pub taker_fee_bps: i64,
    pub close_slip_bps: i64,
    pub halt_ms: u64,
    pub decouple_ms: u64,
    pub arrears_grace_ms: u64,
    pub console_idle_ms: u64,
    pub drift_bps: f64,
    pub changes_per_min: f64,
    pub public_lead_ms: u64,
    pub scout_lead_ms: u64,
    pub listing_notice_ms: u64,
    pub maker_spread_frac: f64,
    pub maker_size_frac: f64,
    pub maker_max_inv: f64,
    pub trend_fast_ms: u64,
    pub trend_slow_ms: u64,
    pub trend_band_bps: f64,
    pub arb_window_ms: u64,
    pub arb_entry_z: f64,
    pub arb_exit_z: f64,
    pub arb_stop_z: f64,
    pub think_ms: u64,
    pub min_gap_ms: u64,
    pub answer_ms: u64,
    pub max_orders_per_turn: usize,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let s = |key: &str| settings.int(key).max(0) as u64 * 1000;
        let c = |key: &str| settings.int(key) * 100;
        Self {
            model: settings.text("model"),
            semi_ms: s("semi_s"),
            final_ms: s("final_s"),
            setup_ms: s("setup_s"),
            step_ms: settings.int("step_ms").max(1) as u64,
            tempo: settings.float("tempo").max(0.01),
            max_agents: settings.int("max_agents").max(1) as usize,
            max_per_role: settings.int("max_per_role").max(1) as usize,
            max_scouts: settings.int("max_scouts").max(0) as usize,
            start_treasury: c("start_treasury"),
            min_capital: c("min_capital"),
            max_capital: c("max_capital"),
            leverage: settings.float("leverage"),
            blowout_frac: settings.float("blowout_frac"),
            wages: [
                settings.int("wage_maker"),
                settings.int("wage_trend"),
                settings.int("wage_arb"),
                settings.int("wage_scout"),
            ],
            fee_hire: c("fee_hire"),
            fee_fund: c("fee_fund"),
            fee_withdraw: c("fee_withdraw"),
            fee_move: c("fee_move"),
            fee_recall: c("fee_recall"),
            taker_fee_bps: settings.int("taker_fee_bps"),
            close_slip_bps: settings.int("close_slip_bps"),
            halt_ms: s("halt_s"),
            decouple_ms: s("decouple_s"),
            arrears_grace_ms: s("arrears_grace_s"),
            console_idle_ms: s("console_idle_s"),
            drift_bps: settings.float("drift_bps"),
            changes_per_min: settings.float("changes_per_min"),
            public_lead_ms: s("public_lead_s"),
            scout_lead_ms: s("scout_lead_s"),
            listing_notice_ms: s("listing_notice_s"),
            maker_spread_frac: settings.float("maker_spread_frac"),
            maker_size_frac: settings.float("maker_size_frac"),
            maker_max_inv: settings.float("maker_max_inv"),
            trend_fast_ms: s("trend_fast_s"),
            trend_slow_ms: s("trend_slow_s"),
            trend_band_bps: settings.float("trend_band_bps"),
            arb_window_ms: s("arb_window_s"),
            arb_entry_z: settings.float("arb_entry_z"),
            arb_exit_z: settings.float("arb_exit_z"),
            arb_stop_z: settings.float("arb_stop_z"),
            think_ms: s("think_s"),
            min_gap_ms: s("min_gap_s"),
            answer_ms: settings.int("answer_ms").max(0) as u64,
            max_orders_per_turn: settings.int("max_orders_per_turn").max(1) as usize,
        }
    }

    /// Show-clock milliseconds marked "÷ tempo" on the design page.
    pub fn scaled(&self, ms: u64) -> u64 {
        (ms as f64 / self.tempo).round() as u64
    }

    /// The same, as a whole number of steps (at least one).
    pub fn steps(&self, ms: u64) -> u64 {
        (self.scaled(ms) / self.step_ms).max(1)
    }

    /// Trading time of a stage: a semi-final or the final.
    pub fn trading_ms(&self, final_stage: bool) -> u64 {
        if final_stage {
            self.final_ms
        } else {
            self.semi_ms
        }
    }
}

pub(crate) fn fields(env: &Env) -> Vec<SettingField> {
    // The model menu is the server's; a model that is down today is still a valid value.
    let menu: Vec<_> = env
        .models
        .menu()
        .into_iter()
        .map(|model| choice(&model.id, &model.label, model.note, model.available))
        .collect();
    let money = |key, label, group, help, default| {
        field(key, label, group, help).int(0, 10_000, default, Some("credits"))
    };
    vec![
        field(
            "model",
            "Model",
            "Desk heads",
            "The one model every house desk head runs on.",
        )
        .choice(menu, &env.models.default_model()),
        field(
            "semi_s",
            "Semi-final",
            "Clock",
            "Trading time of each semi-final.",
        )
        .int(10, 3600, 1200, Some("s")),
        field("final_s", "Final", "Clock", "Trading time of the final.").int(
            10,
            3600,
            1200,
            Some("s"),
        ),
        field(
            "setup_s",
            "Setup",
            "Clock",
            "Before trading: desks may hire, nothing trades and no wages run.",
        )
        .int(0, 120, 30, Some("s")),
        field(
            "step_ms",
            "Step",
            "Clock",
            "How often agents act, orders apply and the exchange moves.",
        )
        .int(250, 1500, 1000, Some("ms")),
        field(
            "tempo",
            "Tempo",
            "Clock",
            "Speeds the markets up: drift × tempo, volatility × √tempo, and times marked ÷ tempo shrink.",
        )
        .float(0.5, 8.0, 0.5, 1.0, None),
        field(
            "max_agents",
            "Agents per desk",
            "Catalogue",
            "The most agents a desk may have that are not gone.",
        )
        .int(1, 16, 8, None),
        field(
            "max_per_role",
            "Per role",
            "Catalogue",
            "The most agents of one trading role a desk may have.",
        )
        .int(1, 16, 4, None),
        field("max_scouts", "Scouts", "Catalogue", "The most scouts a desk may have.").int(
            1,
            16,
            2,
            None,
        ),
        field(
            "start_treasury",
            "Treasury",
            "Money",
            "What each desk starts with.",
        )
        .int(100, 10_000_000, 100_000, Some("credits")),
        field(
            "min_capital",
            "Least capital",
            "Money",
            "The least a trading agent may be hired with.",
        )
        .int(100, 10_000_000, 2000, Some("credits")),
        field(
            "max_capital",
            "Most capital",
            "Money",
            "The most capital one agent may hold, net of withdrawals.",
        )
        .int(100, 10_000_000, 40_000, Some("credits")),
        field(
            "leverage",
            "Leverage",
            "Money",
            "Agents trade up to this many times their equity.",
        )
        .float(1.0, 10.0, 0.5, 3.0, None),
        field(
            "blowout_frac",
            "Blow-out",
            "Money",
            "An agent whose equity falls below this share of its capital is recalled.",
        )
        .float(0.0, 0.9, 0.05, 0.4, None),
        money(
            "wage_maker",
            "Maker wage",
            "Wages",
            "Per minute at tempo 1.",
            30,
        ),
        money(
            "wage_trend",
            "Trend wage",
            "Wages",
            "Per minute at tempo 1.",
            30,
        ),
        money("wage_arb", "Arb wage", "Wages", "Per minute at tempo 1.", 50),
        money(
            "wage_scout",
            "Scout wage",
            "Wages",
            "Per minute at tempo 1.",
            100,
        ),
        money("fee_hire", "Hire fee", "Fees", "Per hire.", 100),
        money("fee_fund", "Fund fee", "Fees", "Per fund order.", 50),
        money(
            "fee_withdraw",
            "Withdraw fee",
            "Fees",
            "Per withdraw order, taken from what comes back.",
            50,
        ),
        money("fee_move", "Move fee", "Fees", "Per move.", 100),
        money(
            "fee_recall",
            "Recall fee",
            "Fees",
            "Per recall, charged even into arrears.",
            50,
        ),
        field(
            "taker_fee_bps",
            "Taker fee",
            "Exchange",
            "The exchange's fee on every taker trade.",
        )
        .int(0, 50, 2, Some("bps")),
        field(
            "close_slip_bps",
            "Closing slip",
            "Exchange",
            "How far through the mark a closing agent's orders may fill.",
        )
        .int(10, 500, 100, Some("bps")),
        field(
            "halt_s",
            "Halt",
            "Changes",
            "How long a halt lasts, ÷ tempo.",
        )
        .int(5, 300, 45, Some("s")),
        field(
            "decouple_s",
            "Decouple",
            "Changes",
            "How long a pair comes apart, ÷ tempo.",
        )
        .int(5, 300, 60, Some("s")),
        field(
            "arrears_grace_s",
            "Arrears grace",
            "Money",
            "How long a desk may stay below zero before its agents walk out.",
        )
        .int(0, 120, 20, Some("s")),
        field(
            "console_idle_s",
            "Console idle",
            "Desk heads",
            "With no action from the console this long, the house desk head takes the desk back.",
        )
        .int(10, 600, 45, Some("s")),
        field(
            "drift_bps",
            "Trend drift",
            "Markets",
            "A trending market's drift per step at tempo 1.",
        )
        .float(0.0, 10.0, 0.05, 1.0, Some("bps")),
        field(
            "changes_per_min",
            "Changes",
            "Changes",
            "Halts, volatility shifts, trend turns and decouples per minute of trading, besides the two listings.",
        )
        .float(0.0, 10.0, 0.1, 0.7, None),
        field(
            "public_lead_s",
            "Public warning",
            "Changes",
            "How far ahead everyone sees a change's kind and target.",
        )
        .int(0, 600, 15, Some("s")),
        field(
            "scout_lead_s",
            "Scout warning",
            "Changes",
            "How far ahead a scout reports its sector's changes, detail included.",
        )
        .int(0, 600, 60, Some("s")),
        field(
            "listing_notice_s",
            "Listing notice",
            "Changes",
            "How far ahead everyone sees a listing.",
        )
        .int(0, 600, 90, Some("s")),
        field(
            "maker_spread_frac",
            "Maker spread",
            "Stock agents",
            "A maker quotes this share of the house half-spread away from the mark.",
        )
        .float(0.1, 2.0, 0.05, 0.9, None),
        field(
            "maker_size_frac",
            "Maker size",
            "Stock agents",
            "A maker's quote size as a share of its cap.",
        )
        .float(0.01, 1.0, 0.01, 0.1, None),
        field(
            "maker_max_inv",
            "Maker inventory",
            "Stock agents",
            "Past this share of its cap, a maker quotes only the side that reduces.",
        )
        .float(0.1, 1.0, 0.05, 0.8, None),
        field(
            "trend_fast_s",
            "Trend fast",
            "Stock agents",
            "The fast average's span, ÷ tempo.",
        )
        .int(2, 600, 15, Some("s")),
        field(
            "trend_slow_s",
            "Trend slow",
            "Stock agents",
            "The slow average's span, ÷ tempo.",
        )
        .int(5, 1800, 90, Some("s")),
        field(
            "trend_band_bps",
            "Trend band",
            "Stock agents",
            "The signal at which a trend agent is all in.",
        )
        .int(5, 500, 40, Some("bps")),
        field(
            "arb_window_s",
            "Arb window",
            "Stock agents",
            "The window of the pair's z-score, ÷ tempo.",
        )
        .int(10, 600, 120, Some("s")),
        field(
            "arb_entry_z",
            "Arb entry",
            "Stock agents",
            "The z-score at which an arb opens.",
        )
        .float(0.5, 5.0, 0.1, 2.0, None),
        field(
            "arb_exit_z",
            "Arb exit",
            "Stock agents",
            "The z-score at which an arb closes.",
        )
        .float(0.0, 2.0, 0.1, 0.5, None),
        field(
            "arb_stop_z",
            "Arb stop",
            "Stock agents",
            "The z-score at which an arb gives up.",
        )
        .float(2.0, 10.0, 0.1, 4.0, None),
        field(
            "think_s",
            "Thinking",
            "Desk heads",
            "A house desk head at normal pace is asked this often.",
        )
        .int(2, 120, 15, Some("s")),
        field(
            "min_gap_s",
            "Least gap",
            "Desk heads",
            "Never two calls to one desk head closer than this.",
        )
        .int(1, 60, 5, Some("s")),
        field(
            "answer_ms",
            "Answer deadline",
            "Desk heads",
            "A house answer later than this does nothing.",
        )
        .int(1000, 20_000, 6000, Some("ms")),
        field(
            "max_orders_per_turn",
            "Orders per answer",
            "Desk heads",
            "The most orders one house answer may give.",
        )
        .int(1, 5, 3, None),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the markets and changes repeat exactly. Empty: a fresh random seed.",
        )
        .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(env), raw)?;
    let r = Rules::read(&normalized);
    if r.min_capital > r.max_capital {
        return Err("Least capital must not be above most capital".into());
    }
    if !(r.arb_exit_z < r.arb_entry_z && r.arb_entry_z < r.arb_stop_z) {
        return Err("The arb's exit, entry and stop must rise in that order".into());
    }
    if r.trend_fast_ms >= r.trend_slow_ms {
        return Err("The trend's fast span must be shorter than its slow span".into());
    }
    if r.answer_ms >= r.think_ms {
        return Err(format!(
            "The answer deadline ({} ms) must be shorter than the thinking interval ({} s)",
            r.answer_ms,
            r.think_ms / 1000
        ));
    }
    Ok(normalized)
}

fn preset(id: &str, label: &str, description: &str, settings: Value) -> Preset {
    Preset {
        id: id.into(),
        label: label.into(),
        description: description.into(),
        settings: serde_json::from_value(settings).unwrap_or_default(),
    }
}

pub(crate) fn presets() -> Vec<Preset> {
    vec![
        preset(
            "show",
            "Show",
            "Twenty minutes a table at tempo 1: two semi-finals and a final, about 75 minutes for eight seats.",
            json!({"semi_s": 1200, "final_s": 1200, "setup_s": 30, "step_ms": 1000, "tempo": 1.0,
                   "max_agents": 8, "max_per_role": 4, "max_scouts": 2,
                   "arrears_grace_s": 20, "console_idle_s": 45, "drift_bps": 1.0,
                   "changes_per_min": 0.7, "public_lead_s": 15, "scout_lead_s": 60,
                   "listing_notice_s": 90, "think_s": 15, "min_gap_s": 5, "answer_ms": 6000,
                   "max_orders_per_turn": 3}),
        ),
        preset(
            "demo",
            "Demo",
            "The whole bracket in about nine minutes at tempo 3: 150-second semis and a 180-second final.",
            json!({"semi_s": 150, "final_s": 180, "setup_s": 15, "step_ms": 1000, "tempo": 3.0,
                   "max_agents": 6, "max_per_role": 3, "max_scouts": 1,
                   "arrears_grace_s": 10, "console_idle_s": 30, "drift_bps": 1.0,
                   "changes_per_min": 0.8, "public_lead_s": 6, "scout_lead_s": 25,
                   "listing_notice_s": 30, "think_s": 8, "min_gap_s": 4, "answer_ms": 6000,
                   "max_orders_per_turn": 3}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Twelve seconds a table on the test model, at tempo 6.",
            json!({"model": "test", "semi_s": 12, "final_s": 12, "setup_s": 2, "step_ms": 500,
                   "tempo": 6.0, "max_agents": 4, "max_per_role": 2, "max_scouts": 1,
                   "arrears_grace_s": 2, "console_idle_s": 10, "drift_bps": 1.0,
                   "changes_per_min": 2.0, "public_lead_s": 1, "scout_lead_s": 3,
                   "listing_notice_s": 3, "think_s": 3, "min_gap_s": 1, "answer_ms": 2000,
                   "max_orders_per_turn": 3}),
        ),
    ]
}
