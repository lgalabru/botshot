//! The subset of JSON Schema that games use for answers: checking a schema, validating a value
//! against it, and generating a random value that satisfies it (for the test model).
//!
//! This is the one implementation: the gateway in `botshot-models` and the kit's offline test
//! model both use it, so a game tested offline is held to exactly the rules a real call is.
//!
//! The endpoint may or may not enforce a schema, so every answer is validated here again. Only a
//! small, well-understood subset is accepted: a schema using anything else is refused when the
//! call is made, rather than half-checked.

use serde_json::{Map, Number, Value, json};

use crate::rng::Rng;

/// Keywords that change what is valid.
const ASSERTIONS: &[&str] = &[
    "type",
    "properties",
    "required",
    "additionalProperties",
    "enum",
    "const",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "minLength",
    "maxLength",
    "items",
    "minItems",
    "maxItems",
    "anyOf",
    "oneOf",
];

/// Keywords that only describe, and are ignored when validating.
const ANNOTATIONS: &[&str] = &["description", "title", "default", "examples", "$comment"];

const TYPES: &[&str] = &[
    "object", "array", "string", "integer", "number", "boolean", "null",
];

/// Checks that a schema uses only the supported subset. The error names the place and keyword.
pub fn check_schema(schema: &Value) -> Result<(), String> {
    check_at(schema, "#")
}

fn check_at(schema: &Value, path: &str) -> Result<(), String> {
    let object = match schema {
        Value::Bool(true) => return Ok(()),
        Value::Object(object) => object,
        _ => return Err(format!("{path}: a schema must be an object")),
    };
    for (key, value) in object {
        let key = key.as_str();
        if ANNOTATIONS.contains(&key) {
            continue;
        }
        if !ASSERTIONS.contains(&key) {
            return Err(format!(
                "{path}: the keyword {key:?} is not supported by the gateway's validator"
            ));
        }
        match key {
            "type" => {
                let names: Vec<&Value> = match value {
                    Value::Array(names) if !names.is_empty() => names.iter().collect(),
                    Value::String(_) => vec![value],
                    _ => return Err(format!("{path}/type: a name or a non-empty list of names")),
                };
                for name in names {
                    if !name.as_str().is_some_and(|name| TYPES.contains(&name)) {
                        return Err(format!("{path}/type: unknown type {name}"));
                    }
                }
            }
            "properties" => {
                let Value::Object(properties) = value else {
                    return Err(format!("{path}/properties: must be an object"));
                };
                for (name, sub) in properties {
                    check_at(sub, &format!("{path}/properties/{name}"))?;
                }
            }
            "required" => {
                if !value
                    .as_array()
                    .is_some_and(|names| names.iter().all(Value::is_string))
                {
                    return Err(format!("{path}/required: must be a list of names"));
                }
            }
            "additionalProperties" => {
                if !value.is_boolean() {
                    return Err(format!(
                        "{path}/additionalProperties: only true or false is supported"
                    ));
                }
            }
            "enum" => {
                if !value.as_array().is_some_and(|values| !values.is_empty()) {
                    return Err(format!("{path}/enum: must be a non-empty list"));
                }
            }
            "const" => {}
            "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
                if !value.is_number() {
                    return Err(format!("{path}/{key}: must be a number"));
                }
            }
            "minLength" | "maxLength" | "minItems" | "maxItems" => {
                if !value.is_u64() {
                    return Err(format!("{path}/{key}: must be a non-negative integer"));
                }
            }
            "items" => check_at(value, &format!("{path}/items"))?,
            "anyOf" | "oneOf" => {
                let Some(alternatives) = value.as_array().filter(|list| !list.is_empty()) else {
                    return Err(format!("{path}/{key}: must be a non-empty list of schemas"));
                };
                for (index, sub) in alternatives.iter().enumerate() {
                    check_at(sub, &format!("{path}/{key}/{index}"))?;
                }
            }
            _ => unreachable!("every assertion keyword is handled"),
        }
    }
    Ok(())
}

