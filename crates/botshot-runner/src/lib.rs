//! Runs Stop Hunt Trader models.
//!
//! An entry is data, never code: one ONNX file with the tensors `botshot_proto::policy`
//! describes. This crate loads it, checks it against that contract and calls it once a step as
//! a pure function, keeping the state between calls itself (`docs/games/stop-hunt.md`,
//! "The models").
//!
//! # What a model file must be
//!
//! - **One ONNX file**, at most [`MAX_MODEL_BYTES`], parsed in memory. No tensor may keep its
//!   data in a separate file: such a file is refused before the runtime sees it, so loading a
//!   model never opens a file or makes a network call.
//! - **ONNX operator set 9 to 18** for the standard domain (`""` or `ai.onnx`), the range the
//!   runtime, [tract](https://github.com/sonos/tract) 0.23, is tested against.
//! - **Standard operators only.** Every node must be in the standard domain and be an operator
//!   tract implements. Local functions are refused, and so are the random operators
//!   (`RandomNormal`, `RandomNormalLike`, `RandomUniform`, `RandomUniformLike`, `Multinomial`),
//!   because a Trader must give the same answer to the same input.
//! - **The tensors of the contract**, all float32: inputs `observation` `[1, 24]` and `state`
//!   `[1, 16]`, outputs `action` `[1, 2]` (target, urgency) and `state_out` `[1, 16]`. A
//!   dimension declared with a symbol (a dynamic batch axis) is accepted: the runner fixes the
//!   inputs to the contract's shapes, then checks the output shapes the graph actually computes.
//!
//! Those are the Trader's shapes, [`Layout::TRADER`]. A module game whose models read something
//! else names its own [`Layout`] and loads with [`load_layout`] and [`qualify_layout`]: the same
//! tensor names and every rule above, with that layout's lengths, called as an [`OnnxModel`].
//!
//! A **reader** (`botshot_proto::reader`, contract `reader/1`) has three inputs and no state:
//! `tape` `[1, 128, 16]`, `context` `[1, 16]` and `case_file` `[1, 256]` in, `case_file_out`
//! `[1, 256]` out. It loads with [`load_reader`] under every rule above and is called as an
//! [`OnnxReader`]; [`qualify_reader`] also asks it some inputs twice and refuses one that does not
//! give the same bytes ([`LoadError::NotPure`]).
//!
//! # How a call works
//!
//! [`OnnxTrader::decide`] runs the graph on the observation and the state the runner holds.
//! A valid answer replaces the state with `state_out` and returns the action, with `target`
//! clamped to −1..=1 and `urgency` to 0..=1. An answer that arrives at or after the deadline is
//! [`PolicyError::Late`] and the state it produced is thrown away. An answer with a value that is
//! not finite, in the action or in `state_out`, is [`PolicyError::Invalid`] and the state is
//! kept as it was. [`TraderPolicy::reset`] sets the state to zeros.
//!
//! # What this version does not do
//!
//! It runs the model inside the calling process, on the calling thread, with no sandbox and no
//! memory cap beyond the file size limit. A small file can still describe a graph that
//! allocates a great deal of memory or computes for a long time, and the deadline is measured,
//! not enforced: a call that never returns holds its thread. That is acceptable only for a
//! closed test whose entrants are trusted. The sandboxed runner this grows into, with no
//! network, a read-only filesystem and an enforced memory cap, is `docs/architecture.md`
//! section 5.4.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use botshot_proto::policy::Layout;
use botshot_proto::policy::{PolicyError, TRADER_OBSERVATION_LEN, TraderAction, TraderPolicy};
use tract_onnx::data_resolver::ModelDataResolver;
use tract_onnx::pb::ModelProto;
use tract_onnx::prelude::*;

mod mlp;
mod reader;
mod sweep;
mod vet;

pub use mlp::{Dense, Shape, describe, write_mlp};
pub use reader::{OnnxReader, load_reader, qualify_reader};
use vet::Contract;

/// The largest model file accepted. Small on purpose: this version runs models on CPU.
pub const MAX_MODEL_BYTES: usize = 8 << 20;

type Plan = Arc<TypedRunnableModel>;

/// A loaded model of any [`Layout`]: called once a step as a pure function, its state kept here.
pub struct OnnxModel {
    plan: Plan,
    layout: Layout,
    deadline: Duration,
    state: Vec<f32>,
}

