//! The sample models load, qualify and behave as their descriptions say.

use std::time::Duration;

use botshot_proto::policy::{TRADER_OBSERVATION_LEN, TraderPolicy};
use botshot_runner::{OnnxTrader, load, qualify, samples};

const DEADLINE: Duration = Duration::from_millis(100);

const LAST_RETURN: usize = 1;
const POSITION: usize = 19;
const MARGIN_RATIO: usize = 21;

fn sample(name: &str) -> OnnxTrader {
    let sample = samples()
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no sample {name}"));
    load(sample.bytes, DEADLINE).unwrap()
}

fn observation(values: &[(usize, f32)]) -> [f32; TRADER_OBSERVATION_LEN] {
    let mut observation = [0.0; TRADER_OBSERVATION_LEN];
    observation[0] = 1.0;
    observation[20] = 1.0;
    for &(index, value) in values {
        observation[index] = value;
    }
    observation
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

#[test]
fn there_are_three_small_samples() {
    let names: Vec<_> = samples().iter().map(|s| s.name).collect();
    assert_eq!(names, ["hold.onnx", "deleverage.onnx", "momentum.onnx"]);
    for sample in samples() {
        assert!(!sample.description.is_empty());
        assert!(
            sample.bytes.len() < 1024,
            "{} is {} bytes",
            sample.name,
            sample.bytes.len()
        );
    }
}

#[test]
fn every_sample_qualifies() {
    for sample in samples() {
        let qualified = qualify(sample.bytes, DEADLINE)
            .unwrap_or_else(|e| panic!("{} did not qualify: {e}", sample.name));
        assert_eq!(qualified.calls, 300, "{}", sample.name);
        assert!(qualified.slowest < DEADLINE, "{}", sample.name);
    }
}

#[test]
fn hold_keeps_the_position_it_has() {
    let mut trader = sample("hold.onnx");
    for (position, margin) in [(0.6, 0.0), (-1.0, 0.4), (0.0, 0.0), (0.25, 0.95)] {
        let action = trader
            .decide(&observation(&[
                (POSITION, position),
                (MARGIN_RATIO, margin),
            ]))
            .unwrap();
        assert!(close(action.target, f64::from(position)), "{action:?}");
        assert_eq!(action.urgency, 0.0);
    }
}

#[test]
fn deleverage_holds_then_cuts_as_margin_runs_out() {
    let mut trader = sample("deleverage.onnx");
    let mut at = |position: f32, margin: f32| {
        trader
            .decide(&observation(&[
                (POSITION, position),
                (MARGIN_RATIO, margin),
            ]))
            .unwrap()
    };
    // Comfortable: hold, no hurry.
    let action = at(0.8, 0.3);
    assert!(
        close(action.target, 0.8) && close(action.urgency, 0.0),
        "{action:?}"
    );
    let action = at(0.8, 0.5);
    assert!(
        close(action.target, 0.8) && close(action.urgency, 0.0),
        "{action:?}"
    );
    // Half way from 0.5 to 1: half the position, half urgency.
    let action = at(0.8, 0.75);
    assert!(
        close(action.target, 0.4) && close(action.urgency, 0.5),
        "{action:?}"
    );
    // At liquidation: flat, at once. Works for a short position too.
    let action = at(-0.6, 1.0);
    assert!(
        close(action.target, 0.0) && close(action.urgency, 1.0),
        "{action:?}"
    );
    let action = at(-0.6, 0.9);
    assert!(
        close(action.target, -0.12) && close(action.urgency, 0.8),
        "{action:?}"
    );
}

#[test]
fn momentum_leans_with_returns_and_remembers_them() {
    let mut trader = sample("momentum.onnx");
    let mut after = |last_return: f32| {
        trader
            .decide(&observation(&[(LAST_RETURN, last_return)]))
            .unwrap()
    };
    // average' = 0.8 * average + 0.2 * return; target = tanh(10 * average')
    let first = after(0.1);
    assert!(close(first.target, (0.2f64).tanh()), "{first:?}");
    assert!(close(first.urgency, 0.5));
    let second = after(0.1);
    assert!(close(second.target, (0.36f64).tanh()), "{second:?}");
    // A flat step only decays the average: the lean persists because it is in the state.
    let third = after(0.0);
    assert!(close(third.target, (0.288f64).tanh()), "{third:?}");
    // Falling prices turn it short.
    let mut target = third.target;
    for _ in 0..10 {
        target = after(-0.5).target;
    }
    assert!(target < -0.9, "{target}");
}

#[test]
fn momentum_forgets_on_reset() {
    let mut trader = sample("momentum.onnx");
    let rising = observation(&[(LAST_RETURN, 0.1)]);
    let first = trader.decide(&rising).unwrap();
    trader.decide(&rising).unwrap();
    trader.reset();
    assert_eq!(trader.decide(&rising).unwrap(), first);
}
