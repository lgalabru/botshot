//! What a call does with the answer and with the state.

mod common;

use std::time::Duration;

use botshot_proto::policy::{PolicyError, TraderAction, TraderPolicy};
use botshot_runner::{LoadError, OnnxTrader, load, qualify};
use common::*;

fn probe_trader() -> OnnxTrader {
    load(&encode(&probe()), Duration::from_secs(5)).unwrap()
}

/// The probe's target is the running sum of `observation[0]`.
fn target_after(trader: &mut OnnxTrader, add: f32) -> f64 {
    trader.decide(&observation(&[(0, add)])).unwrap().target
}

#[test]
fn state_carries_from_one_call_to_the_next() {
    let mut trader = probe_trader();
    assert_eq!(target_after(&mut trader, 0.25), 0.25);
    assert_eq!(target_after(&mut trader, 0.25), 0.5);
    assert_eq!(target_after(&mut trader, -0.125), 0.375);
}

#[test]
fn reset_clears_the_state() {
    let mut trader = probe_trader();
    target_after(&mut trader, 0.5);
    target_after(&mut trader, 0.25);
    trader.reset();
    assert_eq!(target_after(&mut trader, 0.25), 0.25);
}

#[test]
fn the_action_is_clamped() {
    let mut trader = probe_trader();
    // target 3.0, urgency 4.0
    let action = trader.decide(&observation(&[(0, 3.0), (23, 4.0)])).unwrap();
    assert_eq!(
        action,
        TraderAction {
            target: 1.0,
            urgency: 1.0
        }
    );
    // target 3.0 - 7.0 = -4.0, urgency -2.0
    let action = trader
        .decide(&observation(&[(0, -7.0), (23, -2.0)]))
        .unwrap();
    assert_eq!(
        action,
        TraderAction {
            target: -1.0,
            urgency: 0.0
        }
    );
    // Clamping changes what is returned, not the state the model carries.
    assert_eq!(target_after(&mut trader, 4.5), 0.5);
}

#[test]
fn an_action_that_is_not_a_number_is_invalid_and_keeps_the_state() {
    let mut trader = probe_trader();
    assert_eq!(target_after(&mut trader, 0.25), 0.25);

    // urgency = 0 / 0
    let poisoned = observation(&[(0, 0.25), (22, 0.0), (23, 0.0)]);
    match trader.decide(&poisoned) {
        Err(PolicyError::Invalid(detail)) => assert!(detail.contains("urgency"), "{detail}"),
        other => panic!("expected Invalid, got {other:?}"),
    }

    // 0.25 + 0.25, not 0.25 + 0.25 + 0.25: the refused call's state was not kept.
    assert_eq!(target_after(&mut trader, 0.25), 0.5);
}

#[test]
fn a_state_that_is_not_finite_is_invalid_and_keeps_the_state() {
    let mut trader = probe_trader();
    assert_eq!(target_after(&mut trader, 0.25), 0.25);

    let overflowing = observation(&[(0, 0.25), (5, f32::INFINITY)]);
    match trader.decide(&overflowing) {
        Err(PolicyError::Invalid(detail)) => assert!(detail.contains("state_out[5]"), "{detail}"),
        other => panic!("expected Invalid, got {other:?}"),
    }
    assert_eq!(target_after(&mut trader, 0.25), 0.5);
}

/// A zero deadline cannot be met. The state the late call produced is not kept, which the
/// crate's unit tests check by restoring the deadline; here every call is late.
#[test]
fn a_zero_deadline_is_always_late() {
    let mut trader = load(&encode(&probe()), Duration::ZERO).unwrap();
    for _ in 0..3 {
        assert_eq!(
            trader.decide(&observation(&[(0, 0.25)])),
            Err(PolicyError::Late { limit_ms: 0 })
        );
    }
}

#[test]
fn qualification_fails_a_model_that_is_late() {
    match qualify(&encode(&probe()), Duration::ZERO) {
        Err(LoadError::Failed(detail)) => {
            assert!(
                detail.contains("call 1 of 300") && detail.contains("0 ms"),
                "{detail}"
            )
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn qualification_fails_a_model_that_gives_invalid_actions() {
    // The probe, changed so that urgency is always 0 / 0.
    let mut model = probe();
    let graph = model.graph.as_mut().unwrap();
    graph.initializer.push(floats("zero", &[1, 1], &[0.0]));
    for node in &mut graph.node {
        if node.output == ["urgency"] {
            node.input = vec!["zero".into(), "zero".into()];
        }
    }
    match qualify(&encode(&model), Duration::from_secs(5)) {
        Err(LoadError::Failed(detail)) => {
            assert!(
                detail.contains("call 1 of 300") && detail.contains("urgency"),
                "{detail}"
            )
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn qualification_reports_what_it_measured() {
    let hold = botshot_runner::samples()[0].bytes;
    let qualified = qualify(hold, Duration::from_secs(5)).unwrap();
    assert_eq!(qualified.calls, 300);
    assert!(qualified.mean <= qualified.slowest);
    assert!(qualified.slowest < Duration::from_secs(5));
    assert!(qualified.mean > Duration::ZERO);
}

#[test]
fn a_trader_can_move_to_another_thread() {
    let mut trader = probe_trader();
    let target = std::thread::spawn(move || target_after(&mut trader, 0.75))
        .join()
        .unwrap();
    assert_eq!(target, 0.75);
}
