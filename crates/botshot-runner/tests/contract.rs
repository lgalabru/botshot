//! What `load` refuses, and why.

mod common;

use std::time::Duration;

use botshot_runner::{LoadError, MAX_MODEL_BYTES, load};
use common::*;
use tract_onnx::pb::tensor_proto::DataType;
use tract_onnx::pb::{FunctionProto, ModelProto, OperatorSetIdProto};

const DEADLINE: Duration = Duration::from_secs(5);

fn refusal(model: &ModelProto) -> LoadError {
    match load(&encode(model), DEADLINE) {
        Ok(_) => panic!("the model loaded"),
        Err(error) => error,
    }
}

fn contract_error(model: &ModelProto) -> String {
    match refusal(model) {
        LoadError::Contract(detail) => detail,
        other => panic!("expected a contract error, got {other:?}"),
    }
}

fn format_error(model: &ModelProto) -> String {
    match refusal(model) {
        LoadError::NotAModel(detail) => detail,
        other => panic!("expected NotAModel, got {other:?}"),
    }
}

fn graph_mut(model: &mut ModelProto) -> &mut tract_onnx::pb::GraphProto {
    model.graph.as_mut().unwrap()
}

#[test]
fn the_probe_itself_loads() {
    load(&encode(&probe()), DEADLINE).unwrap();
}

#[test]
fn a_wrong_input_name_is_refused() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph.input[0].name = "obs".into();
    for node in &mut graph.node {
        for input in &mut node.input {
            if input == "observation" {
                *input = "obs".into();
            }
        }
    }
    let detail = contract_error(&model);
    assert!(
        detail.contains("`obs`") && detail.contains("`observation`"),
        "{detail}"
    );
}

#[test]
fn a_wrong_output_name_is_refused() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph.output[1].name = "next_state".into();
    for node in &mut graph.node {
        for output in &mut node.output {
            if output == "state_out" {
                *output = "next_state".into();
            }
        }
        for input in &mut node.input {
            if input == "state_out" {
                *input = "next_state".into();
            }
        }
    }
    let detail = contract_error(&model);
    assert!(
        detail.contains("`next_state`") && detail.contains("`state_out`"),
        "{detail}"
    );
}

#[test]
fn an_extra_input_is_refused() {
    let mut model = probe();
    graph_mut(&mut model)
        .input
        .push(port("clock", FLOAT, &[D::N(1)]));
    let detail = contract_error(&model);
    assert!(detail.contains("`clock`"), "{detail}");
}

#[test]
fn a_missing_output_is_refused() {
    let mut model = probe();
    graph_mut(&mut model).output.pop();
    let detail = contract_error(&model);
    assert!(detail.contains("outputs"), "{detail}");
}

#[test]
fn a_wrong_input_shape_is_refused() {
    let mut model = probe();
    graph_mut(&mut model).input[0] = port("observation", FLOAT, &[D::N(1), D::N(23)]);
    let detail = contract_error(&model);
    assert!(
        detail.contains("[1, 23]") && detail.contains("[1, 24]"),
        "{detail}"
    );
}

#[test]
fn a_wrong_input_rank_is_refused() {
    let mut model = probe();
    graph_mut(&mut model).input[1] = port("state", FLOAT, &[D::N(16)]);
    let detail = contract_error(&model);
    assert!(
        detail.contains("`state`") && detail.contains("[16]"),
        "{detail}"
    );
}

#[test]
fn a_wrong_declared_output_shape_is_refused() {
    let mut model = probe();
    graph_mut(&mut model).output[0] = port("action", FLOAT, &[D::N(1), D::N(3)]);
    let detail = contract_error(&model);
    assert!(
        detail.contains("`action`") && detail.contains("[1, 3]"),
        "{detail}"
    );
}

/// The declared shape is not the last word: an undeclared output that computes the wrong shape
/// is refused too.
#[test]
fn a_wrong_computed_output_shape_is_refused() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph.output[0] = untyped("action");
    graph
        .node
        .iter_mut()
        .find(|n| n.output == ["action"])
        .unwrap()
        .input = vec!["target".into(), "urgency".into(), "urgency".into()];
    let detail = contract_error(&model);
    assert!(
        detail.contains("`action`") && detail.contains("[1, 2]"),
        "{detail}"
    );
}

#[test]
fn a_wrong_input_type_is_refused() {
    let mut model = probe();
    graph_mut(&mut model).input[0] = port("observation", DataType::Double, &[D::N(1), D::N(24)]);
    let detail = contract_error(&model);
    assert!(
        detail.contains("DOUBLE") && detail.contains("float32"),
        "{detail}"
    );
}

#[test]
fn a_wrong_declared_output_type_is_refused() {
    let mut model = probe();
    graph_mut(&mut model).output[1] = port("state_out", DataType::Float16, &[D::N(1), D::N(16)]);
    let detail = contract_error(&model);
    assert!(
        detail.contains("`state_out`") && detail.contains("FLOAT16"),
        "{detail}"
    );
}

#[test]
fn a_wrong_computed_output_type_is_refused() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph.output[0] = untyped("action");
    for node in &mut graph.node {
        if node.output == ["action"] {
            node.output = vec!["action_f32".into()];
        }
    }
    let mut cast = node("Cast", &["action_f32"], &["action"]);
    cast.attribute.push(tract_onnx::pb::AttributeProto {
        name: "to".into(),
        r#type: tract_onnx::pb::attribute_proto::AttributeType::Int as i32,
        i: DataType::Double as i64,
        ..Default::default()
    });
    graph.node.push(cast);
    let detail = contract_error(&model);
    assert!(
        detail.contains("`action`") && detail.contains("F64"),
        "{detail}"
    );
}

