//! The test model's answers, and a gateway with only the test model: no network, no keys.
//!
//! [`test_answer`] is the one place the test model decides what to say. The kit's
//! [`OfflineModels`] answers with it at once, so a game can be tested with no server; the real
//! gateway in `botshot-models` answers `test` calls with it too, after a seeded pause. A call
//! answers with its `offline` function when it has one, otherwise with random JSON that satisfies
//! its schema, otherwise with a short free text. Both are seeded by the call's `seed`, and every
//! answer is held to the same schema rules ([`schema::check_schema`], [`schema::validate`]) that
//! a real model's answer is.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::models::{
    CallResult, CallSpec, CallStatus, ModelOption, Models, Pending, Role, TEST_MODEL, Usage,
};
use crate::rng::Rng;
use crate::schema;

/// A rule a test can put ahead of the usual answers: `Some` answers the call with that JSON.
pub type Override = Arc<dyn Fn(&CallSpec) -> Option<Value> + Send + Sync>;

/// The test model's answer to `spec`, as if it arrived at once. The caller sets the latency.
pub fn test_answer(spec: &CallSpec) -> CallResult {
    answer_with(spec, None)
}

/// [`test_answer`], with `forced` in place of what the test model would have said.
fn answer_with(spec: &CallSpec, forced: Option<Value>) -> CallResult {
    let mut messages = Vec::with_capacity(spec.messages.len() + 1);
    if !spec.system.is_empty() {
        messages.push(json!({"role": "system", "content": spec.system}));
    }
    for message in &spec.messages {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        messages.push(json!({"role": role, "content": message.content}));
    }
    let request = json!({
        "model": TEST_MODEL,
        "messages": messages,
        "schema_name": spec.schema_name,
        "schema": spec.schema,
        "seed": spec.seed,
        "max_tokens": spec.max_tokens,
        "offline": spec.offline.is_some(),
    })
    .to_string();
    let done = |status, text: String, json: Option<Value>, error: Option<String>| {
        let response = if status == CallStatus::Failed {
            String::new()
        } else {
            json!({"model": TEST_MODEL, "content": text}).to_string()
        };
        CallResult {
            status,
            // Rough counts, so usage totals in a test run are not all zero.
            usage: Usage {
                prompt_tokens: (request.len() / 4) as u64,
                completion_tokens: (text.len() / 4) as u64,
                reasoning_tokens: 0,
                cost_usd: Some(0.0),
            },
            text,
            json,
            error,
            latency_ms: 0,
            model: spec.model.clone(),
            tag: spec.tag.clone(),
            request: request.clone(),
            response,
        }
    };
    let Some(schema) = &spec.schema else {
        let text = match forced.or_else(|| spec.offline.as_ref().map(|offline| offline(spec.seed)))
        {
            Some(Value::String(text)) => text,
            Some(other) => other.to_string(),
            None => {
                let mut rng = Rng::new(spec.seed, "test model");
                let words = schema::generate(&json!({"type": "string", "maxLength": 60}), &mut rng);
                format!("Test model: {}.", words.as_str().unwrap_or(""))
            }
        };
        return done(CallStatus::Ok, text, None, None);
    };
    // The same refusal a real call gets, so a game cannot pass offline with a schema the
    // gateway would refuse.
    if let Err(problem) = schema::check_schema(schema) {
        return done(
            CallStatus::Failed,
            String::new(),
            None,
            Some(format!("the game's schema cannot be checked: {problem}")),
        );
    }
    let value = forced
        .or_else(|| spec.offline.as_ref().map(|offline| offline(spec.seed)))
        .unwrap_or_else(|| schema::generate(schema, &mut Rng::new(spec.seed, "test model")));
    let text = value.to_string();
    match schema::validate(schema, &value) {
        Ok(()) => done(CallStatus::Ok, text, Some(value), None),
        Err(problem) => done(
            CallStatus::Invalid,
            text,
            None,
            Some(format!(
                "the test model's answer does not satisfy the schema: {problem}"
            )),
        ),
    }
}

#[derive(Clone, Default)]
pub struct OfflineModels {
    answer: Option<Override>,
}