impl OnnxModel {
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// One call: the observation in, the action out, the state carried to the next call.
    pub fn call(&mut self, observation: &[f32]) -> Result<Vec<f32>, PolicyError> {
        self.call_timed(observation).0
    }

    /// Sets the state to zeros.
    pub fn reset(&mut self) {
        self.state.iter_mut().for_each(|v| *v = 0.0);
    }

    /// [`OnnxModel::call`], also returning how long the call took by the same clock the
    /// deadline is judged on.
    pub fn call_timed(&mut self, observation: &[f32]) -> (Result<Vec<f32>, PolicyError>, Duration) {
        if observation.len() != self.layout.observation {
            let error = PolicyError::Failed(format!(
                "this model takes {} numbers, not {}",
                self.layout.observation,
                observation.len()
            ));
            return (Err(error), Duration::ZERO);
        }
        let started = Instant::now();
        let answer = call(&self.plan, &self.layout, observation, &self.state);
        let took = started.elapsed();
        // On time means strictly inside the deadline, so a zero deadline is always late.
        if took >= self.deadline {
            let limit_ms = u64::try_from(self.deadline.as_millis()).unwrap_or(u64::MAX);
            return (Err(PolicyError::Late { limit_ms }), took);
        }
        let result = answer.and_then(|(action, state)| {
            if let Some(index) = action.iter().position(|v| !v.is_finite()) {
                let field = if self.layout == Layout::TRADER {
                    ["target", "urgency"][index].to_string()
                } else {
                    format!("action[{index}]")
                };
                return Err(PolicyError::Invalid(format!(
                    "{field} is {}, not a finite number",
                    action[index]
                )));
            }
            if let Some(index) = state.iter().position(|v| !v.is_finite()) {
                return Err(PolicyError::Invalid(format!(
                    "state_out[{index}] is {}, not a finite number",
                    state[index]
                )));
            }
            self.state = state;
            Ok(action)
        });
        (result, took)
    }
}

/// A loaded Trader, ready to play one world.
pub struct OnnxTrader(OnnxModel);