/// Validates `value` against a schema that passed [`check_schema`]. The error says where and why.
pub fn validate(schema: &Value, value: &Value) -> Result<(), String> {
    validate_at(schema, value, "$")
}

fn type_matches(name: &str, value: &Value) -> bool {
    match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => is_integer(value),
        _ => false,
    }
}

fn is_integer(value: &Value) -> bool {
    match value {
        Value::Number(number) => {
            number.is_i64() || number.is_u64() || number.as_f64().is_some_and(|x| x.fract() == 0.0)
        }
        _ => false,
    }
}

fn type_names(schema: &Map<String, Value>) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn short(value: &Value) -> String {
    let mut text = value.to_string();
    if text.len() > 60 {
        let mut cut = 57;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("...");
    }
    text
}

fn validate_at(schema: &Value, value: &Value, path: &str) -> Result<(), String> {
    let schema = match schema {
        Value::Object(object) => object,
        Value::Bool(true) => return Ok(()),
        _ => return Err(format!("{path}: the schema is not supported")),
    };
    let types = type_names(schema);
    if !types.is_empty() && !types.iter().any(|name| type_matches(name, value)) {
        return Err(format!(
            "{path}: expected {}, found {}",
            types.join(" or "),
            short(value)
        ));
    }
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
        && !allowed.iter().any(|candidate| json_equal(candidate, value))
    {
        return Err(format!(
            "{path}: {} is not one of the allowed values",
            short(value)
        ));
    }
    if let Some(expected) = schema.get("const")
        && !json_equal(expected, value)
    {
        return Err(format!("{path}: must be {}", short(expected)));
    }
    if let Some(x) = value.as_f64() {
        let bound = |key: &str| schema.get(key).and_then(Value::as_f64);
        if let Some(min) = bound("minimum")
            && x < min
        {
            return Err(format!("{path}: {x} is below the minimum {min}"));
        }
        if let Some(max) = bound("maximum")
            && x > max
        {
            return Err(format!("{path}: {x} is above the maximum {max}"));
        }
        if let Some(min) = bound("exclusiveMinimum")
            && x <= min
        {
            return Err(format!("{path}: {x} must be above {min}"));
        }
        if let Some(max) = bound("exclusiveMaximum")
            && x >= max
        {
            return Err(format!("{path}: {x} must be below {max}"));
        }
    }
    if let Some(text) = value.as_str() {
        // Lengths count characters, as JSON Schema does.
        let length = text.chars().count() as u64;
        if let Some(min) = schema.get("minLength").and_then(Value::as_u64)
            && length < min
        {
            return Err(format!("{path}: shorter than {min} characters"));
        }
        if let Some(max) = schema.get("maxLength").and_then(Value::as_u64)
            && length > max
        {
            return Err(format!("{path}: longer than {max} characters"));
        }
    }
    if let Some(items) = value.as_array() {
        let count = items.len() as u64;
        if let Some(min) = schema.get("minItems").and_then(Value::as_u64)
            && count < min
        {
            return Err(format!("{path}: fewer than {min} items"));
        }
        if let Some(max) = schema.get("maxItems").and_then(Value::as_u64)
            && count > max
        {
            return Err(format!("{path}: more than {max} items"));
        }
        if let Some(item_schema) = schema.get("items") {
            for (index, item) in items.iter().enumerate() {
                validate_at(item_schema, item, &format!("{path}[{index}]"))?;
            }
        }
    }
    if let Some(object) = value.as_object() {
        let properties = schema.get("properties").and_then(Value::as_object);
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for name in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(name) {
                    return Err(format!("{path}: missing the required field {name:?}"));
                }
            }
        }
        for (name, field) in object {
            match properties.and_then(|properties| properties.get(name)) {
                Some(sub) => validate_at(sub, field, &format!("{path}.{name}"))?,
                None => {
                    if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
                        return Err(format!("{path}: unexpected field {name:?}"));
                    }
                }
            }
        }
    }
    if let Some(alternatives) = schema.get("anyOf").and_then(Value::as_array)
        && !alternatives
            .iter()
            .any(|sub| validate_at(sub, value, path).is_ok())
    {
        return Err(format!("{path}: matches none of the alternatives"));
    }
    if let Some(alternatives) = schema.get("oneOf").and_then(Value::as_array) {
        let matching = alternatives
            .iter()
            .filter(|sub| validate_at(sub, value, path).is_ok())
            .count();
        if matching != 1 {
            return Err(format!(
                "{path}: must match exactly one alternative, matches {matching}"
            ));
        }
    }
    Ok(())
}

