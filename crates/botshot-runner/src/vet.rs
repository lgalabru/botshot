//! Checks on the decoded ONNX protobuf, made before the runtime builds anything from it.
//!
//! Everything here reads the message only. Refusing a file at this stage means the runtime never
//! sees it, so a reference to external data cannot reach the code that would open a file.

use std::collections::HashSet;

use tract_onnx::pb::tensor_proto::{DataLocation, DataType};
use tract_onnx::pb::tensor_shape_proto::dimension::Value as Dim;
use tract_onnx::pb::type_proto::Value as TypeValue;
use tract_onnx::pb::{
    AttributeProto, GraphProto, ModelProto, NodeProto, SparseTensorProto, TensorProto,
    ValueInfoProto,
};

use botshot_proto::policy::Layout;
use botshot_proto::reader::{
    READER_CONTEXT_LEN, READER_CONTRACT, READER_FILE_LEN, READER_ROW_LEN, READER_TAPE_ROWS,
};

use crate::LoadError;

/// The ONNX operator-set versions accepted for the standard domain: the range the runtime is
/// tested against.
pub(crate) const OPSETS: std::ops::RangeInclusive<i64> = 9..=18;

/// Operators the runtime implements that are refused anyway, because they draw random numbers
/// and a Trader must give the same answer to the same input every time.
const RANDOM_OPERATORS: [&str; 5] = [
    "Multinomial",
    "RandomNormal",
    "RandomNormalLike",
    "RandomUniform",
    "RandomUniformLike",
];

/// One tensor of a contract.
pub(crate) struct Port {
    pub name: &'static str,
    pub shape: Vec<usize>,
}

impl Port {
    fn new(name: &'static str, shape: &[usize]) -> Self {
        Self {
            name,
            shape: shape.to_vec(),
        }
    }

    pub fn len(&self) -> usize {
        self.shape.iter().product()
    }
}

/// The tensors a model file is held to: a [`Layout`]'s two in and two out, or the reader's.
pub(crate) struct Contract {
    /// `trader/1`, `reader/1` or a layout's name.
    pub name: &'static str,
    /// The Trader's errors keep the wording they always had.
    trader: bool,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

impl Contract {
    /// `observation` and `state` in, `action` and `state_out` out.
    pub fn of_layout(layout: &Layout) -> Self {
        Self {
            name: layout.name,
            trader: *layout == Layout::TRADER,
            inputs: vec![
                Port::new("observation", &[1, layout.observation]),
                Port::new("state", &[1, layout.state]),
            ],
            outputs: vec![
                Port::new("action", &[1, layout.action]),
                Port::new("state_out", &[1, layout.state]),
            ],
        }
    }

    /// `tape`, `context` and `case_file` in, `case_file_out` out.
    pub fn reader() -> Self {
        Self {
            name: READER_CONTRACT,
            trader: false,
            inputs: vec![
                Port::new("tape", &[1, READER_TAPE_ROWS, READER_ROW_LEN]),
                Port::new("context", &[1, READER_CONTEXT_LEN]),
                Port::new("case_file", &[1, READER_FILE_LEN]),
            ],
            outputs: vec![Port::new("case_file_out", &[1, READER_FILE_LEN])],
        }
    }

