//! Stop Hunt Traders: the observation array a Trader is given, the built-in traders, and how a
//! Trader's action becomes orders.

use std::collections::VecDeque;

use botshot_proto::arena::{ArenaInfo, Intent, Observation, Orders, Urgency};
use botshot_proto::policy::{
    PolicyError, TRADER_OBSERVATION_LEN, TRADER_RETURN_LAGS, TraderAction, TraderPolicy,
};

use crate::api::HouseTraderInfo;

/// Builds the observation array of `botshot_proto::policy` (layout version 1), step by step.
pub struct TraderView {
    steps: u32,
    start_equity: f64,
    max_position: f64,
    min_exposure: f64,
    start_position: Option<f64>,
    marks: VecDeque<f64>,
}

impl TraderView {
    pub fn new(info: &ArenaInfo, min_exposure: f64) -> Self {
        Self {
            steps: info.steps.max(1),
            start_equity: info.start_equity,
            max_position: info.max_position,
            min_exposure,
            start_position: None,
            marks: VecDeque::with_capacity(TRADER_RETURN_LAGS + 1),
        }
    }

    /// The array for this observation. Call once per step, in order.
    pub fn observe(&mut self, observation: &Observation) -> [f32; TRADER_OBSERVATION_LEN] {
        let market = &observation.market;
        let account = &observation.account;
        let start_position = *self.start_position.get_or_insert(account.position);
        self.marks.push_front(market.mark);
        self.marks.truncate(TRADER_RETURN_LAGS + 1);

        let mut out = [0f32; TRADER_OBSERVATION_LEN];
        out[0] = (1.0 - f64::from(observation.step) / f64::from(self.steps)).clamp(0.0, 1.0) as f32;
        for lag in 0..TRADER_RETURN_LAGS {
            if let (Some(now), Some(before)) = (self.marks.get(lag), self.marks.get(lag + 1))
                && *now > 0.0
                && *before > 0.0
            {
                out[1 + lag] = ((now / before).ln() * 100.0) as f32;
            }
        }
        if market.mark > 0.0 {
            out[17] = ((market.ask - market.bid) / market.mark * 100.0) as f32;
        }
        let depth = market.bid_size + market.ask_size;
        if depth > 0.0 {
            out[18] = ((market.bid_size - market.ask_size) / depth).clamp(-1.0, 1.0) as f32;
        }
        if self.max_position > 0.0 {
            out[19] = (account.position / self.max_position).clamp(-1.0, 1.0) as f32;
        }
        if self.start_equity > 0.0 {
            out[20] = (account.equity / self.start_equity) as f32;
            out[22] = (account.unrealized_pnl / self.start_equity) as f32;
        }
        out[21] = account
            .margin
            .map(|margin| margin.ratio().clamp(0.0, 100.0))
            .unwrap_or(0.0) as f32;
        out[23] = if below_minimum(account.position, start_position, self.min_exposure) {
            1.0
        } else {
            0.0
        };
        out
    }
}

/// Whether a position is under the minimum exposure: less than `min_exposure` of the starting
/// position's size. A seat that started flat is never charged.
pub fn below_minimum(position: f64, start_position: f64, min_exposure: f64) -> bool {
    start_position != 0.0 && position.abs() < min_exposure * start_position.abs()
}

/// A Trader's action as orders: a target re-sent every step.
pub fn action_orders(action: &TraderAction) -> Orders {
    let target = if action.target.is_finite() {
        action.target.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let urgency = if !action.urgency.is_finite() || action.urgency < 1.0 / 3.0 {
        Urgency::Passive
    } else if action.urgency < 2.0 / 3.0 {
        Urgency::Normal
    } else {
        Urgency::Aggressive
    };
    Orders {
        intents: vec![Intent::Target {
            position: target,
            urgency,
        }],
    }
}

/// The built-in traders, with honest names. Each is a fixed rule over the published
/// observation, so it plays exactly as an uploaded model would be fed.
pub fn house_traders() -> Vec<HouseTraderInfo> {
    HOUSE
        .iter()
        .map(|(id, label, description)| HouseTraderInfo {
            id: (*id).into(),
            label: (*label).into(),
            description: (*description).into(),
        })
        .collect()
}

const HOUSE: [(&str, &str, &str); 4] = [
    (
        "hold",
        "Holder",
        "Keeps the starting position for the whole leg and never trades. Survives only if the price path allows it.",
    ),
    (
        "trend",
        "Trend follower",
        "Holds its starting size in the direction of the last 16 steps' move, switching sides when the move turns.",
    ),
    (
        "deleverage",
        "Deleverager",
        "Keeps its starting direction but halves the position when margin is half used and goes flat when three quarters is.",
    ),
    (
        "flat",
        "Sitter",
        "Closes the starting position at once and stays flat. Pays the minimum-exposure charge; shows what sitting out costs.",
    ),
];

/// A built-in trader by id.
pub fn house_trader(id: &str) -> Option<Box<dyn TraderPolicy>> {
    let rule = match id {
        "hold" => Rule::Hold,
        "trend" => Rule::Trend,
        "deleverage" => Rule::Deleverage,
        "flat" => Rule::Flat,
        _ => return None,
    };
    Some(Box::new(House { rule, start: None }))
}

pub fn house_label(id: &str) -> Option<&'static str> {
    HOUSE
        .iter()
        .find(|(house_id, _, _)| *house_id == id)
        .map(|(_, label, _)| *label)
}

#[derive(Clone, Copy)]
enum Rule {
    Hold,
    Trend,
    Deleverage,
    Flat,
}