/// Uniform in `0..n` as an index; `n` must be positive.
fn below(rng: &mut Rng, n: usize) -> usize {
    rng.below(n as u64) as usize
}

/// JSON equality with numbers compared by value, so that `1` and `1.0` are the same.
fn json_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| json_equal(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(key, x)| y.get(key).is_some_and(|y| json_equal(x, y)))
        }
        _ => a == b,
    }
}

/// Short readable words for generated strings, so test answers read like text on screen.
const WORDS: &[&str] = &[
    "buy", "sell", "hold", "wait", "bid", "ask", "edge", "risk", "calm", "bold", "lean", "fade",
    "trend", "range", "spike", "dip", "fair", "cheap", "rich", "fast", "slow", "steady", "watch",
    "trust", "doubt", "bluff", "fold", "raise", "call", "deal", "offer", "price", "size", "small",
    "large", "early", "late", "now", "later", "maybe", "sure", "safe", "sharp", "quiet", "loud",
];

/// How many times generation retries an alternative before giving up on it.
const ATTEMPTS: usize = 8;

/// A random value that satisfies a schema that passed [`check_schema`]. Deterministic for a
/// given generator state. Falls back to the best effort when the schema cannot be satisfied (an
/// impossible range, say); the caller validates the result anyway.
pub fn generate(schema: &Value, rng: &mut Rng) -> Value {
    generate_depth(schema, rng, 0)
}

