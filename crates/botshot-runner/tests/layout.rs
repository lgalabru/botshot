//! A model of a layout other than the Trader's: the same rules, other lengths.

mod common;

use std::time::Duration;

use botshot_proto::policy::{Layout, PolicyError};
use botshot_runner::{LoadError, load, load_layout, qualify_layout};
use common::*;
use tract_onnx::pb::{GraphProto, ModelProto};

const DEADLINE: Duration = Duration::from_secs(5);

/// 32 in, 16 of state, 4 out: the shapes of Pick-Off's makers, named here only as numbers.
const WIDE: Layout = Layout {
    name: "wide/1",
    observation: 32,
    state: 16,
    action: 4,
};

/// `action = observation[0..4] × observation[31] + state[0..4]`,
/// `state_out = state + observation[0..16]`.
fn wide_probe() -> ModelProto {
    let mut init = Vec::new();
    let mut nodes = Vec::new();
    for (source, start, end, out) in [
        ("observation", 0, 4, "first"),
        ("observation", 31, 32, "last"),
        ("observation", 0, 16, "head"),
        ("state", 0, 4, "carried"),
    ] {
        let (n, i) = columns(source, start, end, out);
        nodes.push(n);
        init.extend(i);
    }
    nodes.push(node("Mul", &["first", "last"], &["scaled"]));
    nodes.push(node("Add", &["scaled", "carried"], &["action"]));
    nodes.push(node("Add", &["state", "head"], &["state_out"]));
    model(GraphProto {
        name: "wide_probe".into(),
        node: nodes,
        initializer: init,
        input: vec![
            port("observation", FLOAT, &[D::N(1), D::N(32)]),
            port("state", FLOAT, &[D::N(1), D::N(16)]),
        ],
        output: vec![
            port("action", FLOAT, &[D::N(1), D::N(4)]),
            port("state_out", FLOAT, &[D::N(1), D::N(16)]),
        ],
        ..Default::default()
    })
}

fn input(values: &[(usize, f32)]) -> Vec<f32> {
    let mut observation = vec![0.0; 32];
    observation[31] = 1.0;
    for &(index, value) in values {
        observation[index] = value;
    }
    observation
}

#[test]
fn a_model_of_another_layout_loads_and_answers_with_its_lengths() {
    let mut model = load_layout(&encode(&wide_probe()), &WIDE, DEADLINE).unwrap();
    assert_eq!(model.layout(), &WIDE);
    let action = model.call(&input(&[(0, 0.5), (3, -2.0)])).unwrap();
    assert_eq!(action, vec![0.5, 0.0, 0.0, -2.0]);
}

#[test]
fn the_state_carries_and_resets_as_a_traders_does() {
    let mut model = load_layout(&encode(&wide_probe()), &WIDE, DEADLINE).unwrap();
    model.call(&input(&[(2, 1.0)])).unwrap();
    assert_eq!(model.call(&input(&[(2, 1.0)])).unwrap()[2], 2.0);
    // 0 × ∞ is not a number.
    let mut poisoned = input(&[(2, 1.0)]);
    poisoned[31] = f32::INFINITY;
    match model.call(&poisoned) {
        Err(PolicyError::Invalid(detail)) => assert!(detail.contains("action[0]"), "{detail}"),
        other => panic!("expected Invalid, got {other:?}"),
    }
    assert_eq!(
        model.call(&input(&[(2, 1.0)])).unwrap()[2],
        3.0,
        "the refused call's state was not kept"
    );
    model.reset();
    assert_eq!(model.call(&input(&[])).unwrap(), vec![0.0; 4]);
}

#[test]
fn an_observation_of_the_wrong_length_never_reaches_the_model() {
    let mut model = load_layout(&encode(&wide_probe()), &WIDE, DEADLINE).unwrap();
    match model.call(&[0.0; 24]) {
        Err(PolicyError::Failed(detail)) => assert!(detail.contains("32 numbers"), "{detail}"),
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn each_layout_refuses_the_others_files_by_name() {
    let wide = encode(&wide_probe());
    match load(&wide, DEADLINE) {
        Err(error @ LoadError::Contract(_)) => assert!(
            error
                .to_string()
                .starts_with("does not match the Trader contract: input `observation`"),
            "{error}"
        ),
        Err(other) => panic!("expected a Trader contract error, got {other:?}"),
        Ok(_) => panic!("a wide model loaded as a Trader"),
    }
    match load_layout(&encode(&probe()), &WIDE, DEADLINE) {
        Err(error @ LoadError::Layout { .. }) => assert!(
            error
                .to_string()
                .starts_with("does not match the wide/1 contract"),
            "{error}"
        ),
        Err(other) => panic!("expected a layout error, got {other:?}"),
        Ok(_) => panic!("a Trader loaded as a wide model"),
    }
}

#[test]
fn the_trader_layout_is_the_default_and_loads_traders() {
    assert_eq!(Layout::default(), Layout::TRADER);
    let mut model = load_layout(&encode(&probe()), &Layout::TRADER, DEADLINE).unwrap();
    assert_eq!(model.call(&observation(&[(0, 0.25)])).unwrap().len(), 2);
}

#[test]
fn qualification_runs_three_hundred_calls_of_the_layout() {
    let measured = qualify_layout(&encode(&wide_probe()), &WIDE, DEADLINE).unwrap();
    assert_eq!(measured.calls, 300);
    match qualify_layout(&encode(&wide_probe()), &WIDE, Duration::ZERO) {
        Err(LoadError::Failed(detail)) => assert!(detail.contains("call 1 of 300"), "{detail}"),
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn a_layout_that_is_not_one_is_refused() {
    let empty = Layout { action: 0, ..WIDE };
    match load_layout(&encode(&wide_probe()), &empty, DEADLINE) {
        Err(LoadError::Layout { layout, detail }) => {
            assert_eq!(layout, "wide/1");
            assert!(detail.contains("from 1 to"), "{detail}");
        }
        Err(other) => panic!("expected a layout error, got {other:?}"),
        Ok(_) => panic!("an empty layout loaded"),
    }
}
