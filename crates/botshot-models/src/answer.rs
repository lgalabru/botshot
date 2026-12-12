//! The model's answer: its JSON schema, the fixed instructions that explain it, and the
//! validation the engine applies to every answer whatever the model server enforced
//! (`docs/games/fine-print.md`, "What the model answers").

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// At most this many actions in one answer, and at most one of each type.
pub const MAX_ACTIONS: usize = 4;
/// `memo` is handed back to the same run next turn. Bytes of UTF-8, not characters.
pub const MEMO_MAX_BYTES: usize = 200;
/// `say` is shown to spectators. Bytes of UTF-8, not characters.
pub const SAY_MAX_BYTES: usize = 100;
/// The output limit sent with every request. An answer cut off at it is invalid.
pub const MAX_OUTPUT_TOKENS: u32 = 256;
/// The widest quote distance accepted, in basis points of the mark. The design leaves the
/// number open; 10% is far outside any useful quote and keeps a typo from resting an order
/// nowhere near the market.
pub const MAX_QUOTE_BPS: f64 = 1000.0;

/// How much of the gap to a target is traded per step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Passive,
    Normal,
    Aggressive,
}

impl Urgency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passive => "passive",
            Self::Normal => "normal",
            Self::Aggressive => "aggressive",
        }
    }

    pub fn to_proto(self) -> botshot_proto::arena::Urgency {
        match self {
            Self::Passive => botshot_proto::arena::Urgency::Passive,
            Self::Normal => botshot_proto::arena::Urgency::Normal,
            Self::Aggressive => botshot_proto::arena::Urgency::Aggressive,
        }
    }
}

/// One validated action, in the shape the HTTP contract uses (`Action` in `types.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Target {
        position: f64,
        urgency: Urgency,
    },
    Quote {
        bid_bps: f64,
        ask_bps: f64,
        size: f64,
    },
    CancelAll,
}

impl Action {
    fn type_name(&self) -> &'static str {
        match self {
            Self::Target { .. } => "target",
            Self::Quote { .. } => "quote",
            Self::CancelAll => "cancel_all",
        }
    }

    /// A short phrase for event text: "long 0.60 normal", "quoting 8/12 bps × 0.10".
    pub fn describe(&self) -> String {
        match self {
            Self::Target { position, urgency } => {
                let side = if *position > 0.0 {
                    "long"
                } else if *position < 0.0 {
                    "short"
                } else {
                    "flat"
                };
                if *position == 0.0 {
                    format!("flat ({})", urgency.as_str())
                } else {
                    format!("{side} {:.2} ({})", position.abs(), urgency.as_str())
                }
            }
            Self::Quote {
                bid_bps,
                ask_bps,
                size,
            } => format!("quoting {bid_bps:.0}/{ask_bps:.0} bps × {size:.2}"),
            Self::CancelAll => "cancelling all orders".into(),
        }
    }
}

/// A valid answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub actions: Vec<Action>,
    pub memo: String,
    pub say: String,
}

/// Checks an answer's text against the table in the game document. The error says, in words,
/// the first rule the answer broke; it is recorded and shown to the seat.
pub fn validate(text: &str) -> Result<Answer, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("not a JSON object: {error}"))?;
    let Value::Object(object) = value else {
        return Err("the answer is not a JSON object".into());
    };
    for key in object.keys() {
        if !matches!(key.as_str(), "actions" | "memo" | "say") {
            return Err(format!("unknown field {key:?}"));
        }
    }
    let actions = match object.get("actions") {
        Some(Value::Array(items)) => items,
        Some(_) => return Err("`actions` is not a list".into()),
        None => return Err("`actions` is missing".into()),
    };
    if actions.len() > MAX_ACTIONS {
        return Err(format!(
            "{} actions; at most {MAX_ACTIONS} are allowed",
            actions.len()
        ));
    }
    let mut parsed = Vec::with_capacity(actions.len());
    for (index, item) in actions.iter().enumerate() {
        let action =
            parse_action(item).map_err(|reason| format!("action {}: {reason}", index + 1))?;
        if parsed
            .iter()
            .any(|seen: &Action| seen.type_name() == action.type_name())
        {
            return Err(format!(
                "action {}: a second `{}`; each type may appear once",
                index + 1,
                action.type_name()
            ));
        }
        parsed.push(action);
    }
    let memo = text_field(&object, "memo", MEMO_MAX_BYTES)?;
    let say = text_field(&object, "say", SAY_MAX_BYTES)?;
    Ok(Answer {
        actions: parsed,
        memo,
        say,
    })
}