struct House {
    rule: Rule,
    /// The position fraction at the first step of the leg.
    start: Option<f32>,
}

impl TraderPolicy for House {
    fn decide(
        &mut self,
        observation: &[f32; TRADER_OBSERVATION_LEN],
    ) -> Result<TraderAction, PolicyError> {
        let start = *self.start.get_or_insert(observation[19]);
        let target = match self.rule {
            Rule::Hold => start,
            Rule::Flat => 0.0,
            Rule::Trend => {
                let momentum: f32 = observation[1..=TRADER_RETURN_LAGS].iter().sum();
                if momentum > 0.0 {
                    start.abs()
                } else if momentum < 0.0 {
                    -start.abs()
                } else {
                    observation[19]
                }
            }
            Rule::Deleverage => {
                let ratio = observation[21];
                if ratio >= 0.75 {
                    0.0
                } else if ratio >= 0.5 {
                    start / 2.0
                } else {
                    start
                }
            }
        };
        Ok(TraderAction {
            target: f64::from(target),
            urgency: 0.5,
        })
    }

    fn reset(&mut self) {
        self.start = None;
    }
}

#[cfg(test)]
mod tests {
    use botshot_proto::arena::{AccountView, MarginView, MarketKind, MarketView};

    use super::*;

    fn info() -> ArenaInfo {
        ArenaInfo {
            market: MarketKind::Practice,
            scenario: "squeeze".into(),
            instrument: "TEST-PERP".into(),
            steps: 100,
            start_equity: 1000.0,
            max_position: 50.0,
            has_margin: true,
        }
    }

    fn observation(step: u32, mark: f64, position: f64, ratio: f64) -> Observation {
        Observation {
            step,
            market: MarketView {
                mark,
                index: mark,
                bid: mark - 0.05,
                ask: mark + 0.05,
                bid_size: 3.0,
                ask_size: 1.0,
            },
            account: AccountView {
                position,
                equity: 1100.0,
                unrealized_pnl: 50.0,
                resting: vec![],
                margin: Some(MarginView {
                    equity: 1000.0,
                    maintenance: ratio * 1000.0,
                    liquidatable: false,
                }),
                liquidated: false,
            },
        }
    }

    #[test]
    fn the_array_follows_layout_version_one() {
        let mut view = TraderView::new(&info(), 0.25);
        view.observe(&observation(0, 100.0, 25.0, 0.2));
        let out = view.observe(&observation(50, 101.0, 5.0, 0.4));
        assert!((out[0] - 0.5).abs() < 1e-6, "time left");
        assert!(
            (out[1] - (1.01f64.ln() * 100.0) as f32).abs() < 1e-4,
            "latest return"
        );
        assert_eq!(out[2], 0.0, "no history before the first step");
        assert!(
            (out[17] - (0.1 / 101.0 * 100.0) as f32).abs() < 1e-5,
            "spread"
        );
        assert!((out[18] - 0.5).abs() < 1e-6, "imbalance");
        assert!((out[19] - 0.1).abs() < 1e-6, "position fraction");
        assert!((out[20] - 1.1).abs() < 1e-6, "equity ratio");
        assert!((out[21] - 0.4).abs() < 1e-6, "margin ratio");
        assert!((out[22] - 0.05).abs() < 1e-6, "unrealized");
        assert_eq!(out[23], 1.0, "5 is under a quarter of 25: charged");
    }

    #[test]
    fn the_minimum_exposure_rule() {
        assert!(below_minimum(2.0, 10.0, 0.25));
        assert!(!below_minimum(2.5, 10.0, 0.25));
        assert!(!below_minimum(-3.0, 10.0, 0.25), "size, either side");
        assert!(
            !below_minimum(0.0, 0.0, 0.25),
            "a flat start is never charged"
        );
    }

    #[test]
    fn actions_become_a_clamped_target() {
        let orders = action_orders(&TraderAction {
            target: 3.0,
            urgency: 0.9,
        });
        assert_eq!(
            orders.intents,
            vec![Intent::Target {
                position: 1.0,
                urgency: Urgency::Aggressive
            }]
        );
        let orders = action_orders(&TraderAction {
            target: f64::NAN,
            urgency: 0.4,
        });
        assert_eq!(
            orders.intents,
            vec![Intent::Target {
                position: 0.0,
                urgency: Urgency::Normal
            }]
        );
    }

    #[test]
    fn house_traders_follow_their_descriptions() {
        let mut obs = [0f32; TRADER_OBSERVATION_LEN];
        obs[19] = 0.5;
        let mut hold = house_trader("hold").unwrap();
        assert_eq!(hold.decide(&obs).unwrap().target, 0.5);
        obs[19] = 0.1;
        assert_eq!(
            hold.decide(&obs).unwrap().target,
            0.5,
            "remembers its start"
        );
        hold.reset();
        assert!((hold.decide(&obs).unwrap().target - 0.1).abs() < 1e-6);

        let mut trend = house_trader("trend").unwrap();
        obs[19] = 0.5;
        obs[1] = -0.3;
        assert_eq!(trend.decide(&obs).unwrap().target, -0.5);

        let mut deleverage = house_trader("deleverage").unwrap();
        obs[21] = 0.6;
        assert_eq!(deleverage.decide(&obs).unwrap().target, 0.25);
        obs[21] = 0.8;
        assert_eq!(deleverage.decide(&obs).unwrap().target, 0.0);

        assert_eq!(
            house_trader("flat").unwrap().decide(&obs).unwrap().target,
            0.0
        );
        assert!(house_trader("oracle").is_none());
        assert_eq!(house_traders().len(), 4);
    }
}
