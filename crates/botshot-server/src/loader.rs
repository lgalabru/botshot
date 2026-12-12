//! The Trader runner, given to the engine as a [`TraderLoader`].

use std::time::Duration;

use botshot_engine::catalog::{SampleModel, TraderLoader};
use botshot_kit::{Loader, Policy};
use botshot_proto::policy::{TRADER_OBSERVATION_LEN, TraderPolicy};

pub struct RunnerLoader;

impl TraderLoader for RunnerLoader {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        botshot_runner::qualify(bytes, deadline)
            .map(|measured| {
                format!(
                    "{} calls answered; slowest {} µs, mean {} µs, against a deadline of {} ms",
                    measured.calls,
                    measured.slowest.as_micros(),
                    measured.mean.as_micros(),
                    deadline.as_millis()
                )
            })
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
}

struct RunnerPolicy(Box<dyn TraderPolicy>);

impl Policy for RunnerPolicy {
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, String> {
        let observation: &[f32; TRADER_OBSERVATION_LEN] = input.try_into().map_err(|_| {
            format!(
                "this model takes {TRADER_OBSERVATION_LEN} numbers, not {}",
                input.len()
            )
        })?;
        let action = self
            .0
            .decide(observation)
            .map_err(|error| error.to_string())?;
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
        assert!(refused.starts_with("not a readable ONNX model"), "{refused}");
        let late = loader
            .qualify(sample("hold.onnx"), Duration::ZERO)
            .unwrap_err();
        assert!(late.contains("no answer within 0 ms"), "{late}");
    }
}
