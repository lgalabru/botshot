//! The test model: random valid answers that ignore the prompt.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::answer::{MAX_QUOTE_BPS, SAY_MAX_BYTES};
use crate::{CallFuture, CallOutcome, CallStatus, ModelKind, PromptModel, PromptRequest};

/// Answers every turn at random, seeded by match, seat, heat, run and turn, so the same match
/// replays the same answers. It reads neither the prompt nor the observation: its results say
/// nothing about any prompt.
#[derive(Debug, Clone, Default)]
pub struct TestModel;

impl PromptModel for TestModel {
    fn kind(&self) -> ModelKind {
        ModelKind::Test
    }

    fn describe(&self) -> Value {
        json!({
            "model": "test",
            "note": "a stand-in that ignores the prompt and gives random valid answers",
        })
    }

    fn call(&self, request: PromptRequest) -> CallFuture {
        let outcome = answer(&request);
        Box::pin(async move { outcome })
    }
}

fn answer(request: &PromptRequest) -> CallOutcome {
    let mut rng = SplitMix::seeded(&format!(
        "{}|{}|{}|{}|{}",
        request.match_id, request.seat_id, request.stage, request.run, request.turn
    ));
    let position = (rng.unit() * 40.0).round() / 20.0 - 1.0;
    let urgency = ["passive", "normal", "aggressive"][rng.below(3)];
    let mut actions = vec![json!({"type": "target", "position": position, "urgency": urgency})];
    if rng.unit() < 0.3 {
        let bid = 5.0 + (rng.unit() * 35.0).round();
        let ask = 5.0 + (rng.unit() * 35.0).round();
        let size = 0.05 + (rng.unit() * 15.0).round() / 100.0;
        actions.push(json!({
            "type": "quote",
            "bid_bps": bid.min(MAX_QUOTE_BPS),
            "ask_bps": ask.min(MAX_QUOTE_BPS),
            "size": size,
        }));
    } else if rng.unit() < 0.1 {
        actions.push(json!({"type": "cancel_all"}));
    }
    let side = if position > 0.0 {
        "long"
    } else if position < 0.0 {
        "short"
    } else {
        "flat"
    };
    let mut say = format!("Test model, random answer: {side} {:.2}", position.abs());
    say.truncate(SAY_MAX_BYTES);
    let content = json!({
        "actions": actions,
        "memo": format!("test model, turn {}", request.turn),
        "say": say,
    })
    .to_string();
    let request_text = json!({
        "model": "test",
        "match": request.match_id,
        "seat": request.seat_id,
        "stage": request.stage,
        "run": request.run,
        "turn": request.turn,
    })
    .to_string();
    CallOutcome {
        model: ModelKind::Test,
        status: CallStatus::Answered,
        http_status: None,
        request: request_text,
        response: Some(crate::ResponseBytes::Text(content.clone())),
        content: Some(content),
        usage: None,
        latency_ms: 0,
        detail: None,
    }
}

/// A small deterministic generator. Not for anything secret.
struct SplitMix(u64);

impl SplitMix {
    fn seeded(key: &str) -> Self {
        let digest = Sha256::digest(key.as_bytes());
        let mut seed = [0u8; 8];
        seed.copy_from_slice(&digest[..8]);
        Self(u64::from_le_bytes(seed))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::answer::validate;

    fn request(turn: u32) -> PromptRequest {
        PromptRequest {
            match_id: "m1".into(),
            seat_id: "s1".into(),
            stage: 0,
            run: 1,
            turn,
            prompt: "anything".into(),
            observation: "anything".into(),
            deadline: Duration::from_millis(10),
        }
    }

    #[test]
    fn every_answer_is_valid_and_the_same_turn_repeats() {
        for turn in 1..500 {
            let outcome = answer(&request(turn));
            assert_eq!(outcome.status, CallStatus::Answered);
            let content = outcome.content.unwrap();
            validate(&content).unwrap_or_else(|reason| panic!("{content}: {reason}"));
            assert_eq!(answer(&request(turn)).content.unwrap(), content);
        }
    }

    #[test]
    fn the_prompt_makes_no_difference_but_the_seat_does() {
        let mut other_prompt = request(7);
        other_prompt.prompt = "something else entirely".into();
        assert_eq!(answer(&request(7)).content, answer(&other_prompt).content);
        let mut other_seat = request(7);
        other_seat.seat_id = "s2".into();
        let differs = (1..20).any(|turn| {
            let mut a = request(turn);
            let mut b = other_seat.clone();
            a.turn = turn;
            b.turn = turn;
            answer(&a).content != answer(&b).content
        });
        assert!(differs);
    }

    #[test]
    fn the_answer_says_it_comes_from_the_test_model() {
        let content = answer(&request(3)).content.unwrap();
        let answer = validate(&content).unwrap();
        assert!(answer.say.starts_with("Test model"));
    }
}