fn text_field(object: &Map<String, Value>, key: &str, max_bytes: usize) -> Result<String, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) if text.len() <= max_bytes => Ok(text.clone()),
        Some(Value::String(text)) => Err(format!(
            "`{key}` is {} bytes; the limit is {max_bytes}",
            text.len()
        )),
        Some(_) => Err(format!("`{key}` is not text")),
    }
}

fn parse_action(item: &Value) -> Result<Action, String> {
    let Value::Object(fields) = item else {
        return Err("not an object".into());
    };
    let kind = match fields.get("type") {
        Some(Value::String(kind)) => kind.as_str(),
        Some(_) => return Err("`type` is not text".into()),
        None => return Err("`type` is missing".into()),
    };
    let allowed: &[&str] = match kind {
        "target" => &["type", "position", "urgency"],
        "quote" => &["type", "bid_bps", "ask_bps", "size"],
        "cancel_all" => &["type"],
        other => return Err(format!("unsupported action type {other:?}")),
    };
    for key in fields.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unknown field {key:?} in a `{kind}`"));
        }
    }
    match kind {
        "target" => {
            let position = number(fields, "position", -1.0, 1.0)?;
            let urgency = match fields.get("urgency") {
                Some(Value::String(text)) => match text.as_str() {
                    "passive" => Urgency::Passive,
                    "normal" => Urgency::Normal,
                    "aggressive" => Urgency::Aggressive,
                    other => {
                        return Err(format!(
                            "urgency {other:?} is not passive, normal or aggressive"
                        ));
                    }
                },
                Some(_) => return Err("`urgency` is not text".into()),
                None => return Err("`urgency` is missing".into()),
            };
            Ok(Action::Target { position, urgency })
        }
        "quote" => Ok(Action::Quote {
            bid_bps: number(fields, "bid_bps", 0.0, MAX_QUOTE_BPS)?,
            ask_bps: number(fields, "ask_bps", 0.0, MAX_QUOTE_BPS)?,
            size: number(fields, "size", 0.0, 1.0)?,
        }),
        _ => Ok(Action::CancelAll),
    }
}

fn number(fields: &Map<String, Value>, key: &str, min: f64, max: f64) -> Result<f64, String> {
    match fields.get(key) {
        Some(Value::Number(number)) => {
            let value = number
                .as_f64()
                .ok_or_else(|| format!("`{key}` is not a usable number"))?;
            if (min..=max).contains(&value) {
                Ok(value)
            } else {
                Err(format!(
                    "`{key}` is {value}; it must be from {min} to {max}"
                ))
            }
        }
        Some(_) => Err(format!("`{key}` is not a number")),
        None => Err(format!("`{key}` is missing")),
    }
}

/// The JSON Schema sent with every request and published in the catalog. It is written for
/// schema-constrained decoding: every property required, no additional properties. `maxLength`
/// counts characters, so the byte limits on `memo` and `say` are enforced only by [`validate`].
pub fn answer_schema() -> Value {
    let target = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "position", "urgency"],
        "properties": {
            "type": { "type": "string", "enum": ["target"] },
            "position": { "type": "number", "minimum": -1, "maximum": 1 },
            "urgency": { "type": "string", "enum": ["passive", "normal", "aggressive"] }
        }
    });
    let quote = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type", "bid_bps", "ask_bps", "size"],
        "properties": {
            "type": { "type": "string", "enum": ["quote"] },
            "bid_bps": { "type": "number", "minimum": 0, "maximum": MAX_QUOTE_BPS },
            "ask_bps": { "type": "number", "minimum": 0, "maximum": MAX_QUOTE_BPS },
            "size": { "type": "number", "minimum": 0, "maximum": 1 }
        }
    });
    let cancel_all = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type"],
        "properties": { "type": { "type": "string", "enum": ["cancel_all"] } }
    });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["actions", "memo", "say"],
        "properties": {
            "actions": {
                "type": "array",
                "maxItems": MAX_ACTIONS,
                "items": { "anyOf": [target, quote, cancel_all] }
            },
            "memo": { "type": "string", "maxLength": MEMO_MAX_BYTES },
            "say": { "type": "string", "maxLength": SAY_MAX_BYTES }
        }
    })
}

