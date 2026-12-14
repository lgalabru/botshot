//! What a model file looks like from outside ([`describe`]), and the one kind of file botshot
//! writes itself ([`write_mlp`]): a small tanh network in the Trader contract, for house seats
//! that train in the host.

use std::collections::BTreeMap;

use botshot_proto::policy::{TRADER_OBSERVATION_LEN, TRADER_STATE_LEN};
use prost::Message;
use tract_onnx::pb::tensor_proto::DataType;
use tract_onnx::pb::tensor_shape_proto::{Dimension, dimension};
use tract_onnx::pb::type_proto::{Tensor as TensorType, Value};
use tract_onnx::pb::{
    AttributeProto, GraphProto, ModelProto, NodeProto, OperatorSetIdProto, TensorProto,
    TensorShapeProto, TypeProto, ValueInfoProto, attribute_proto,
};
use tract_onnx::prelude::Framework;

use crate::LoadError;

/// A model file's size and shape, for the commentary: read from the graph, never run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    /// Float numbers held in the graph's initializers.
    pub params: u64,
    /// Nodes by operator type.
    pub ops: BTreeMap<String, u64>,
    /// MatMul, Gemm and Conv nodes: the layers a reader would count.
    pub depth: u32,
    /// Whether `state_out` is computed, rather than a copy of `state` or a constant.
    pub stateful: bool,
}

/// Reads a model file's shape. Only the bytes are read; nothing is run.
pub fn describe(bytes: &[u8]) -> Result<Shape, LoadError> {
    let proto = crate::framework()
        .proto_model_for_read(&mut &*bytes)
        .map_err(|e| LoadError::NotAModel(format!("the bytes are not an ONNX file ({e})")))?;
    let graph = proto
        .graph
        .as_ref()
        .ok_or_else(|| LoadError::NotAModel("the file holds no graph".into()))?;
    let params = graph
        .initializer
        .iter()
        .filter(|tensor| is_float(tensor.data_type))
        .map(|tensor| {
            tensor
                .dims
                .iter()
                .map(|d| (*d).max(0) as u64)
                .product::<u64>()
        })
        .sum();
    let mut ops = BTreeMap::new();
    for node in &graph.node {
        *ops.entry(node.op_type.clone()).or_insert(0) += 1;
    }
    let depth = graph
        .node
        .iter()
        .filter(|node| matches!(node.op_type.as_str(), "MatMul" | "Gemm" | "Conv"))
        .count() as u32;
    let stateful = match graph
        .node
        .iter()
        .find(|node| node.output.iter().any(|out| out == "state_out"))
    {
        None => false,
        Some(node) => match node.op_type.as_str() {
            "Constant" => false,
            "Identity" => node.input.first().is_none_or(|input| input != "state"),
            _ => true,
        },
    };
    Ok(Shape {
        params,
        ops,
        depth,
        stateful,
    })
}

fn is_float(data_type: i32) -> bool {
    [
        DataType::Float,
        DataType::Double,
        DataType::Float16,
        DataType::Bfloat16,
    ]
    .iter()
    .any(|t| *t as i32 == data_type)
}

/// One fully connected layer: `y = x · weights + bias`, then `tanh` when asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Dense {
    pub inputs: usize,
    pub outputs: usize,
    /// `inputs × outputs`, row by row: `weights[i * outputs + j]` joins input `i` to output `j`.
    pub weights: Vec<f32>,
    pub bias: Vec<f32>,
    pub tanh: bool,
}

/// Writes a Trader file (ONNX opset 13, IR 7) that runs `layers` on the observation: each a
/// `MatMul → Add`, with `Tanh` where the layer asks, the last giving the target; then `Concat`
/// with a constant `urgency` makes the action, and `state_out = Identity(state)`.
///
/// # Panics
///
/// When the layers do not chain from the observation's 24 numbers to one target, or a layer's
/// weights or bias are not the size it declares: a caller's mistake, not a file's.
pub fn write_mlp(layers: &[Dense], urgency: f32) -> Vec<u8> {
    assert!(!layers.is_empty(), "a network needs at least one layer");
    assert_eq!(
        layers[0].inputs, TRADER_OBSERVATION_LEN,
        "the first layer reads the observation"
    );
    assert_eq!(
        layers[layers.len() - 1].outputs,
        1,
        "the last layer gives the target"
    );
    let mut nodes = Vec::new();
    let mut init = Vec::new();
    let mut input = "observation".to_string();
    for (k, layer) in layers.iter().enumerate() {
        assert_eq!(
            layer.weights.len(),
            layer.inputs * layer.outputs,
            "layer {k}'s weights"
        );
        assert_eq!(layer.bias.len(), layer.outputs, "layer {k}'s bias");
        if k > 0 {
            assert_eq!(
                layer.inputs,
                layers[k - 1].outputs,
                "layer {k} reads the one before"
            );
        }
        let (w, b, m, a) = (
            format!("w{k}"),
            format!("b{k}"),
            format!("m{k}"),
            format!("a{k}"),
        );
        init.push(floats(
            &w,
            &[layer.inputs as i64, layer.outputs as i64],
            &layer.weights,
        ));
        init.push(floats(&b, &[1, layer.outputs as i64], &layer.bias));
        nodes.push(node("MatMul", &[&input, &w], &[&m]));
        nodes.push(node("Add", &[&m, &b], &[&a]));
        input = a;
        if layer.tanh {
            let h = format!("h{k}");
            nodes.push(node("Tanh", &[&input], &[&h]));
            input = h;
        }
    }
    init.push(floats("urgency", &[1, 1], &[urgency]));
    let mut concat = node("Concat", &[&input, "urgency"], &["action"]);
    concat.attribute.push(AttributeProto {
        name: "axis".into(),
        r#type: attribute_proto::AttributeType::Int as i32,
        i: 1,
        ..Default::default()
    });
    nodes.push(concat);
    nodes.push(node("Identity", &["state"], &["state_out"]));
    let graph = GraphProto {
        name: "mlp".into(),
        node: nodes,
        initializer: init,
        input: vec![
            port("observation", TRADER_OBSERVATION_LEN),
            port("state", TRADER_STATE_LEN),
        ],
        output: vec![port("action", 2), port("state_out", TRADER_STATE_LEN)],
        ..Default::default()
    };
    ModelProto {
        ir_version: 7,
        producer_name: "botshot".into(),
        opset_import: vec![OperatorSetIdProto {
            domain: String::new(),
            version: 13,
        }],
        graph: Some(graph),
        ..Default::default()
    }
    .encode_to_vec()
}