fn generate_depth(schema: &Value, rng: &mut Rng, depth: usize) -> Value {
    let Value::Object(object) = schema else {
        return Value::String(words(rng, 1, 3, None));
    };
    if let Some(value) = object.get("const") {
        return value.clone();
    }
    if let Some(Value::Array(allowed)) = object.get("enum") {
        // Respect a type constraint alongside the enum by drawing until one fits.
        for _ in 0..ATTEMPTS {
            let candidate = &allowed[below(rng, allowed.len())];
            if validate(schema, candidate).is_ok() {
                return candidate.clone();
            }
        }
        return allowed[0].clone();
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(Value::Array(alternatives)) = object.get(key) {
            // The alternatives are tried in a random order, and a candidate is kept only if it
            // satisfies the whole schema: for oneOf that means it matches exactly one of them.
            let start = below(rng, alternatives.len());
            let mut fallback = None;
            for offset in 0..alternatives.len() {
                let alternative = &alternatives[(start + offset) % alternatives.len()];
                let merged = merge(object, alternative, key);
                for _ in 0..ATTEMPTS {
                    let candidate = generate_depth(&merged, rng, depth + 1);
                    if validate(schema, &candidate).is_ok() {
                        return candidate;
                    }
                    fallback.get_or_insert(candidate);
                }
            }
            return fallback.unwrap_or(Value::Null);
        }
    }
    let types = type_names(object);
    let kind = if types.is_empty() {
        infer_type(object)
    } else {
        types[below(rng, types.len())]
    };
    let bound = |key: &str| object.get(key).and_then(Value::as_f64);
    let count = |key: &str| object.get(key).and_then(Value::as_u64);
    match kind {
        "null" => Value::Null,
        "boolean" => Value::Bool(below(rng, 2) == 1),
        "integer" => {
            let mut low = bound("minimum").map(f64::ceil);
            let mut high = bound("maximum").map(f64::floor);
            if let Some(min) = bound("exclusiveMinimum") {
                low = Some(low.unwrap_or(f64::MIN).max(min.floor() + 1.0));
            }
            if let Some(max) = bound("exclusiveMaximum") {
                high = Some(high.unwrap_or(f64::MAX).min(max.ceil() - 1.0));
            }
            let (low, high) = range(low, high, 100.0);
            let span = (high - low).max(0.0) as u64;
            let value = low as i64 + (rng.next_u64() % (span + 1)) as i64;
            json!(value)
        }
        "number" => {
            let low = bound("minimum").or(bound("exclusiveMinimum"));
            let high = bound("maximum").or(bound("exclusiveMaximum"));
            let (low, high) = range(low, high, 100.0);
            // Two decimals read well on screen; nudged inside exclusive bounds.
            let mut x = ((low + rng.uniform() * (high - low)) * 100.0).round() / 100.0;
            x = x.clamp(low, high);
            if bound("exclusiveMinimum").is_some_and(|min| x <= min)
                || bound("exclusiveMaximum").is_some_and(|max| x >= max)
            {
                x = (low + high) / 2.0;
            }
            Number::from_f64(x).map(Value::Number).unwrap_or(json!(0))
        }
        "string" => {
            let min = count("minLength").unwrap_or(0) as usize;
            let max = count("maxLength").map(|max| max as usize);
            Value::String(text_within(rng, min, max))
        }
        "array" => {
            let min = count("minItems").unwrap_or(0);
            let default_max = if depth > 3 { min } else { min + 3 };
            let max = count("maxItems").unwrap_or(default_max).max(min);
            let length = min + rng.next_u64() % (max - min + 1);
            let items = object.get("items").cloned().unwrap_or(Value::Bool(true));
            Value::Array(
                (0..length)
                    .map(|_| generate_depth(&items, rng, depth + 1))
                    .collect(),
            )
        }
        _ => {
            let mut out = Map::new();
            let required: Vec<&str> = object
                .get("required")
                .and_then(Value::as_array)
                .map(|names| names.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if let Some(Value::Object(properties)) = object.get("properties") {
                for (name, sub) in properties {
                    if required.contains(&name.as_str()) || below(rng, 2) == 1 {
                        out.insert(name.clone(), generate_depth(sub, rng, depth + 1));
                    }
                }
            }
            Value::Object(out)
        }
    }
}

/// The schema with one alternative folded in, for generation only.
fn merge(base: &Map<String, Value>, alternative: &Value, key: &str) -> Value {
    let mut merged = base.clone();
    merged.remove(key);
    if let Value::Object(alternative) = alternative {
        for (name, value) in alternative {
            merged.insert(name.clone(), value.clone());
        }
    }
    Value::Object(merged)
}

fn infer_type(object: &Map<String, Value>) -> &'static str {
    if object.contains_key("properties") || object.contains_key("required") {
        "object"
    } else if object.contains_key("items") {
        "array"
    } else if ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"]
        .iter()
        .any(|key| object.contains_key(*key))
    {
        "number"
    } else {
        "string"
    }
}

/// A finite range from optional bounds, `width` wide where a side is open.
fn range(low: Option<f64>, high: Option<f64>, width: f64) -> (f64, f64) {
    match (low, high) {
        (Some(low), Some(high)) => (low, high.max(low)),
        (Some(low), None) => (low, low + width),
        (None, Some(high)) => (high - width, high),
        (None, None) => (0.0, width),
    }
}

/// Words joined by spaces, between `min` and `max` characters.
fn text_within(rng: &mut Rng, min: usize, max: Option<usize>) -> String {
    let max = max.unwrap_or(min.max(24) + 16);
    if max < 3 {
        // Too short for a word: letters.
        let length = min + below(rng, max - min + 1);
        return (0..length)
            .map(|_| (b'a' + below(rng, 26) as u8) as char)
            .collect();
    }
    let target = min.max(1) + below(rng, max - min.max(1) + 1).min(24);
    words(rng, target, max, Some(min))
}