impl TraderPolicy for OnnxTrader {
    fn decide(
        &mut self,
        observation: &[f32; TRADER_OBSERVATION_LEN],
    ) -> Result<TraderAction, PolicyError> {
        self.decide_timed(observation).0
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

impl OnnxTrader {
    /// [`TraderPolicy::decide`], also returning how long the call took.
    fn decide_timed(
        &mut self,
        observation: &[f32; TRADER_OBSERVATION_LEN],
    ) -> (Result<TraderAction, PolicyError>, Duration) {
        let (result, took) = self.0.call_timed(observation);
        let result = result.map(|action| TraderAction {
            target: f64::from(action[0]).clamp(-1.0, 1.0),
            urgency: f64::from(action[1]).clamp(0.0, 1.0),
        });
        (result, took)
    }
}

/// Why a file was not accepted as a Trader.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    TooLarge {
        bytes: usize,
        limit: usize,
    },
    /// Not an ONNX graph this runner can read: not ONNX at all, an operator set or operator it
    /// does not run, or weights kept outside the file.
    NotAModel(String),
    /// A readable graph whose tensors do not match the Trader contract.
    Contract(String),
    /// A readable graph whose tensors do not match the layout it was loaded for, or a layout
    /// that is not one ([`Layout::is_valid`]).
    Layout {
        layout: &'static str,
        detail: String,
    },
    /// It loaded but could not be run, or, in [`qualify`], a call gave no valid action in time.
    Failed(String),
    /// In [`qualify_reader`], the same inputs asked twice gave two different answers.
    NotPure(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { bytes, limit } => {
                write!(f, "the file is {bytes} bytes; the limit is {limit}")
            }
            Self::NotAModel(detail) => write!(f, "not a readable ONNX model: {detail}"),
            Self::Contract(detail) => write!(f, "does not match the Trader contract: {detail}"),
            Self::Layout { layout, detail } => {
                write!(f, "does not match the {layout} contract: {detail}")
            }
            Self::Failed(detail) => write!(f, "the model could not be run: {detail}"),
            Self::NotPure(detail) => write!(f, "not pure: {detail}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// What a qualification run measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Qualified {
    pub calls: u32,
    pub slowest: Duration,
    pub mean: Duration,
}

/// Loads a Trader. `deadline` is the time each later call to `decide` is allowed.
pub fn load(bytes: &[u8], deadline: Duration) -> Result<OnnxTrader, LoadError> {
    load_layout(bytes, &Layout::TRADER, deadline).map(OnnxTrader)
}

/// Loads a model of any layout. `deadline` is the time each later call is allowed.
pub fn load_layout(
    bytes: &[u8],
    layout: &Layout,
    deadline: Duration,
) -> Result<OnnxModel, LoadError> {
    if !layout.is_valid() {
        return Err(LoadError::Layout {
            layout: layout.name,
            detail: format!(
                "every length must be from 1 to {}",
                botshot_proto::policy::MAX_LAYOUT_LEN
            ),
        });
    }
    let plan = plan_for(bytes, &Contract::of_layout(layout))?;
    Ok(OnnxModel {
        plan,
        layout: *layout,
        deadline,
        state: vec![0.0; layout.state],
    })
}

/// Loads a Trader and runs it over a fixed set of observations: it must match the contract,
/// give valid actions and answer every call inside `deadline`.
///
/// The set is the same for every model and every run: two legs of 150 steps that cover the
/// range of every observation field, with the state reset before each leg as in a match.
pub fn qualify(bytes: &[u8], deadline: Duration) -> Result<Qualified, LoadError> {
    qualify_layout(bytes, &Layout::TRADER, deadline)
}

/// [`qualify`] for a model of any layout. The Trader is asked the Trader's questions; any other
/// layout a fixed set of the same size that knows nothing of what the fields mean: every value
/// from −1 to 1, zeros, and a shock of ±3 on every field every 37th call.
pub fn qualify_layout(
    bytes: &[u8],
    layout: &Layout,
    deadline: Duration,
) -> Result<Qualified, LoadError> {
    let mut model = load_layout(bytes, layout, deadline)?;
    let legs = if *layout == Layout::TRADER {
        sweep::legs()
            .into_iter()
            .map(|leg| leg.into_iter().map(|o| o.to_vec()).collect())
            .collect()
    } else {
        sweep::generic_legs(layout.observation)
    };
    let total = legs.iter().map(Vec::len).sum::<usize>();
    let mut calls = 0u32;
    let mut slowest = Duration::ZERO;
    let mut spent = Duration::ZERO;
    for leg in &legs {
        model.reset();
        for observation in leg {
            let (result, took) = model.call_timed(observation);
            calls += 1;
            if let Err(error) = result {
                return Err(LoadError::Failed(format!(
                    "qualification call {calls} of {total} gave no action: {error}"
                )));
            }
            slowest = slowest.max(took);
            spent += took;
        }
    }
    Ok(Qualified {
        calls,
        slowest,
        mean: spent / calls,
    })
}

/// A model file shipped with botshot, for trying an upload without training anything.
pub struct Sample {
    /// A file name, such as `hold.onnx`.
    pub name: &'static str,
    pub description: &'static str,
    pub bytes: &'static [u8],
}

static SAMPLES: [Sample; 3] = [
    Sample {
        name: "hold.onnx",
        description: "Keeps the position it starts with: it targets what it holds, passively, \
                      and never changes its mind.",
        bytes: include_bytes!("../samples/hold.onnx"),
    },
    Sample {
        name: "deleverage.onnx",
        description: "Holds its position until the margin ratio passes 0.5, then cuts it in \
                      step with the ratio, to nothing at 1.0, more urgently the closer it gets.",
        bytes: include_bytes!("../samples/deleverage.onnx"),
    },
    Sample {
        name: "momentum.onnx",
        description: "Leans with recent returns. It keeps a moving average of the last return \
                      in its state and targets tanh(10 × average) at normal urgency.",
        bytes: include_bytes!("../samples/momentum.onnx"),
    },
];

/// The sample models built into this crate.
pub fn samples() -> &'static [Sample] {
    &SAMPLES
}

/// Reads, vets and prepares a file for `contract`: every rule in the crate's documentation.
fn plan_for(bytes: &[u8], contract: &Contract) -> Result<Plan, LoadError> {
    if bytes.len() > MAX_MODEL_BYTES {
        return Err(LoadError::TooLarge {
            bytes: bytes.len(),
            limit: MAX_MODEL_BYTES,
        });
    }
    let framework = framework();
    let proto = framework
        .proto_model_for_read(&mut &*bytes)
        .map_err(|e| LoadError::NotAModel(format!("the bytes are not an ONNX file ({e})")))?;
    let implemented: HashSet<&str> = framework.op_register.0.keys().map(String::as_str).collect();
    vet::format(&proto, &implemented)?;
    vet::contract(
        proto.graph.as_ref().expect("vet::format checked the graph"),
        contract,
    )?;

    // tract has panicking paths for inputs it does not expect. A file is untrusted input, so a
    // panic while preparing it is a refusal, not a crash of the server.
    catch_unwind(AssertUnwindSafe(|| prepare(&framework, &proto, contract))).unwrap_or_else(
        |panic| {
            Err(LoadError::Failed(format!(
                "the runtime stopped while preparing the model: {}",
                panic_text(&panic)
            )))
        },
    )
}

/// tract's ONNX reader with a data resolver that reads nothing. `vet::format` refuses external
/// data before parsing; this makes the runtime refuse it too if a reference ever got past.
fn framework() -> tract_onnx::Onnx {
    tract_onnx::Onnx {
        provider: Arc::new(NoExternalData),
        ..tract_onnx::onnx()
    }
}

struct NoExternalData;

impl ModelDataResolver for NoExternalData {
    fn read_bytes_from_path(
        &self,
        _buf: &mut Vec<u8>,
        p: &Path,
        _offset: usize,
        _length: Option<usize>,
    ) -> TractResult<()> {
        Err(TractError::msg(format!(
            "external data is not accepted (asked for {p:?})"
        )))
    }

