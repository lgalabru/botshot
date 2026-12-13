//! The Trader runner, given to the engine as a [`TraderLoader`].

use std::time::Duration;

use botshot_engine::catalog::{SampleModel, TraderLoader};
use botshot_kit::{Layout, Loader, Policy, PolicyError};
use botshot_proto::policy::{PolicyError as TraderError, TRADER_OBSERVATION_LEN, TraderPolicy};

pub struct RunnerLoader;

impl TraderLoader for RunnerLoader {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        botshot_runner::qualify(bytes, deadline)
            .map(|measured| measured_text(&measured, deadline))
            .map_err(|error| error.to_string())
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn TraderPolicy>, String> {
        botshot_runner::load(bytes, deadline)
            .map(|trader| Box::new(trader) as Box<dyn TraderPolicy>)
            .map_err(|error| error.to_string())
    }

    fn samples(&self) -> Vec<SampleModel> {
        botshot_runner::samples()
            .iter()
            .map(|sample| SampleModel {
                name: sample.name.into(),
                description: sample.description.into(),
                bytes: sample.bytes,
            })
            .collect()
    }
}

/// The same runner, given to module games as the kit's [`Loader`]. Its models take the Trader
/// observation and give `[target, urgency]`.
impl Loader for RunnerLoader {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        botshot_runner::load(bytes, deadline)
            .map(|trader| Box::new(RunnerPolicy(Box::new(trader))) as Box<dyn Policy>)
            .map_err(|error| error.to_string())
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        <Self as TraderLoader>::qualify(self, bytes, deadline)
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        botshot_runner::load_layout(bytes, layout, deadline)
            .map(|model| Box::new(ModelPolicy(model)) as Box<dyn Policy>)
            .map_err(|error| error.to_string())
    }

    fn qualify_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        botshot_runner::qualify_layout(bytes, layout, deadline)
            .map(|measured| measured_text(&measured, deadline))
            .map_err(|error| error.to_string())
    }
}

fn measured_text(measured: &botshot_runner::Qualified, deadline: Duration) -> String {
    format!(
        "{} calls answered; slowest {} µs, mean {} µs, against a deadline of {} ms",
        measured.calls,
        measured.slowest.as_micros(),
        measured.mean.as_micros(),
        deadline.as_millis()
    )
}

/// A model of any layout: the runner already speaks in plain vectors.
struct ModelPolicy(botshot_runner::OnnxModel);

impl Policy for ModelPolicy {
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        self.0.call(input).map_err(|error| match error {
            TraderError::Late { limit_ms } => PolicyError::Late { limit_ms },
            TraderError::Invalid(detail) => PolicyError::Invalid(detail),
            TraderError::Failed(detail) => PolicyError::Failed(detail),
        })
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

struct RunnerPolicy(Box<dyn TraderPolicy>);

impl Policy for RunnerPolicy {
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        let observation: &[f32; TRADER_OBSERVATION_LEN] = input.try_into().map_err(|_| {
            PolicyError::Failed(format!(
                "this model takes {TRADER_OBSERVATION_LEN} numbers, not {}",
                input.len()
            ))
        })?;
        let action = self.0.decide(observation).map_err(|error| match error {
            TraderError::Late { limit_ms } => PolicyError::Late { limit_ms },
            TraderError::Invalid(detail) => PolicyError::Invalid(detail),
            TraderError::Failed(detail) => PolicyError::Failed(detail),
        })?;
        Ok(vec![action.target as f32, action.urgency as f32])
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> &'static [u8] {
        botshot_runner::samples()
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .bytes
    }

    /// A module game qualifies a file through the kit's trait, as an arena game does through
    /// the engine's.
    #[test]
    fn qualify_runs_the_fixed_calls_for_module_games() {
        let loader: &dyn Loader = &RunnerLoader;
        let measured = loader
            .qualify(sample("momentum.onnx"), Duration::from_secs(5))
            .unwrap();
        assert!(measured.starts_with("300 calls answered"), "{measured}");
        let refused = loader
            .qualify(b"not a model", Duration::from_secs(5))
            .unwrap_err();
        assert!(
            refused.starts_with("not a readable ONNX model"),
            "{refused}"
        );
        let late = loader
            .qualify(sample("hold.onnx"), Duration::ZERO)
            .unwrap_err();
        assert!(late.contains("no answer within 0 ms"), "{late}");
    }

    /// A layout other than the Trader's reaches the runner with its own lengths, and the
    /// Trader's layout is the plain `load`.
    #[test]
    fn a_layout_is_loaded_with_its_own_lengths() {
        let loader: &dyn Loader = &RunnerLoader;
        let hold = sample("hold.onnx");
        let mut policy = loader
            .load_layout(hold, &Layout::TRADER, Duration::from_secs(5))
            .unwrap();
        assert_eq!(
            policy.call(&[0.0; TRADER_OBSERVATION_LEN]).unwrap(),
            vec![0.0, 0.0]
        );
        let measured = loader
            .qualify_layout(hold, &Layout::TRADER, Duration::from_secs(5))
            .unwrap();
        assert!(measured.starts_with("300 calls answered"), "{measured}");
        let wide = Layout {
            name: "wide/1",
            observation: 32,
            state: 16,
            action: 4,
        };
        let refused = loader
            .load_layout(hold, &wide, Duration::from_secs(5))
            .err()
            .unwrap();
        assert!(
            refused.starts_with("does not match the wide/1 contract"),
            "{refused}"
        );
        let refused = loader
            .qualify_layout(hold, &wide, Duration::from_secs(5))
            .unwrap_err();
        assert!(
            refused.starts_with("does not match the wide/1 contract"),
            "{refused}"
        );
    }

    /// A late call comes back as `Late`, so a game can tell it from a model that failed.
    #[test]
    fn a_call_says_why_it_gave_no_action() {
        let mut policy = Loader::load(&RunnerLoader, sample("hold.onnx"), Duration::ZERO).unwrap();
        let error = policy.call(&[0.0; TRADER_OBSERVATION_LEN]).unwrap_err();
        assert_eq!(error, PolicyError::Late { limit_ms: 0 });
        assert_eq!(error.status(), "late");
        let mut policy =
            Loader::load(&RunnerLoader, sample("hold.onnx"), Duration::from_secs(5)).unwrap();
        assert_eq!(
            policy.call(&[0.0; 3]).unwrap_err().status(),
            "failed",
            "a wrong-length observation never reaches the model"
        );
        assert_eq!(
            policy.call(&[0.0; TRADER_OBSERVATION_LEN]).unwrap(),
            vec![0.0, 0.0]
        );
    }
}