fn node(op: &str, inputs: &[&str], outputs: &[&str]) -> NodeProto {
    NodeProto {
        op_type: op.into(),
        input: inputs.iter().map(|s| s.to_string()).collect(),
        output: outputs.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

fn floats(name: &str, dims: &[i64], values: &[f32]) -> TensorProto {
    TensorProto {
        name: name.into(),
        dims: dims.to_vec(),
        data_type: DataType::Float as i32,
        raw_data: values.iter().flat_map(|v| v.to_le_bytes()).collect(),
        ..Default::default()
    }
}

/// A `[1, width]` float tensor of the contract.
fn port(name: &str, width: usize) -> ValueInfoProto {
    let dim = [1, width as i64]
        .iter()
        .map(|n| Dimension {
            denotation: String::new(),
            value: Some(dimension::Value::DimValue(*n)),
        })
        .collect();
    ValueInfoProto {
        name: name.into(),
        r#type: Some(TypeProto {
            denotation: String::new(),
            value: Some(Value::TensorType(TensorType {
                elem_type: DataType::Float as i32,
                shape: Some(TensorShapeProto { dim }),
            })),
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use botshot_proto::policy::TraderPolicy;

    use super::*;

    /// A seeded spread of numbers in -1..1, so the tests need no generator.
    fn numbers(n: usize, seed: u32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let x = ((i as u32).wrapping_mul(2_654_435_761) ^ seed.wrapping_mul(40_503)) % 2000;
                x as f32 / 1000.0 - 1.0
            })
            .collect()
    }

    fn two_layers() -> Vec<Dense> {
        vec![
            Dense {
                inputs: 24,
                outputs: 8,
                weights: numbers(24 * 8, 1).iter().map(|w| w * 0.3).collect(),
                bias: numbers(8, 2),
                tanh: true,
            },
            Dense {
                inputs: 8,
                outputs: 1,
                weights: numbers(8, 3),
                bias: vec![0.05],
                tanh: false,
            },
        ]
    }

    /// The same network, worked by hand in f64.
    fn forward(layers: &[Dense], x: &[f32]) -> f64 {
        let mut values: Vec<f64> = x.iter().map(|v| f64::from(*v)).collect();
        for layer in layers {
            let mut out = vec![0.0; layer.outputs];
            for (j, o) in out.iter_mut().enumerate() {
                let mut sum = f64::from(layer.bias[j]);
                for (i, v) in values.iter().enumerate() {
                    sum += v * f64::from(layer.weights[i * layer.outputs + j]);
                }
                *o = if layer.tanh { sum.tanh() } else { sum };
            }
            values = out;
        }
        values[0]
    }

    #[test]
    fn a_written_network_loads_and_agrees_with_a_plain_forward_pass() {
        let layers = two_layers();
        let bytes = write_mlp(&layers, 0.6);
        assert_eq!(
            bytes,
            write_mlp(&layers, 0.6),
            "the same layers, the same bytes"
        );
        let mut trader = crate::load(&bytes, Duration::from_secs(5)).unwrap();
        for seed in 0..20 {
            let x: [f32; 24] = numbers(24, 100 + seed).try_into().unwrap();
            let action = trader.decide(&x).unwrap();
            let expected = forward(&layers, &x).clamp(-1.0, 1.0);
            assert!(
                (action.target - expected).abs() < 1e-5,
                "{action:?} vs {expected}"
            );
            assert!((action.urgency - 0.6).abs() < 1e-6);
        }
        crate::qualify(&bytes, Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn describe_reads_the_shape_of_known_graphs() {
        let bytes = write_mlp(&two_layers(), 0.5);
        let shape = describe(&bytes).unwrap();
        assert_eq!(shape.params, 24 * 8 + 8 + 8 + 1 + 1);
        assert_eq!(shape.depth, 2);
        assert!(!shape.stateful);
        let ops: Vec<(&str, u64)> = shape.ops.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(
            ops,
            [
                ("Add", 2),
                ("Concat", 1),
                ("Identity", 1),
                ("MatMul", 2),
                ("Tanh", 1)
            ]
        );

        let linear = vec![Dense {
            inputs: 24,
            outputs: 1,
            weights: numbers(24, 9),
            bias: vec![0.0],
            tanh: false,
        }];
        let shape = describe(&write_mlp(&linear, 0.5)).unwrap();
        assert_eq!((shape.params, shape.depth), (24 + 1 + 1, 1));

        // The sample that keeps a moving average carries state; the one that holds does not
        // compute any.
        for sample in crate::samples() {
            let shape = describe(sample.bytes).unwrap();
            if sample.name == "momentum.onnx" {
                assert!(shape.stateful, "{shape:?}");
            }
        }
        assert!(matches!(
            describe(b"not a model"),
            Err(LoadError::NotAModel(_))
        ));
    }
}