    fn read_external(
        &self,
        _buf: &mut Vec<u8>,
        _model_dir: &str,
        location: &str,
        _offset: usize,
        _length: Option<usize>,
    ) -> TractResult<()> {
        Err(TractError::msg(format!(
            "external data is not accepted (asked for {location:?})"
        )))
    }
}

/// Builds the runnable plan from a vetted proto, pinned to the contract's input shapes, and
/// checks what it computes.
fn prepare(
    framework: &tract_onnx::Onnx,
    proto: &ModelProto,
    contract: &Contract,
) -> Result<Plan, LoadError> {
    let mut model = framework
        .model_for_proto_model(proto)
        .map_err(|e| LoadError::NotAModel(error_text(&e)))?;
    let unreadable = |e: TractError| LoadError::Failed(error_text(&e));
    model
        .set_input_names(contract.inputs.iter().map(|port| port.name))
        .map_err(unreadable)?;
    model
        .select_outputs_by_name(contract.outputs.iter().map(|port| port.name))
        .map_err(unreadable)?;
    for (index, port) in contract.inputs.iter().enumerate() {
        model
            .set_input_fact(index, f32::fact(&port.shape).into())
            .map_err(unreadable)?;
    }

    let model = model.into_typed().map_err(|e| {
        LoadError::Failed(format!(
            "the graph does not work out for the contract's input shapes: {}",
            error_text(&e)
        ))
    })?;
    for (index, port) in contract.outputs.iter().enumerate() {
        let fact = model.output_fact(index).map_err(unreadable)?;
        if fact.datum_type != f32::datum_type()
            || fact.shape.as_concrete() != Some(port.shape.as_slice())
        {
            return Err(contract.mismatch(format!(
                "output `{}` comes out as {:?} of shape {:?}; it must be float32 of shape {:?}",
                port.name, fact.datum_type, fact.shape, port.shape
            )));
        }
    }
    let plan = model
        .into_optimized()
        .and_then(|model| model.into_runnable())
        .map_err(unreadable)?;

    // One call on zeros proves the plan runs and gives the shapes it promised.
    let zeros: Vec<Vec<f32>> = contract
        .inputs
        .iter()
        .map(|port| vec![0.0; port.len()])
        .collect();
    let inputs: Vec<&[f32]> = zeros.iter().map(Vec::as_slice).collect();
    run(&plan, contract, &inputs)
        .map_err(|e| LoadError::Failed(format!("a first call on zeros failed: {e}")))?;
    Ok(plan)
}

/// Runs a layout's graph once: the action and the next state.
fn call(
    plan: &Plan,
    layout: &Layout,
    observation: &[f32],
    state: &[f32],
) -> Result<(Vec<f32>, Vec<f32>), PolicyError> {
    let mut outputs = run(plan, &Contract::of_layout(layout), &[observation, state])?;
    let state = outputs.pop().expect("a layout has two outputs");
    let action = outputs.pop().expect("a layout has two outputs");
    Ok((action, state))
}

/// Runs the graph once on one slice per input, in the contract's order. Errors are `Failed`
/// when the runtime could not run it and `Invalid` when what came back is not the contract's
/// shape.
fn run(plan: &Plan, contract: &Contract, inputs: &[&[f32]]) -> Result<Vec<Vec<f32>>, PolicyError> {
    let failed = |e: TractError| PolicyError::Failed(error_text(&e));
    let mut values = TVec::new();
    for (port, data) in contract.inputs.iter().zip(inputs) {
        values.push(
            Tensor::from_shape(&port.shape, data)
                .map_err(failed)?
                .into_tvalue(),
        );
    }
    let outputs = catch_unwind(AssertUnwindSafe(|| plan.run(values)))
        .map_err(|panic| {
            PolicyError::Failed(format!("the runtime stopped: {}", panic_text(&panic)))
        })?
        .map_err(failed)?;
    if outputs.len() != contract.outputs.len() {
        return Err(PolicyError::Invalid(format!(
            "{} outputs came back instead of {}",
            outputs.len(),
            contract.outputs.len()
        )));
    }
    outputs
        .iter()
        .zip(&contract.outputs)
        .map(|(value, port)| read(value, port))
        .collect()
}

fn read(value: &TValue, port: &vet::Port) -> Result<Vec<f32>, PolicyError> {
    let wrong = || {
        PolicyError::Invalid(format!(
            "`{}` came back as {:?} of shape {:?}",
            port.name,
            value.datum_type(),
            value.shape()
        ))
    };
    if value.datum_type() != f32::datum_type() || value.shape() != port.shape.as_slice() {
        return Err(wrong());
    }
    let view = value.try_as_plain_ram().map_err(|_| wrong())?;
    let values = view.as_slice::<f32>().map_err(|_| wrong())?;
    Ok(values.to_vec())
}

/// A runtime error as one line, cut to a length that fits in an upload response. tract's
/// errors can quote whole protobuf nodes.
fn error_text(error: &TractError) -> String {
    const LIMIT: usize = 400;
    let text = format!("{error:#}");
    match text.char_indices().nth(LIMIT) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text,
    }
}

