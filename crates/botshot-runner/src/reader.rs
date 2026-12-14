//! Readers, contract `reader/1` (`botshot_proto::reader`): a tape, a context and the file the
//! reader last wrote in, the next file out. The same file rules and refusals as a Trader; no
//! state, so the runner keeps nothing between calls and a reader is asked to be pure.

use std::time::{Duration, Instant};

use botshot_proto::policy::PolicyError;
use botshot_proto::reader::{READER_CONTEXT_LEN, READER_FILE_LEN, READER_TAPE_LEN};

use crate::sweep::{READER_CALLS_PER_LEG, reader_legs};
use crate::vet::Contract;
use crate::{LoadError, Plan, Qualified, plan_for, run};

/// Every this many qualification calls, the same inputs are asked again and must give the same
/// bytes.
const PURITY_EVERY: usize = 10;

/// A loaded reader. It holds the plan and the deadline, nothing a call could change.
pub struct OnnxReader {
    plan: Plan,
    contract: Contract,
    deadline: Duration,
}

impl OnnxReader {
    /// One call. An answer at or after the deadline is [`PolicyError::Late`]; one holding a
    /// value that is not finite is [`PolicyError::Invalid`]. Either way the caller keeps the
    /// file it had.
    pub fn read(
        &self,
        tape: &[f32; READER_TAPE_LEN],
        context: &[f32; READER_CONTEXT_LEN],
        file: &[f32; READER_FILE_LEN],
    ) -> Result<[f32; READER_FILE_LEN], PolicyError> {
        self.read_timed(tape, context, file).0
    }

    /// [`OnnxReader::read`], also returning how long the call took by the clock the deadline is
    /// judged on.
    pub fn read_timed(
        &self,
        tape: &[f32; READER_TAPE_LEN],
        context: &[f32; READER_CONTEXT_LEN],
        file: &[f32; READER_FILE_LEN],
    ) -> (Result<[f32; READER_FILE_LEN], PolicyError>, Duration) {
        let started = Instant::now();
        let answer = run(&self.plan, &self.contract, &[tape, context, file]);
        let took = started.elapsed();
        // On time means strictly inside the deadline, so a zero deadline is always late.
        if took >= self.deadline {
            let limit_ms = u64::try_from(self.deadline.as_millis()).unwrap_or(u64::MAX);
            return (Err(PolicyError::Late { limit_ms }), took);
        }
        let result = answer.and_then(|mut outputs| {
            let out = outputs.pop().expect("a reader has one output");
            if let Some(index) = out.iter().position(|v| !v.is_finite()) {
                return Err(PolicyError::Invalid(format!(
                    "case_file_out[{index}] is {}, not a finite number",
                    out[index]
                )));
            }
            let mut file = [0.0f32; READER_FILE_LEN];
            file.copy_from_slice(&out);
            Ok(file)
        });
        (result, took)
    }

    pub fn deadline(&self) -> Duration {
        self.deadline
    }
}

/// Loads a reader. `deadline` is the time each later call is allowed.
pub fn load_reader(bytes: &[u8], deadline: Duration) -> Result<OnnxReader, LoadError> {
    let contract = Contract::reader();
    let plan = plan_for(bytes, &contract)?;
    Ok(OnnxReader {
        plan,
        contract,
        deadline,
    })
}

/// Loads a reader and runs it over a fixed set of inputs: three legs of 100 calls, each call
/// handed the file the one before returned, the file starting from zeros in each leg. Every call
/// must answer with finite numbers inside `deadline`, and every tenth is asked twice and must
/// give the same bytes both times ([`LoadError::NotPure`]).
pub fn qualify_reader(bytes: &[u8], deadline: Duration) -> Result<Qualified, LoadError> {
    let reader = load_reader(bytes, deadline)?;
    qualify_with(|tape, context, file| reader.read_timed(tape, context, file))
}

type Call<'a> = &'a [f32; READER_TAPE_LEN];

/// The qualification loop over any call, so a test can hand it one that is not pure.
pub(crate) fn qualify_with(
    mut read: impl FnMut(
        Call<'_>,
        &[f32; READER_CONTEXT_LEN],
        &[f32; READER_FILE_LEN],
    ) -> (Result<[f32; READER_FILE_LEN], PolicyError>, Duration),
) -> Result<Qualified, LoadError> {
    let legs = reader_legs();
    let total = legs.len() * READER_CALLS_PER_LEG;
    let mut calls = 0u32;
    let mut slowest = Duration::ZERO;
    let mut spent = Duration::ZERO;
    for leg in &legs {
        let mut file = [0.0f32; READER_FILE_LEN];
        for (index, input) in leg.iter().enumerate() {
            let tape: &[f32; READER_TAPE_LEN] = input
                .tape
                .as_slice()
                .try_into()
                .expect("the sweep builds whole tapes");
            let (result, took) = read(tape, &input.context, &file);
            calls += 1;
            let out = result.map_err(|error| {
                LoadError::Failed(format!(
                    "qualification call {calls} of {total} gave no file: {error}"
                ))
            })?;
            slowest = slowest.max(took);
            spent += took;
            if index % PURITY_EVERY == PURITY_EVERY - 1 {
                let (again, _) = read(tape, &input.context, &file);
                let same = again.is_ok_and(|again| {
                    again
                        .iter()
                        .zip(&out)
                        .all(|(a, b)| a.to_bits() == b.to_bits())
                });
                if !same {
                    return Err(LoadError::NotPure(format!(
                        "qualification call {calls} of {total}, asked twice with the same \
                         inputs, gave two different files"
                    )));
                }
            }
            file = out;
        }
    }
    Ok(Qualified {
        calls,
        slowest,
        mean: spent / calls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_that_answers_differently_twice_is_not_pure() {
        let mut count = 0u32;
        let refused = qualify_with(|_, _, _| {
            count += 1;
            let mut file = [0.0; READER_FILE_LEN];
            file[48] = count as f32;
            (Ok(file), Duration::ZERO)
        })
        .unwrap_err();
        match refused {
            LoadError::NotPure(detail) => {
                assert!(detail.contains("call 10 of 300"), "{detail}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_pure_reader_answers_three_hundred_calls_and_thirty_repeats() {
        let mut asked = 0u32;
        let measured = qualify_with(|_, context, file| {
            asked += 1;
            let mut out = *file;
            out[48] += context[2];
            (Ok(out), Duration::from_micros(3))
        })
        .unwrap();
        assert_eq!(measured.calls, 300);
        assert_eq!(asked, 330);
        assert_eq!(measured.slowest, Duration::from_micros(3));
    }
}