    /// A contract error, worded for the contract: the Trader's as it always was, any other by
    /// name.
    pub fn mismatch(&self, detail: String) -> LoadError {
        if self.trader {
            LoadError::Contract(detail)
        } else {
            LoadError::Layout {
                layout: self.name,
                detail,
            }
        }
    }
}

/// Refuses what this runner does not run: a missing graph, an operator set outside [`OPSETS`],
/// local functions, operators outside the standard domain, operators the runtime does not
/// implement or that are random, and any tensor whose data lives outside the file.
pub(crate) fn format(model: &ModelProto, implemented: &HashSet<&str>) -> Result<(), LoadError> {
    let graph = model
        .graph
        .as_ref()
        .ok_or_else(|| LoadError::NotAModel("the file holds no graph".into()))?;

    let standard = model
        .opset_import
        .iter()
        .find(|import| is_standard_domain(&import.domain))
        .ok_or_else(|| {
            LoadError::NotAModel(format!(
                "the model does not import the standard ONNX operator set; export it at an \
                 operator-set version from {} to {}",
                OPSETS.start(),
                OPSETS.end()
            ))
        })?;
    if !OPSETS.contains(&standard.version) {
        return Err(LoadError::NotAModel(format!(
            "the model uses ONNX operator set {}; this runner accepts {} to {}. Export it again \
             at a version in that range (in PyTorch, `torch.onnx.export(..., opset_version=17)`)",
            standard.version,
            OPSETS.start(),
            OPSETS.end()
        )));
    }

    if !model.functions.is_empty() {
        let names: Vec<_> = model
            .functions
            .iter()
            .map(|f| f.name.clone().unwrap_or_default())
            .collect();
        return Err(LoadError::NotAModel(format!(
            "the model defines its own functions ({}); only standard ONNX operators are accepted",
            names.join(", ")
        )));
    }

    graph_format(graph, implemented)?;
    // The runtime never reads training graphs, but a file carrying an external reference
    // anywhere is refused all the same: the rule is "one self-contained file", not "one the
    // runtime happens not to look into".
    for info in &model.training_info {
        for graph in [&info.initialization, &info.algorithm]
            .into_iter()
            .flatten()
        {
            graph_format(graph, implemented)?;
        }
    }
    Ok(())
}

fn is_standard_domain(domain: &str) -> bool {
    domain.is_empty() || domain == "ai.onnx"
}

fn graph_format(graph: &GraphProto, implemented: &HashSet<&str>) -> Result<(), LoadError> {
    for tensor in &graph.initializer {
        self_contained(tensor)?;
    }
    for sparse in &graph.sparse_initializer {
        sparse_self_contained(sparse)?;
    }
    for (index, node) in graph.node.iter().enumerate() {
        operator(node, index, implemented)?;
        for attribute in &node.attribute {
            attribute_format(attribute, implemented)?;
        }
    }
    Ok(())
}

fn attribute_format(
    attribute: &AttributeProto,
    implemented: &HashSet<&str>,
) -> Result<(), LoadError> {
    for tensor in attribute.t.iter().chain(&attribute.tensors) {
        self_contained(tensor)?;
    }
    for sparse in attribute
        .sparse_tensor
        .iter()
        .chain(&attribute.sparse_tensors)
    {
        sparse_self_contained(sparse)?;
    }
    // Subgraphs: the branches of `If`, the body of `Scan`.
    for graph in attribute.g.iter().chain(&attribute.graphs) {
        graph_format(graph, implemented)?;
    }
    Ok(())
}

fn operator(node: &NodeProto, index: usize, implemented: &HashSet<&str>) -> Result<(), LoadError> {
    let op = node.op_type.as_str();
    let named = || node_label(node, index);
    if !is_standard_domain(&node.domain) {
        return Err(LoadError::NotAModel(format!(
            "{} uses `{op}` from the `{}` domain; only operators from the standard ONNX domain are \
             accepted",
            named(),
            node.domain
        )));
    }
    if RANDOM_OPERATORS.contains(&op) {
        return Err(LoadError::NotAModel(format!(
            "{} uses `{op}`, which draws random numbers; a Trader must give the same answer to \
             the same input",
            named()
        )));
    }
    if !implemented.contains(op) {
        return Err(LoadError::NotAModel(format!(
            "{} uses `{op}`, an operator this runner does not implement",
            named()
        )));
    }
    Ok(())
}

fn node_label(node: &NodeProto, index: usize) -> String {
    if !node.name.is_empty() {
        format!("node `{}`", node.name)
    } else if let Some(output) = node.output.first().filter(|o| !o.is_empty()) {
        format!("the node producing `{output}`")
    } else {
        format!("node {index}")
    }
}

fn self_contained(tensor: &TensorProto) -> Result<(), LoadError> {
    let external = tensor.data_location == Some(DataLocation::External as i32)
        || !tensor.external_data.is_empty();
    if !external {
        return Ok(());
    }
    let location = tensor
        .external_data
        .iter()
        .find(|entry| entry.key == "location")
        .map(|entry| format!(" (`{}`)", entry.value))
        .unwrap_or_default();
    let name = if tensor.name.is_empty() {
        "a tensor".to_string()
    } else {
        format!("tensor `{}`", tensor.name)
    };
    Err(LoadError::NotAModel(format!(
        "{name} keeps its data in a separate file{location}. A model must be one self-contained \
         file; export it with every weight inside (in the `onnx` package, \
         `onnx.save_model(model, path, save_as_external_data=False)`)"
    )))
}

fn sparse_self_contained(sparse: &SparseTensorProto) -> Result<(), LoadError> {
    for tensor in sparse.values.iter().chain(&sparse.indices) {
        self_contained(tensor)?;
    }
    Ok(())
}

/// Checks the declared inputs and outputs against the contract. Numeric dimensions must match;
/// a symbolic or missing dimension is accepted because the runner fixes every input to its
/// contract shape and checks the computed output shapes afterwards.
pub(crate) fn contract(graph: &GraphProto, contract: &Contract) -> Result<(), LoadError> {
    // Older exporters list initializers among the inputs too. Those are weights, not inputs.
    let weights: HashSet<&str> = graph.initializer.iter().map(|t| t.name.as_str()).collect();
    let inputs: Vec<&ValueInfoProto> = graph
        .input
        .iter()
        .filter(|input| !weights.contains(input.name.as_str()))
        .collect();
    let outputs: Vec<&ValueInfoProto> = graph.output.iter().collect();
    ports("input", &inputs, &contract.inputs, true).map_err(|d| contract.mismatch(d))?;
    ports("output", &outputs, &contract.outputs, false).map_err(|d| contract.mismatch(d))
}

fn ports(
    direction: &str,
    declared: &[&ValueInfoProto],
    expected: &[Port],
    type_required: bool,
) -> Result<(), String> {
    let names: Vec<&str> = declared.iter().map(|info| info.name.as_str()).collect();
    let wanted: Vec<&str> = expected.iter().map(|port| port.name).collect();
    let mut sorted_names = names.clone();
    sorted_names.sort_unstable();
    let mut sorted_wanted = wanted.clone();
    sorted_wanted.sort_unstable();
    if sorted_names != sorted_wanted {
        return Err(format!(
            "the model's {direction}s are named [{}]; the contract needs exactly [{}]",
            quoted(&names),
            quoted(&wanted)
        ));
    }
    for port in expected {
        let info = declared
            .iter()
            .find(|info| info.name == port.name)
            .expect("the names were just checked");
        port_type(direction, info, port, type_required)?;
    }
    Ok(())
}

fn port_type(
    direction: &str,
    info: &ValueInfoProto,
    port: &Port,
    type_required: bool,
) -> Result<(), String> {
    let tensor = match info.r#type.as_ref().and_then(|t| t.value.as_ref()) {
        Some(TypeValue::TensorType(tensor)) => tensor,
        None if type_required => {
            return Err(format!(
                "{direction} `{}` is not declared as a tensor; it must be a float32 tensor of \
                 shape {:?}",
                port.name, port.shape
            ));
        }
        // An output without a declared type is checked once the runtime has worked it out.
        None => return Ok(()),
    };
    let float = DataType::Float as i32;
    let undeclared = DataType::Undefined as i32;
    if tensor.elem_type != float && (type_required || tensor.elem_type != undeclared) {
        return Err(format!(
            "{direction} `{}` is {}; it must be float32 (ONNX FLOAT)",
            port.name,
            type_name(tensor.elem_type)
        ));
    }
    let Some(shape) = &tensor.shape else {
        return Ok(());
    };
    let matches = shape.dim.len() == port.shape.len()
        && shape
            .dim
            .iter()
            .zip(&port.shape)
            .all(|(dim, want)| match &dim.value {
                Some(Dim::DimValue(value)) => usize::try_from(*value) == Ok(*want),
                Some(Dim::DimParam(_)) | None => true,
            });
    if !matches {
        return Err(format!(
            "{direction} `{}` has shape [{}]; it must be {:?}",
            port.name,
            shape_text(shape),
            port.shape
        ));
    }
    Ok(())
}

fn quoted(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn type_name(elem_type: i32) -> String {
    match DataType::try_from(elem_type) {
        Ok(DataType::Undefined) => "of no declared type".into(),
        Ok(dt) => format!("ONNX {}", dt.as_str_name()),
        Err(_) => format!("of unknown ONNX type {elem_type}"),
    }
}

fn shape_text(shape: &tract_onnx::pb::TensorShapeProto) -> String {
    let mut text = String::new();
    for (index, dim) in shape.dim.iter().enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        match &dim.value {
            Some(Dim::DimValue(value)) => text.push_str(&value.to_string()),
            Some(Dim::DimParam(name)) => text.push_str(name),
            None => text.push('?'),
        }
    }
    text
}