#[test]
fn a_symbolic_batch_dimension_is_accepted() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph.input[0] = port("observation", FLOAT, &[D::S("batch"), D::N(24)]);
    graph.output[0] = port("action", FLOAT, &[D::S("batch"), D::N(2)]);
    load(&encode(&model), DEADLINE).unwrap();
}

/// Older exporters list every weight among the graph inputs as well.
#[test]
fn weights_listed_as_inputs_are_not_inputs() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    let first = graph.initializer[0].name.clone();
    graph.input.push(port(&first, DataType::Int64, &[D::N(1)]));
    load(&encode(&model), DEADLINE).unwrap();
}

#[test]
fn garbage_is_not_a_model() {
    for bytes in [
        &b"definitely not an onnx file"[..],
        &[0xff; 64][..],
        &b""[..],
    ] {
        match load(bytes, DEADLINE) {
            Err(LoadError::NotAModel(_)) => {}
            Err(other) => panic!("{bytes:?}: expected NotAModel, got {other:?}"),
            Ok(_) => panic!("{bytes:?} loaded"),
        }
    }
}

#[test]
fn an_oversized_file_is_too_large() {
    let bytes = vec![0u8; MAX_MODEL_BYTES + 1];
    assert!(matches!(
        load(&bytes, DEADLINE),
        Err(LoadError::TooLarge { bytes, limit }) if bytes == MAX_MODEL_BYTES + 1 && limit == MAX_MODEL_BYTES
    ));
}

#[test]
fn an_operator_set_outside_the_range_is_refused() {
    for version in [8, 19, 21] {
        let mut model = probe();
        model.opset_import[0].version = version;
        let detail = format_error(&model);
        assert!(
            detail.contains(&version.to_string()) && detail.contains("9 to 18"),
            "{detail}"
        );
    }
}

#[test]
fn a_model_without_the_standard_operator_set_is_refused() {
    let mut model = probe();
    model.opset_import = vec![OperatorSetIdProto {
        domain: "com.example".into(),
        version: 1,
    }];
    let detail = format_error(&model);
    assert!(detail.contains("standard ONNX operator set"), "{detail}");
}

#[test]
fn an_operator_the_runtime_does_not_implement_is_refused() {
    let mut model = probe();
    graph_mut(&mut model)
        .node
        .iter_mut()
        .find(|n| n.op_type == "Div")
        .unwrap()
        .op_type = "Loop".into();
    let detail = format_error(&model);
    assert!(
        detail.contains("`Loop`") && detail.contains("does not implement"),
        "{detail}"
    );
}

#[test]
fn an_operator_from_another_domain_is_refused() {
    let mut model = probe();
    let div = graph_mut(&mut model)
        .node
        .iter_mut()
        .find(|n| n.op_type == "Div")
        .unwrap();
    div.domain = "com.microsoft".into();
    let detail = format_error(&model);
    assert!(detail.contains("com.microsoft"), "{detail}");
}

#[test]
fn a_random_operator_is_refused() {
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph
        .node
        .push(node("RandomNormalLike", &["state"], &["noise"]));
    let detail = format_error(&model);
    assert!(
        detail.contains("RandomNormalLike") && detail.contains("random"),
        "{detail}"
    );
}

#[test]
fn local_functions_are_refused() {
    let mut model = probe();
    model.functions.push(FunctionProto {
        name: Some("helper".into()),
        domain: Some("local".into()),
        ..Default::default()
    });
    let detail = format_error(&model);
    assert!(detail.contains("helper"), "{detail}");
}

/// A node hidden in a subgraph is checked like any other.
#[test]
fn operators_inside_subgraphs_are_checked() {
    let mut model = probe();
    let branch = tract_onnx::pb::GraphProto {
        node: vec![node("Mystery", &["state"], &["branch_out"])],
        ..Default::default()
    };
    let mut cond = node("If", &["flag"], &["chosen"]);
    cond.attribute.push(tract_onnx::pb::AttributeProto {
        name: "then_branch".into(),
        r#type: tract_onnx::pb::attribute_proto::AttributeType::Graph as i32,
        g: Some(branch),
        ..Default::default()
    });
    graph_mut(&mut model).node.push(cond);
    let detail = format_error(&model);
    assert!(detail.contains("`Mystery`"), "{detail}");
}

#[test]
fn a_model_that_cannot_run_on_the_contract_shapes_fails() {
    // Multiplies the [1, 24] observation by a [23, 2] matrix: the shapes cannot meet.
    let mut model = probe();
    let graph = graph_mut(&mut model);
    graph
        .initializer
        .push(floats("weights", &[23, 2], &[0.0; 46]));
    for node in &mut graph.node {
        if node.output == ["action"] {
            *node = common::node("MatMul", &["observation", "weights"], &["action"]);
        }
    }
    match refusal(&model) {
        LoadError::Failed(detail) => {
            assert!(detail.contains("contract's input shapes"), "{detail}")
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn errors_tell_the_player_what_to_do() {
    let mut model = probe();
    graph_mut(&mut model).input[0] = port("observation", FLOAT, &[D::N(1), D::N(23)]);
    let shown = refusal(&model).to_string();
    assert_eq!(
        shown,
        "does not match the Trader contract: input `observation` has shape [1, 23]; it must be \
         [1, 24]"
    );
}