fn panic_text(panic: &Box<dyn std::any::Any + Send>) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with no message".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn momentum() -> OnnxTrader {
        let sample = samples()
            .iter()
            .find(|s| s.name == "momentum.onnx")
            .unwrap();
        load(sample.bytes, Duration::from_secs(5)).unwrap()
    }

    fn rising(last_return: f32) -> [f32; TRADER_OBSERVATION_LEN] {
        let mut observation = [0.0; TRADER_OBSERVATION_LEN];
        observation[1] = last_return;
        observation
    }

    /// A late call's state is thrown away: the call after it continues from the state before.
    #[test]
    fn a_late_call_leaves_the_state_alone() {
        let mut trader = momentum();
        trader.decide(&rising(1.0)).unwrap();
        let before = trader.0.state.clone();
        assert_eq!(before[0], 0.2);

        let deadline = trader.0.deadline;
        trader.0.deadline = Duration::ZERO;
        assert_eq!(
            trader.decide(&rising(1.0)),
            Err(PolicyError::Late { limit_ms: 0 })
        );
        assert_eq!(trader.0.state, before);

        trader.0.deadline = deadline;
        trader.decide(&rising(1.0)).unwrap();
        // 0.8 * 0.2 + 0.2 * 1.0: one update on top of the first call, not two.
        assert!(
            (trader.0.state[0] - 0.36).abs() < 1e-6,
            "{}",
            trader.0.state[0]
        );
    }

    #[test]
    fn the_resolver_reads_nothing() {
        let dir = std::env::temp_dir();
        let mut buf = Vec::new();
        assert!(
            NoExternalData
                .read_external(&mut buf, dir.to_str().unwrap(), "weights.bin", 0, None)
                .is_err()
        );
        assert!(
            NoExternalData
                .read_bytes_from_path(&mut buf, &dir, 0, None)
                .is_err()
        );
        assert!(buf.is_empty());
    }

    #[test]
    fn long_runtime_errors_are_cut() {
        let error = TractError::msg("x".repeat(2000));
        let text = error_text(&error);
        assert_eq!(text.chars().count(), 401);
        assert!(text.ends_with('…'));
    }
}
