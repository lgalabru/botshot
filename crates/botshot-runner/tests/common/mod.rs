//! Builds small ONNX models in code, so each test states exactly what is wrong with its file.

// Each test file uses a different part of this module.
#![allow(dead_code)]

use botshot_proto::policy::TRADER_OBSERVATION_LEN;
use prost::Message;
use tract_onnx::pb::tensor_proto::DataType;
use tract_onnx::pb::tensor_shape_proto::{Dimension, dimension};
use tract_onnx::pb::type_proto::{Tensor as TensorType, Value};
use tract_onnx::pb::{
    GraphProto, ModelProto, NodeProto, OperatorSetIdProto, TensorProto, TensorShapeProto,
    TypeProto, ValueInfoProto,
};

pub const FLOAT: DataType = DataType::Float;

/// A dimension: a number, or a symbol such as `"batch"`.
pub enum D {
    N(i64),
    S(&'static str),
}

pub fn port(name: &str, elem_type: DataType, dims: &[D]) -> ValueInfoProto {
    let dim = dims
        .iter()
        .map(|d| Dimension {
            denotation: String::new(),
            value: Some(match d {
                D::N(n) => dimension::Value::DimValue(*n),
                D::S(s) => dimension::Value::DimParam(s.to_string()),
            }),
        })
        .collect();
    ValueInfoProto {
        name: name.into(),
        r#type: Some(TypeProto {
            denotation: String::new(),
            value: Some(Value::TensorType(TensorType {
                elem_type: elem_type as i32,
                shape: Some(TensorShapeProto { dim }),
            })),
        }),
        ..Default::default()
    }
}

/// A tensor declared by name only, with no type: how some exporters write outputs.
pub fn untyped(name: &str) -> ValueInfoProto {
    ValueInfoProto {
        name: name.into(),
        ..Default::default()
    }
}

pub fn node(op: &str, inputs: &[&str], outputs: &[&str]) -> NodeProto {
    NodeProto {
        op_type: op.into(),
        input: inputs.iter().map(|s| s.to_string()).collect(),
        output: outputs.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

pub fn int64s(name: &str, values: &[i64]) -> TensorProto {
    TensorProto {
        name: name.into(),
        dims: vec![values.len() as i64],
        data_type: DataType::Int64 as i32,
        int64_data: values.to_vec(),
        ..Default::default()
    }
}

pub fn floats(name: &str, dims: &[i64], values: &[f32]) -> TensorProto {
    TensorProto {
        name: name.into(),
        dims: dims.to_vec(),
        data_type: DataType::Float as i32,
        float_data: values.to_vec(),
        ..Default::default()
    }
}

/// `out = source[:, start..end]`, with the index tensors it needs.
pub fn columns(source: &str, start: i64, end: i64, out: &str) -> (NodeProto, Vec<TensorProto>) {
    let (s, e, a) = (
        format!("{out}_start"),
        format!("{out}_end"),
        format!("{out}_axes"),
    );
    (
        node("Slice", &[source, &s, &e, &a], &[out]),
        vec![int64s(&s, &[start]), int64s(&e, &[end]), int64s(&a, &[1])],
    )
}

pub fn model(graph: GraphProto) -> ModelProto {
    ModelProto {
        ir_version: 7,
        opset_import: vec![OperatorSetIdProto {
            domain: String::new(),
            version: 13,
        }],
        graph: Some(graph),
        ..Default::default()
    }
}

pub fn contract_inputs() -> Vec<ValueInfoProto> {
    vec![
        port("observation", FLOAT, &[D::N(1), D::N(24)]),
        port("state", FLOAT, &[D::N(1), D::N(16)]),
    ]
}

pub fn contract_outputs() -> Vec<ValueInfoProto> {
    vec![
        port("action", FLOAT, &[D::N(1), D::N(2)]),
        port("state_out", FLOAT, &[D::N(1), D::N(16)]),
    ]
}

/// A model that makes its own state visible, for testing what the runner does with it:
///
/// - `state_out = state + observation[0..16]`, so the state is a running sum;
/// - `target = state_out[0]`;
/// - `urgency = observation[23] / observation[22]`, which is 0/0, not a number, when both are 0.
pub fn probe() -> ModelProto {
    let mut init = Vec::new();
    let mut nodes = Vec::new();
    for (source, start, end, out) in [
        ("observation", 0, 16, "head"),
        ("state_out", 0, 1, "target"),
        ("observation", 23, 24, "numerator"),
        ("observation", 22, 23, "denominator"),
    ] {
        let (n, i) = columns(source, start, end, out);
        nodes.push(n);
        init.extend(i);
    }
    nodes.insert(1, node("Add", &["state", "head"], &["state_out"]));
    nodes.push(node("Div", &["numerator", "denominator"], &["urgency"]));
    nodes.push(concat(&["target", "urgency"], "action"));
    model(GraphProto {
        name: "probe".into(),
        node: nodes,
        initializer: init,
        input: contract_inputs(),
        output: contract_outputs(),
        ..Default::default()
    })
}

pub fn concat(inputs: &[&str], out: &str) -> NodeProto {
    let mut n = node("Concat", inputs, &[out]);
    n.attribute.push(tract_onnx::pb::AttributeProto {
        name: "axis".into(),
        r#type: tract_onnx::pb::attribute_proto::AttributeType::Int as i32,
        i: 1,
        ..Default::default()
    });
    n
}

pub fn encode(model: &ModelProto) -> Vec<u8> {
    model.encode_to_vec()
}

/// An observation for the probe: `observation[22]` is 1 so that urgency is `observation[23]`.
pub fn observation(values: &[(usize, f32)]) -> [f32; TRADER_OBSERVATION_LEN] {
    let mut observation = [0.0; TRADER_OBSERVATION_LEN];
    observation[22] = 1.0;
    for &(index, value) in values {
        observation[index] = value;
    }
    observation
}
