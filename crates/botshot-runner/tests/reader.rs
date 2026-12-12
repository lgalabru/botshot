//! Readers, contract `reader/1`: three inputs, one output, no state, held to every file rule.

mod common;

use std::time::Duration;

use botshot_proto::policy::PolicyError;
use botshot_proto::reader::{READER_CONTEXT_LEN, READER_FILE_LEN, READER_TAPE_LEN};
use botshot_runner::{LoadError, load_reader, qualify_reader, samples};
use common::*;
use tract_onnx::pb::{GraphProto, ModelProto, NodeProto};

const DEADLINE: Duration = Duration::from_secs(5);

fn reader_inputs(tape_rows: i64) -> Vec<tract_onnx::pb::ValueInfoProto> {
    vec![
        port("tape", FLOAT, &[D::N(1), D::N(tape_rows), D::N(16)]),
        port("context", FLOAT, &[D::N(1), D::N(16)]),
        port("case_file", FLOAT, &[D::N(1), D::N(256)]),
    ]
}

fn with_axis(mut node: NodeProto, name: &str, value: i64) -> NodeProto {
    node.attribute.push(tract_onnx::pb::AttributeProto {
        name: name.into(),
        r#type: tract_onnx::pb::attribute_proto::AttributeType::Int as i32,
        i: value,
        ..Default::default()
    });
    node
}

/// `case_file_out = case_file + Σ tape + context[0]`, or, with `divide`,
/// `case_file / context[0]`, which is not a number when both are 0.
fn summer(tape_rows: i64, divide: bool) -> ModelProto {
    let (slice, mut init) = columns("context", 0, 1, "first");
    init.push(int64s("axes", &[1]));
    let mut nodes = vec![
        with_axis(node("Flatten", &["tape"], &["flat"]), "axis", 1),
        node("ReduceSum", &["flat", "axes"], &["total"]),
        slice,
    ];
    if divide {
        nodes.push(node("Div", &["case_file", "first"], &["case_file_out"]));
    } else {
        nodes.push(node("Add", &["total", "first"], &["shift"]));
        nodes.push(node("Add", &["case_file", "shift"], &["case_file_out"]));
    }
    model(GraphProto {
        name: "summer".into(),
        node: nodes,
        initializer: init,
        input: reader_inputs(tape_rows),
        output: vec![port("case_file_out", FLOAT, &[D::N(1), D::N(256)])],
        ..Default::default()
    })
}

fn inputs() -> (
    [f32; READER_TAPE_LEN],
    [f32; READER_CONTEXT_LEN],
    [f32; READER_FILE_LEN],
) {
    let mut tape = [0.0; READER_TAPE_LEN];
    tape[0] = 1.0;
    tape[READER_TAPE_LEN - 1] = 2.0;
    let mut context = [0.0; READER_CONTEXT_LEN];
    context[0] = 0.5;
    let mut file = [0.0; READER_FILE_LEN];
    file[7] = 10.0;
    (tape, context, file)
}

#[test]
fn a_reader_reads_the_whole_tape_and_hands_back_a_file() {
    let reader = load_reader(&encode(&summer(128, false)), DEADLINE).unwrap();
    let (tape, context, file) = inputs();
    let out = reader.read(&tape, &context, &file).unwrap();
    assert_eq!(out[0], 3.5);
    assert_eq!(out[7], 13.5);
    // No state: the same call gives the same file.
    assert_eq!(reader.read(&tape, &context, &file).unwrap(), out);
}

#[test]
fn a_wrong_shape_is_refused_naming_the_tensor() {
    let refused = load_reader(&encode(&summer(64, false)), DEADLINE)
        .err()
        .unwrap();
    match &refused {
        LoadError::Layout { layout, detail } => {
            assert_eq!(*layout, "reader/1");
            assert!(
                detail.contains("input `tape` has shape [1, 64, 16]; it must be [1, 128, 16]"),
                "{detail}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(
        refused
            .to_string()
            .starts_with("does not match the reader/1 contract")
    );
}

#[test]
fn a_trader_is_not_a_reader() {
    let hold = samples().iter().find(|s| s.name == "hold.onnx").unwrap();
    let refused = load_reader(hold.bytes, DEADLINE).err().unwrap();
    let text = refused.to_string();
    assert!(
        text.starts_with("does not match the reader/1 contract: the model's inputs are named"),
        "{text}"
    );
    assert!(text.contains("`tape`, `context`, `case_file`"), "{text}");
}

#[test]
fn a_missing_output_is_refused() {
    let mut graph = summer(128, false);
    let g = graph.graph.as_mut().unwrap();
    g.output[0] = port("answer", FLOAT, &[D::N(1), D::N(256)]);
    g.node.last_mut().unwrap().output[0] = "answer".into();
    let refused = load_reader(&encode(&graph), DEADLINE).err().unwrap();
    assert!(
        refused
            .to_string()
            .contains("outputs are named [`answer`]; the contract needs exactly [`case_file_out`]"),
        "{refused}"
    );
}

#[test]
fn not_a_model_is_refused_as_such() {
    let refused = load_reader(b"just some text", DEADLINE).err().unwrap();
    assert!(matches!(refused, LoadError::NotAModel(_)), "{refused:?}");
}

#[test]
fn a_late_or_invalid_call_says_so() {
    let reader = load_reader(&encode(&summer(128, false)), Duration::ZERO).unwrap();
    let (tape, context, file) = inputs();
    assert_eq!(
        reader.read(&tape, &context, &file),
        Err(PolicyError::Late { limit_ms: 0 })
    );
    let reader = load_reader(&encode(&summer(128, true)), DEADLINE).unwrap();
    let error = reader
        .read(&tape, &[0.0; READER_CONTEXT_LEN], &[0.0; READER_FILE_LEN])
        .unwrap_err();
    assert!(
        matches!(&error, PolicyError::Invalid(detail) if detail.starts_with("case_file_out[0] is NaN")),
        "{error:?}"
    );
}

#[test]
fn qualification_runs_three_hundred_calls_and_holds_each_to_the_deadline() {
    let bytes = encode(&summer(128, false));
    let measured = qualify_reader(&bytes, DEADLINE).unwrap();
    assert_eq!(measured.calls, 300);
    let late = qualify_reader(&bytes, Duration::ZERO).unwrap_err();
    assert!(
        late.to_string()
            .contains("qualification call 1 of 300 gave no file: no answer within 0 ms"),
        "{late}"
    );
    // A reader that divides by a context value that is 0 on some calls gives no file there.
    let invalid = qualify_reader(&encode(&summer(128, true)), DEADLINE).unwrap_err();
    assert!(
        invalid.to_string().contains("not a finite number"),
        "{invalid}"
    );
}
