//! The Trader runner, given to the engine as a [`TraderLoader`].

use std::time::Duration;

use botshot_engine::catalog::{SampleModel, TraderLoader};
use botshot_proto::policy::TraderPolicy;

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
