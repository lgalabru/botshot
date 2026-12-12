//! botshot's order sheet in MTX's terms.
//!
//! botshot asks relative to the account's limits (a fraction of the position cap, a distance
//! from the mark in basis points); the kit's sheet asks in base units and dollars. This module
//! only translates. Cutting to the cap is the kit planner's job (`plan_sheet_with`), done in
//! [`super::live`] against the step's market.

use botshot_proto::arena::{Intent, Orders, Urgency};

/// Share of the remaining gap to a target traded in one step, by urgency.
pub(crate) fn share(urgency: Urgency) -> f64 {
    match urgency {
        Urgency::Passive => 0.25,
        Urgency::Normal => 0.5,
        Urgency::Aggressive => 1.0,
    }
}

/// How far a target's market orders may fill from the mark: MTX's own default.
const SLIPPAGE_BPS: f64 = 200.0;

/// What the sheet is planned against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Terms {
    /// The position cap, in base units.
    pub cap: f64,
    pub mark: f64,
    /// The position now, in base units.
    pub position: f64,
    /// The market's smallest size, in base units.
    pub lot: f64,
}

/// The kit's sheet for `orders`, and a note for each intent changed or dropped on the way.
pub(crate) fn sheet(orders: &Orders, terms: Terms) -> (mtx_kit::Orders, Vec<String>) {
    let mut sheet = mtx_kit::Orders::new();
    let mut notes = Vec::new();
    for intent in &orders.intents {
        match *intent {
            Intent::Target { position, urgency } => {
                if !position.is_finite() {
                    notes.push(format!("target {position} is not a number: not sent"));
                    continue;
                }
                let fraction = position.clamp(-1.0, 1.0);
                if fraction != position {
                    notes.push(format!(
                        "target {position} is outside -1 to 1: aiming at {fraction}"
                    ));
                }
                let target = fraction * terms.cap;
                let gap = (target - terms.position).abs();
                let max_per_step = match urgency {
                    Urgency::Aggressive => f64::INFINITY,
                    // At least one lot, so a target is always reached in the end.
                    urgency => (share(urgency) * gap).max(terms.lot),
                };
                sheet.target_position_with(
                    target,
                    mtx_kit::Execution {
                        max_per_step,
                        // MTX's default slice is 10 base units, sized for its caps of about
                        // 70. A larger cap is cut into at most 16 orders a side.
                        slice: (terms.cap / 16.0).max(10.0),
                        slippage_bps: SLIPPAGE_BPS,
                        min_trade: terms.lot,
                    },
                );
            }
            Intent::Quote {
                bid_bps,
                ask_bps,
                size,
            } => {
                if !(bid_bps.is_finite() && ask_bps.is_finite() && size.is_finite()) {
                    notes.push(
                        "a quote with a distance or size that is not a number: not sent".into(),
                    );
                    continue;
                }
                if bid_bps < 0.0 || ask_bps < 0.0 {
                    notes.push(format!(
                        "a quote {bid_bps} bps below and {ask_bps} bps above the mark: distances may not be negative: not sent"
                    ));
                    continue;
                }
                let fraction = size.clamp(0.0, 1.0);
                if fraction != size {
                    notes.push(format!(
                        "quote size {size} is outside 0 to 1: quoting {fraction}"
                    ));
                }
                if fraction == 0.0 {
                    notes.push("a quote of size 0: not sent".into());
                    continue;
                }
                sheet.quote(
                    terms.mark * (1.0 - bid_bps / 10_000.0),
                    terms.mark * (1.0 + ask_bps / 10_000.0),
                    fraction * terms.cap,
                );
            }
            Intent::CancelAll => {
                sheet.cancel_all();
            }
        }
    }
    (sheet, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERMS: Terms = Terms {
        cap: 70.0,
        mark: 100.0,
        position: 10.0,
        lot: 0.001,
    };

    fn one(intent: Intent) -> (Vec<mtx_kit::Intent>, Vec<String>) {
        let (sheet, notes) = sheet(
            &Orders {
                intents: vec![intent],
            },
            TERMS,
        );
        (sheet.into_intents(), notes)
    }

    fn target(intent: Intent) -> (f64, mtx_kit::Execution) {
        match one(intent).0.as_slice() {
            [
                mtx_kit::Intent::Target {
                    position,
                    execution,
                },
            ] => (*position, *execution),
            other => panic!("expected one target, got {other:?}"),
        }
    }

    #[test]
    fn a_target_is_a_fraction_of_the_cap_paced_by_urgency() {
        let (position, execution) = target(Intent::Target {
            position: 0.5,
            urgency: Urgency::Normal,
        });
        assert_eq!(position, 35.0);
        // Half of the 25-unit gap from 10 to 35.
        assert_eq!(execution.max_per_step, 12.5);
        assert_eq!(execution.min_trade, 0.001);

        let (_, passive) = target(Intent::Target {
            position: 0.5,
            urgency: Urgency::Passive,
        });
        assert_eq!(passive.max_per_step, 6.25);
        let (_, aggressive) = target(Intent::Target {
            position: 0.5,
            urgency: Urgency::Aggressive,
        });
        assert_eq!(aggressive.max_per_step, f64::INFINITY);
    }

    #[test]
    fn a_target_at_the_position_still_has_a_positive_pace() {
        let (_, execution) = target(Intent::Target {
            position: 10.0 / 70.0,
            urgency: Urgency::Passive,
        });
        assert_eq!(execution.max_per_step, 0.001);
    }

    #[test]
    fn a_target_past_the_cap_is_clamped_with_a_note() {
        let (intents, notes) = one(Intent::Target {
            position: -1.5,
            urgency: Urgency::Aggressive,
        });
        assert!(matches!(
            intents[..],
            [mtx_kit::Intent::Target { position, .. }] if position == -70.0
        ));
        assert_eq!(notes, ["target -1.5 is outside -1 to 1: aiming at -1"]);
    }

    #[test]
    fn a_quote_is_priced_off_the_mark() {
        let (intents, notes) = one(Intent::Quote {
            bid_bps: 50.0,
            ask_bps: 100.0,
            size: 0.1,
        });
        assert!(notes.is_empty());
        assert_eq!(
            intents,
            [mtx_kit::Intent::Quote {
                bid: 99.5,
                ask: 101.0,
                size: 7.0,
            }]
        );
    }

    #[test]
    fn what_cannot_be_sent_is_dropped_with_a_note() {
        for intent in [
            Intent::Quote {
                bid_bps: -1.0,
                ask_bps: 10.0,
                size: 0.5,
            },
            Intent::Quote {
                bid_bps: 1.0,
                ask_bps: 10.0,
                size: 0.0,
            },
            Intent::Target {
                position: f64::NAN,
                urgency: Urgency::Normal,
            },
        ] {
            let (intents, notes) = one(intent);
            assert!(intents.is_empty(), "{intent:?} was sent");
            assert_eq!(notes.len(), 1, "{intent:?}: {notes:?}");
        }
        assert_eq!(one(Intent::CancelAll).0, [mtx_kit::Intent::CancelAll]);
    }
}
