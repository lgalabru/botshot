//! Paper Trail on the kit's test host: the arithmetic, the lottery, the tape, the entry and
//! whole stages, with the real ONNX runner behind the kit's `Loader`.

use std::sync::Arc;
use std::time::Duration;

use botshot_kit::testing::{MatchRun, TestMatch};
use botshot_kit::{
    Loader, Policy, PolicyError, READER_CONTEXT_LEN, READER_FILE_LEN, READER_TAPE_LEN, Reader,
};
use botshot_proto::policy::PolicyError as RunnerError;

use super::PaperTrail;

// ---- A loader over the real runner ----------------------------------------------------------

/// The ONNX runner, as the server gives it. `fixed` replaces every deadline, so a debug build's
/// slow calls never turn into faults and a run depends only on its inputs.
#[derive(Default)]
pub(super) struct Runner {
    fixed: Option<Duration>,
}

impl Runner {
    pub(super) fn steady() -> Arc<Self> {
        Arc::new(Self {
            fixed: Some(Duration::from_secs(10)),
        })
    }
}

struct RunnerReader(botshot_runner::OnnxReader);

impl Reader for RunnerReader {
    fn read(
        &self,
        tape: &[f32; READER_TAPE_LEN],
        context: &[f32; READER_CONTEXT_LEN],
        file: &[f32; READER_FILE_LEN],
    ) -> Result<[f32; READER_FILE_LEN], PolicyError> {
        self.0
            .read(tape, context, file)
            .map_err(|error| match error {
                RunnerError::Late { limit_ms } => PolicyError::Late { limit_ms },
                RunnerError::Invalid(detail) => PolicyError::Invalid(detail),
                RunnerError::Failed(detail) => PolicyError::Failed(detail),
            })
    }
}

impl Loader for Runner {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Err("Paper Trail loads readers only".into())
    }

    fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err("Paper Trail loads readers only".into())
    }

    fn load_reader(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Reader>, String> {
        botshot_runner::load_reader(bytes, self.fixed.unwrap_or(deadline))
            .map(|reader| Box::new(RunnerReader(reader)) as Box<dyn Reader>)
            .map_err(|error| error.to_string())
    }

    fn qualify_reader(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        botshot_runner::qualify_reader(bytes, self.fixed.unwrap_or(deadline))
            .map(|q| format!("{} calls answered", q.calls))
            .map_err(|error| error.to_string())
    }
}

// ---- Fields ---------------------------------------------------------------------------------

const HOUSES: [(&str, &str); 5] = [
    ("Prior", "prior"),
    ("Flow reader", "flow_reader"),
    ("Whale watcher", "whale_watcher"),
    ("Hothead", "hothead"),
    ("Skeptic", "skeptic"),
];

fn game(preset: &str, seed: u64) -> TestMatch {
    let mut m = TestMatch::new(PaperTrail)
        .preset(preset)
        .seed(seed)
        .loader(Runner::steady());
    for (name, id) in HOUSES {
        m = m.house(name, id);
    }
    m
}

fn run(m: TestMatch) -> MatchRun {
    m.run()
}

#[test]
fn quick_test_plays_to_the_end() {
    let out = run(game("quick_test", 7));
    let stage = &out.stages[0];
    assert_eq!(
        stage.records_of("pt.round").len(),
        3,
        "warm-up and two rounds"
    );
    assert!(!stage.records_of("pt.tape").is_empty());
    assert_eq!(out.results[0].rows.len(), 5);
    for check in stage.records_of("pt.checks") {
        assert_eq!(check["ok"], true, "{check}");
    }
}