impl OfflineModels {
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers calls `rule` returns `Some` for with that JSON, whatever the schema says, so a
    /// test can check how a game handles an answer it did not expect.
    pub fn with_answers(rule: impl Fn(&CallSpec) -> Option<Value> + Send + Sync + 'static) -> Self {
        Self {
            answer: Some(Arc::new(rule)),
        }
    }

    fn answer(&self, spec: &CallSpec) -> CallResult {
        if spec.model != TEST_MODEL {
            let mut result = answer_with(spec, Some(Value::Null));
            result.status = CallStatus::Failed;
            result.text.clear();
            result.json = None;
            result.response.clear();
            result.error = Some(format!(
                "model {:?} is not on this server's menu; only {TEST_MODEL:?} is",
                spec.model
            ));
            return result;
        }
        answer_with(spec, self.answer.as_ref().and_then(|rule| rule(spec)))
    }
}

impl Models for OfflineModels {
    fn menu(&self) -> Vec<ModelOption> {
        vec![test_option()]
    }

    fn default_model(&self) -> String {
        TEST_MODEL.into()
    }

    fn start(&self, spec: CallSpec) -> Pending {
        Pending::ready(self.answer(&spec))
    }
}

/// The test model as the menu lists it.
pub fn test_option() -> ModelOption {
    ModelOption {
        id: TEST_MODEL.into(),
        label: "Test model (no network, seeded answers)".into(),
        provider_model: None,
        available: true,
        note: None,
        input_price: Some(0.0),
        output_price: Some(0.0),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::models::CallTag;

    fn spec(offline: bool) -> CallSpec {
        CallSpec {
            model: TEST_MODEL.into(),
            system: "s".into(),
            messages: Vec::new(),
            schema: Some(
                json!({"type": "object", "additionalProperties": false, "required": ["n"], "properties": {"n": {"type": "integer", "minimum": 0, "maximum": 9}}}),
            ),
            schema_name: "n".into(),
            max_tokens: 10,
            temperature: 0.0,
            seed: 3,
            deadline: Duration::from_secs(1),
            offline: offline
                .then(|| Arc::new(|seed: u64| json!({"n": seed})) as crate::models::Offline),
            tag: CallTag::default(),
        }
    }

    #[test]
    fn the_offline_answer_wins_and_random_answers_fit_the_schema() {
        let models = OfflineModels::new();
        let mut pending = models.start(spec(true));
        let result = pending.try_take().unwrap();
        assert_eq!(result.status, CallStatus::Ok);
        assert_eq!(result.json, Some(json!({"n": 3})));
        let result = models.start(spec(false)).try_take().unwrap();
        assert_eq!(result.status, CallStatus::Ok);
        assert!(result.json.unwrap()["n"].as_u64().unwrap() <= 9);
    }

    #[test]
    fn an_answer_off_the_schema_is_invalid_and_other_models_fail() {
        let models = OfflineModels::with_answers(|_| Some(json!({"n": 99})));
        let result = models.start(spec(false)).try_take().unwrap();
        assert_eq!(result.status, CallStatus::Invalid);
        let mut other = spec(false);
        other.model = "large".into();
        assert_eq!(
            OfflineModels::new().start(other).try_take().unwrap().status,
            CallStatus::Failed
        );
    }

    #[test]
    fn a_schema_the_gateway_refuses_is_refused_offline_too() {
        let mut call = spec(true);
        call.schema = Some(json!({"type": "string", "pattern": "^a"}));
        let result = OfflineModels::new().start(call).try_take().unwrap();
        assert_eq!(result.status, CallStatus::Failed);
        assert!(result.error.unwrap().contains("pattern"));
    }

    #[test]
    fn free_text_comes_from_the_offline_answer_or_the_seed() {
        let mut call = spec(false);
        call.schema = None;
        let first = test_answer(&call);
        assert_eq!(first.status, CallStatus::Ok);
        assert!(first.text.starts_with("Test model: "), "{}", first.text);
        assert_eq!(first.text, test_answer(&call).text);
        call.offline = Some(Arc::new(|_| json!("house line")));
        assert_eq!(test_answer(&call).text, "house line");
    }
}
