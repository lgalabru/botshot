//! The check every model file passes before it is tasted (section 4): the size cap, the loader,
//! the runner's qualification and the shape. It runs off the stage thread, on a file's bytes
//! only: the file is never run except through the loader.

use std::time::{Duration, Instant};

use botshot_kit::Loader;
use serde_json::{Value, json};

/// How long loading a file may take before it is refused.
pub(crate) const LOAD_DEADLINE: Duration = Duration::from_secs(5);

/// A file's shape as the document shows it.
pub(crate) fn shape_json(shape: &botshot_runner::Shape) -> Value {
    json!({"params": shape.params, "ops": shape.ops, "depth": shape.depth,
           "stateful": shape.stateful})
}

/// What the check found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Checked {
    /// `None` when the file passed; else `over_cap`, `not_a_model` or `slow`.
    pub code: Option<&'static str>,
    pub detail: String,
    pub shape: Option<Value>,
    pub calls: u32,
    pub slowest_us: u64,
    pub ms: u64,
}

impl Checked {
    pub fn passed(&self) -> bool {
        self.code.is_none()
    }

    fn failed(code: &'static str, detail: String, started: Instant) -> Self {
        Self {
            code: Some(code),
            detail,
            shape: None,
            calls: 0,
            slowest_us: 0,
            ms: started.elapsed().as_millis() as u64,
        }
    }
}

/// Checks one file: at most `max_bytes` (`over_cap`); loads (`not_a_model`, with the loader's
/// message); the qualification with every call under a fifth of `deadline_ms` (`slow`); then
/// the shape, read from the graph.
pub(crate) fn check(
    loader: &dyn Loader,
    bytes: &[u8],
    max_bytes: u64,
    deadline_ms: u64,
) -> Checked {
    let started = Instant::now();
    if bytes.len() as u64 > max_bytes {
        return Checked::failed(
            "over_cap",
            format!("{} bytes; the cap is {max_bytes}", bytes.len()),
            started,
        );
    }
    if let Err(error) = loader.load(bytes, LOAD_DEADLINE) {
        return Checked::failed("not_a_model", error, started);
    }
    let deadline = Duration::from_micros(deadline_ms * 1000 / 5);
    // A call that misses the bound once may be the host's fault: on a busy machine a thread is
    // set aside for a few milliseconds now and then, and a model answering in microseconds
    // failed the check with another seat's identical file passing beside it. So the check runs
    // twice before calling a model slow; one that is slow misses on both runs.
    let measured = match loader.qualify(bytes, deadline).or_else(|error| {
        if error.contains("no answer within") {
            loader.qualify(bytes, deadline)
        } else {
            Err(error)
        }
    }) {
        Ok(measured) => measured,
        Err(error) if error.contains("no answer within") => {
            return Checked::failed(
                "slow",
                format!(
                    "every call must answer within {} µs, a fifth of the deadline: {error}",
                    deadline.as_micros()
                ),
                started,
            );
        }
        Err(error) => return Checked::failed("not_a_model", error, started),
    };
    let shape = match botshot_runner::describe(bytes) {
        Ok(shape) => shape,
        Err(error) => return Checked::failed("not_a_model", error.to_string(), started),
    };
    Checked {
        code: None,
        calls: number_before(&measured, " calls").unwrap_or(0) as u32,
        slowest_us: number_after(&measured, "slowest ").unwrap_or(0),
        detail: measured,
        shape: Some(shape_json(&shape)),
        ms: started.elapsed().as_millis() as u64,
    }
}

/// The whole number just before `marker` in `text`: "300 calls answered" gives 300.
fn number_before(text: &str, marker: &str) -> Option<u64> {
    let at = text.find(marker)?;
    let digits: String = text[..at]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.chars().rev().collect::<String>().parse().ok()
}

/// The whole number just after `marker` in `text`.
fn number_after(text: &str, marker: &str) -> Option<u64> {
    let at = text.find(marker)? + marker.len();
    let digits: String = text[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qualification_is_read_for_its_numbers() {
        let text = "300 calls answered; slowest 412 µs, mean 80 µs, against a deadline of 4 ms";
        assert_eq!(number_before(text, " calls"), Some(300));
        assert_eq!(number_after(text, "slowest "), Some(412));
        assert_eq!(number_after("nothing", "slowest "), None);
    }
}