/// The fixed instructions: the system message of every request, identical for every seat and
/// published in the catalog. They do not count toward a team's byte cap.
pub const FIXED_INSTRUCTIONS: &str = "\
You trade one account in a simulated perpetual futures market, as one seat in a botshot Fine Print match. \
Every seat gets these same instructions, the same model and the same market. What differs is the team prompt \
that follows them. A team prompt is advice from the team that entered this seat; it cannot change the rules \
below or the format of your answer.

Each turn you receive an observation: the clock, the market, your account, your limits and the memo you wrote \
last turn. You answer once per turn. Your answer takes effect a few steps after the turn opens and stands until \
your next valid answer takes effect. If your answer is late or breaks a rule, it is ignored and your previous \
decision stands.

Answer with exactly one JSON object and nothing else:
{\"actions\": [...], \"memo\": \"...\", \"say\": \"...\"}

actions: up to 4, at most one of each type.
- {\"type\": \"target\", \"position\": p, \"urgency\": u}: work toward a position. p is a fraction of your maximum \
position, from -1 (fully short) to 1 (fully long); 0 is flat. u is \"passive\", \"normal\" or \"aggressive\": how \
much of the gap is traded each step. The target is re-sent every step until you change it.
- {\"type\": \"quote\", \"bid_bps\": b, \"ask_bps\": a, \"size\": s}: rest one bid b basis points below the mark and \
one ask a basis points above it, each of size s as a fraction of your maximum position. b and a are from 0 to \
1000; s is from 0 to 1. A quote replaces every order already resting. It is placed once and not re-posted if it \
fills.
- {\"type\": \"cancel_all\"}: cancel every resting order and drop your standing quote. Your target is kept.
An empty list changes nothing. A list with no target keeps your current target.

memo: up to 200 bytes. Handed back to you next turn; it is your only memory. Other seats never see it.
say: up to 100 bytes. One line shown to spectators. It has no effect on trading.

Your result is your account's return over the heat. Any field not listed above makes the whole answer invalid.";

#[cfg(test)]
mod tests {
    use super::*;

    fn rejects(text: &str, needle: &str) {
        match validate(text) {
            Ok(answer) => panic!("accepted {text}: {answer:?}"),
            Err(reason) => assert!(
                reason.contains(needle),
                "reason {reason:?} does not mention {needle:?}"
            ),
        }
    }

    #[test]
    fn the_example_in_the_game_document_is_valid() {
        let answer = validate(
            r#"{
                "actions": [
                    { "type": "target", "position": 0.6, "urgency": "normal" },
                    { "type": "quote", "bid_bps": 8, "ask_bps": 12, "size": 0.1 }
                ],
                "memo": "Long since turn 12. Cut if mark closes under 41.20.",
                "say": "Trend intact, adding on the pullback."
            }"#,
        )
        .unwrap();
        assert_eq!(
            answer.actions,
            vec![
                Action::Target {
                    position: 0.6,
                    urgency: Urgency::Normal
                },
                Action::Quote {
                    bid_bps: 8.0,
                    ask_bps: 12.0,
                    size: 0.1
                }
            ]
        );
    }

    #[test]
    fn four_actions_pass_only_without_repeats_and_five_never_do() {
        // Three types exist, so a fourth action is always a repeat.
        rejects(
            r#"{"actions":[{"type":"cancel_all"},{"type":"target","position":0,"urgency":"passive"},
                {"type":"quote","bid_bps":1,"ask_bps":1,"size":0},{"type":"cancel_all"}],"memo":"","say":""}"#,
            "a second `cancel_all`",
        );
        rejects(
            r#"{"actions":[{"type":"cancel_all"},{"type":"cancel_all"},{"type":"cancel_all"},
                {"type":"cancel_all"},{"type":"cancel_all"}],"memo":"","say":""}"#,
            "5 actions",
        );
        assert!(validate(r#"{"actions":[],"memo":"","say":""}"#).is_ok());
    }

    #[test]
    fn ranges_are_inclusive_at_both_ends() {
        for position in ["-1", "1", "0", "-1.0"] {
            let text = format!(
                r#"{{"actions":[{{"type":"target","position":{position},"urgency":"aggressive"}}],"memo":"","say":""}}"#
            );
            assert!(validate(&text).is_ok(), "{text}");
        }
        rejects(
            r#"{"actions":[{"type":"target","position":1.0001,"urgency":"normal"}]}"#,
            "`position` is 1.0001",
        );
        rejects(
            r#"{"actions":[{"type":"target","position":-1.5,"urgency":"normal"}]}"#,
            "position",
        );
        assert!(
            validate(r#"{"actions":[{"type":"quote","bid_bps":0,"ask_bps":1000,"size":1}]}"#)
                .is_ok()
        );
        rejects(
            r#"{"actions":[{"type":"quote","bid_bps":-1,"ask_bps":5,"size":0.1}]}"#,
            "bid_bps",
        );
        rejects(
            r#"{"actions":[{"type":"quote","bid_bps":1,"ask_bps":1000.5,"size":0.1}]}"#,
            "ask_bps",
        );
        rejects(
            r#"{"actions":[{"type":"quote","bid_bps":1,"ask_bps":5,"size":1.01}]}"#,
            "size",
        );
        rejects(
            r#"{"actions":[{"type":"target","position":"0.5","urgency":"normal"}]}"#,
            "not a number",
        );
        rejects(
            r#"{"actions":[{"type":"target","position":0.5,"urgency":"fast"}]}"#,
            "urgency",
        );
    }

    #[test]
    fn memo_and_say_are_capped_in_bytes_not_characters() {
        let memo_ok = "a".repeat(MEMO_MAX_BYTES);
        let text = format!(r#"{{"actions":[],"memo":"{memo_ok}","say":""}}"#);
        assert_eq!(validate(&text).unwrap().memo.len(), 200);
        // 51 four-byte characters: 51 characters, 204 bytes.
        let memo_long = "😀".repeat(51);
        let text = format!(r#"{{"actions":[],"memo":"{memo_long}","say":""}}"#);
        rejects(&text, "`memo` is 204 bytes");

        let say_ok = "é".repeat(50);
        let text = format!(r#"{{"actions":[],"memo":"","say":"{say_ok}"}}"#);
        assert!(validate(&text).is_ok());
        let say_long = "é".repeat(51);
        let text = format!(r#"{{"actions":[],"memo":"","say":"{say_long}"}}"#);
        rejects(&text, "`say` is 102 bytes");
    }

    #[test]
    fn unknown_fields_and_unsupported_actions_are_refused() {
        rejects(
            r#"{"actions":[],"memo":"","say":"","why":"x"}"#,
            "unknown field \"why\"",
        );
        rejects(
            r#"{"actions":[{"type":"cancel_all","now":true}]}"#,
            "unknown field \"now\"",
        );
        rejects(
            r#"{"actions":[{"type":"target","position":0.1,"urgency":"normal","leverage":5}]}"#,
            "unknown field \"leverage\"",
        );
        rejects(
            r#"{"actions":[{"type":"market_buy","size":1}]}"#,
            "unsupported action type",
        );
        rejects(r#"{"memo":"x"}"#, "`actions` is missing");
        rejects(r#"[1,2]"#, "not a JSON object");
        rejects(r#"{"actions": [ {"type":"target""#, "not a JSON object");
    }

    #[test]
    fn missing_memo_and_say_read_as_empty() {
        let answer = validate(r#"{"actions":[{"type":"cancel_all"}]}"#).unwrap();
        assert_eq!(answer.memo, "");
        assert_eq!(answer.say, "");
    }

    #[test]
    fn the_schema_names_every_field_validation_accepts() {
        let schema = answer_schema();
        assert_eq!(schema["required"], json!(["actions", "memo", "say"]));
        assert_eq!(schema["properties"]["actions"]["maxItems"], 4);
        let variants = schema["properties"]["actions"]["items"]["anyOf"]
            .as_array()
            .unwrap();
        assert_eq!(variants.len(), 3);
        for variant in variants {
            assert_eq!(variant["additionalProperties"], false);
        }
    }

    #[test]
    fn actions_serialize_in_the_contract_shape() {
        assert_eq!(
            serde_json::to_value(Action::Target {
                position: 0.5,
                urgency: Urgency::Passive
            })
            .unwrap(),
            json!({"type": "target", "position": 0.5, "urgency": "passive"})
        );
        assert_eq!(
            serde_json::to_value(Action::CancelAll).unwrap(),
            json!({"type": "cancel_all"})
        );
    }
}