/// Words until at least `target` characters, never past `max`, padded to `min` if needed.
fn words(rng: &mut Rng, target: usize, max: usize, min: Option<usize>) -> String {
    let mut text = String::new();
    while text.len() < target {
        let word = WORDS[below(rng, WORDS.len())];
        let extra = if text.is_empty() { 0 } else { 1 } + word.len();
        if text.len() + extra > max {
            break;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
    let min = min.unwrap_or(0);
    while text.len() < min {
        text.push((b'a' + below(rng, 26) as u8) as char);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded(seed: u64) -> Rng {
        Rng::new(seed, "schema")
    }

    fn order_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "side": {"type": "string", "enum": ["buy", "sell", "hold"]},
                "size": {"type": "integer", "minimum": 0, "maximum": 10},
                "price": {"type": ["number", "null"], "exclusiveMinimum": 0},
                "say": {"type": "string", "maxLength": 20},
                "tags": {"type": "array", "items": {"type": "string"}, "maxItems": 2},
                "kind": {"const": "order"},
                "target": {"anyOf": [{"type": "string", "minLength": 1}, {"type": "integer"}]}
            },
            "required": ["side", "size", "price", "say", "kind"],
            "additionalProperties": false
        })
    }

    #[test]
    fn unsupported_keywords_are_refused_up_front() {
        check_schema(&order_schema()).unwrap();
        for bad in [
            json!({"type": "string", "pattern": "^a"}),
            json!({"$ref": "#/defs/x"}),
            json!({"type": "object", "additionalProperties": {"type": "string"}}),
            json!({"type": "thing"}),
            json!({"type": "object", "properties": {"a": {"format": "email"}}}),
            json!({"anyOf": []}),
            json!("string"),
        ] {
            assert!(check_schema(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn values_are_validated_with_a_path_in_the_error() {
        let schema = order_schema();
        let good = json!({"side": "buy", "size": 3, "price": null, "say": "go", "kind": "order", "target": 4});
        validate(&schema, &good).unwrap();
        validate(
            &schema,
            &json!({"side": "buy", "size": 3.0, "price": 1.5, "say": "", "kind": "order"}),
        )
        .unwrap();
        let cases = [
            (
                json!({"side": "short", "size": 3, "price": null, "say": "", "kind": "order"}),
                "$.side",
            ),
            (
                json!({"side": "buy", "size": 11, "price": null, "say": "", "kind": "order"}),
                "maximum",
            ),
            (
                json!({"side": "buy", "size": 1.5, "price": null, "say": "", "kind": "order"}),
                "integer",
            ),
            (
                json!({"side": "buy", "size": 1, "price": 0, "say": "", "kind": "order"}),
                "above 0",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": "x".repeat(21), "kind": "order"}),
                "longer",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": "", "kind": "trade"}),
                "must be",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": ""}),
                "required",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": "", "kind": "order", "x": 1}),
                "unexpected",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": "", "kind": "order", "tags": ["a", "b", "c"]}),
                "more than 2",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": "", "kind": "order", "tags": [1]}),
                "$.tags[0]",
            ),
            (
                json!({"side": "buy", "size": 1, "price": null, "say": "", "kind": "order", "target": ""}),
                "alternatives",
            ),
        ];
        for (value, needle) in cases {
            let error = validate(&schema, &value).unwrap_err();
            assert!(error.contains(needle), "{value}: {error}");
        }
        let one_of = json!({"oneOf": [{"type": "integer"}, {"type": "number"}]});
        assert!(
            validate(&one_of, &json!(1)).is_err(),
            "an integer is also a number"
        );
        validate(&one_of, &json!(1.5)).unwrap();
    }

    #[test]
    fn generated_values_satisfy_the_schema_and_repeat_for_a_seed() {
        let schema = order_schema();
        for seed in 0..500 {
            let value = generate(&schema, &mut seeded(seed));
            validate(&schema, &value).unwrap_or_else(|error| panic!("{value}: {error}"));
            assert_eq!(value, generate(&schema, &mut seeded(seed)));
        }
    }

    #[test]
    fn a_nullable_enum_takes_null_and_its_words() {
        let schema = json!({"type": ["string", "null"], "enum": ["maker", "trend", null]});
        check_schema(&schema).unwrap();
        validate(&schema, &json!(null)).unwrap();
        validate(&schema, &json!("trend")).unwrap();
        assert!(validate(&schema, &json!("scout")).is_err());
        for seed in 0..200 {
            let value = generate(&schema, &mut seeded(seed));
            validate(&schema, &value).unwrap_or_else(|error| panic!("{value}: {error}"));
        }
    }

    #[test]
    fn generated_strings_are_words() {
        let schema = json!({"type": "string"});
        let text = generate(&schema, &mut seeded(7));
        let text = text.as_str().unwrap();
        assert!(!text.is_empty());
        assert!(text.split(' ').all(|word| WORDS.contains(&word)), "{text}");
    }

    /// A random schema from the supported subset.
    fn random_schema(rng: &mut Rng, depth: usize) -> Value {
        let pick = if depth > 2 {
            below(rng, 5)
        } else {
            below(rng, 9)
        };
        match pick {
            0 => json!({"type": "boolean"}),
            1 => {
                let low = below(rng, 50) as i64 - 25;
                json!({"type": "integer", "minimum": low, "maximum": low + below(rng, 40) as i64})
            }
            2 => {
                let low = rng.uniform() * 10.0 - 5.0;
                json!({"type": "number", "exclusiveMinimum": low, "maximum": low + 0.5 + rng.uniform() * 10.0})
            }
            3 => {
                let min = below(rng, 6);
                json!({"type": "string", "minLength": min, "maxLength": min + below(rng, 30)})
            }
            4 => {
                let all = [json!("alpha"), json!(2), Value::Null, json!(true)];
                json!({"enum": all[..1 + below(rng, 4)]})
            }
            5 => {
                let min = below(rng, 3);
                json!({"type": "array", "items": random_schema(rng, depth + 1), "minItems": min, "maxItems": min + below(rng, 4)})
            }
            6 => json!({"type": ["string", "null"], "maxLength": 12}),
            7 => json!({"anyOf": [random_schema(rng, depth + 1), random_schema(rng, depth + 1)]}),
            _ => {
                let mut properties = Map::new();
                let mut required = Vec::new();
                for index in 0..1 + below(rng, 5) {
                    let name = format!("f{index}");
                    properties.insert(name.clone(), random_schema(rng, depth + 1));
                    if below(rng, 3) > 0 {
                        required.push(name);
                    }
                }
                json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
            }
        }
    }

    #[test]
    fn generation_satisfies_many_random_schemas() {
        let mut schemas = seeded(99);
        for _ in 0..400 {
            let schema = random_schema(&mut schemas, 0);
            check_schema(&schema).unwrap_or_else(|error| panic!("{schema}: {error}"));
            for seed in 0..20 {
                let value = generate(&schema, &mut seeded(seed));
                validate(&schema, &value)
                    .unwrap_or_else(|error| panic!("{schema}\n{value}\n{error}"));
            }
        }
    }

    // From the kit's earlier, smaller module: a game's typical answer shape.
    #[test]
    fn samples_satisfy_their_schema() {
        let schema = json!({
            "type": "object",
            "required": ["call", "stake", "note", "tags", "sure"],
            "properties": {
                "call": {"type": "string", "enum": ["heads", "tails"]},
                "stake": {"type": "integer", "minimum": 1, "maximum": 50},
                "note": {"type": "string", "maxLength": 10},
                "tags": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "maxItems": 3},
                "sure": {"type": ["boolean", "null"]},
            },
        });
        check_schema(&schema).unwrap();
        for seed in 0..200 {
            let value = generate(&schema, &mut seeded(seed));
            validate(&schema, &value).unwrap_or_else(|e| panic!("{value}: {e}"));
        }
    }

    #[test]
    fn validation_names_the_first_problem() {
        let schema = json!({"type": "object", "required": ["stake"], "properties": {"stake": {"type": "integer", "maximum": 5}}});
        assert!(validate(&schema, &json!({"stake": 3})).is_ok());
        assert!(
            validate(&schema, &json!({}))
                .unwrap_err()
                .contains("required field \"stake\"")
        );
        assert!(
            validate(&schema, &json!({"stake": 9}))
                .unwrap_err()
                .contains("maximum")
        );
        assert!(
            validate(&schema, &json!({"stake": 1.5}))
                .unwrap_err()
                .contains("integer")
        );
    }
}
