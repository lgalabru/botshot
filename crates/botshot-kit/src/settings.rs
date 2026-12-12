//! Settings forms: how a game describes its settings (and a module entry its options), and the
//! checks every value goes through. Shared by the arena games in `botshot-engine` and every module
//! game.

use serde_json::Value;

use crate::wire::{Choice, SettingField, SettingKind, Settings};

/// Longest `text` setting accepted, in bytes.
const MAX_TEXT_BYTES: usize = 200;

pub struct Field {
    key: &'static str,
    label: &'static str,
    group: &'static str,
    help: &'static str,
}

/// Starts a field. Finish it with one of the kind methods.
pub fn field(
    key: &'static str,
    label: &'static str,
    group: &'static str,
    help: &'static str,
) -> Field {
    Field {
        key,
        label,
        group,
        help,
    }
}

impl Field {
    fn base(self, kind: SettingKind, default: Value) -> SettingField {
        SettingField {
            key: self.key.into(),
            label: self.label.into(),
            help: self.help.into(),
            group: self.group.into(),
            kind,
            min: None,
            max: None,
            step: None,
            unit: None,
            choices: None,
            length_from: None,
            default,
        }
    }

    pub fn int(self, min: i64, max: i64, default: i64, unit: Option<&str>) -> SettingField {
        SettingField {
            min: Some(min as f64),
            max: Some(max as f64),
            step: Some(1.0),
            unit: unit.map(str::to_string),
            ..self.base(SettingKind::Int, Value::from(default))
        }
    }

    pub fn float(
        self,
        min: f64,
        max: f64,
        step: f64,
        default: f64,
        unit: Option<&str>,
    ) -> SettingField {
        SettingField {
            min: Some(min),
            max: Some(max),
            step: Some(step),
            unit: unit.map(str::to_string),
            ..self.base(SettingKind::Float, Value::from(default))
        }
    }

    pub fn boolean(self, default: bool) -> SettingField {
        self.base(SettingKind::Bool, Value::from(default))
    }

    pub fn choice(self, choices: Vec<Choice>, default: &str) -> SettingField {
        SettingField {
            choices: Some(choices),
            ..self.base(SettingKind::Choice, Value::from(default))
        }
    }

    pub fn choice_list(
        self,
        choices: Vec<Choice>,
        length_from: &str,
        default: Vec<String>,
    ) -> SettingField {
        SettingField {
            choices: Some(choices),
            length_from: Some(length_from.into()),
            ..self.base(SettingKind::ChoiceList, Value::from(default))
        }
    }

    pub fn text(self, default: &str) -> SettingField {
        self.base(SettingKind::Text, Value::from(default))
    }
}

pub fn choice(value: &str, label: &str, note: Option<String>, available: bool) -> Choice {
    Choice {
        value: value.into(),
        label: label.into(),
        note,
        available,
    }
}

/// Checks settings against a form and fills in defaults. Unknown keys, wrong types and values
/// outside a field's range or choices are refused with a message that names the setting.
/// Availability is not checked here: a draft may name a market that is down today, and `lock`
/// says so.
pub fn normalize(fields: &[SettingField], input: &Settings) -> Result<Settings, String> {
    for key in input.keys() {
        if !fields.iter().any(|field| &field.key == key) {
            return Err(format!("there is no setting called {key:?}"));
        }
    }
    let mut out = Settings::new();
    for field in fields {
        let value = input.get(&field.key).unwrap_or(&field.default);
        let checked = check(field, value, &out)?;
        out.insert(field.key.clone(), checked);
    }
    Ok(out)
}

fn check(field: &SettingField, value: &Value, earlier: &Settings) -> Result<Value, String> {
    let label = &field.label;
    let in_range = |number: f64| -> Result<(), String> {
        if let Some(min) = field.min
            && number < min
        {
            return Err(format!("{label} is {number}; the least allowed is {min}"));
        }
        if let Some(max) = field.max
            && number > max
        {
            return Err(format!("{label} is {number}; the most allowed is {max}"));
        }
        Ok(())
    };
    match field.kind {
        SettingKind::Int => {
            let number = value
                .as_f64()
                .filter(|number| number.fract() == 0.0)
                .ok_or_else(|| format!("{label} must be a whole number"))?;
            in_range(number)?;
            Ok(Value::from(number as i64))
        }
        SettingKind::Float => {
            let number = value
                .as_f64()
                .ok_or_else(|| format!("{label} must be a number"))?;
            in_range(number)?;
            Ok(Value::from(number))
        }
        SettingKind::Bool => value
            .as_bool()
            .map(Value::from)
            .ok_or_else(|| format!("{label} must be true or false")),
        SettingKind::Text => {
            let text = value
                .as_str()
                .ok_or_else(|| format!("{label} must be text"))?;
            if text.len() > MAX_TEXT_BYTES {
                return Err(format!(
                    "{label} is {} bytes; the most allowed is {MAX_TEXT_BYTES}",
                    text.len()
                ));
            }
            Ok(Value::from(text))
        }
        SettingKind::Choice => {
            let text = value
                .as_str()
                .ok_or_else(|| format!("{label} must be one of the listed choices"))?;
            known_choice(field, text)?;
            Ok(Value::from(text))
        }
        SettingKind::ChoiceList => {
            let items = value
                .as_array()
                .ok_or_else(|| format!("{label} must be a list"))?;
            let mut list = Vec::with_capacity(items.len());
            for item in items {
                let text = item
                    .as_str()
                    .ok_or_else(|| format!("every item of {label} must be one of the choices"))?;
                known_choice(field, text)?;
                list.push(text.to_string());
            }
            if let Some(length_key) = &field.length_from {
                let wanted = earlier.get(length_key).and_then(Value::as_u64).unwrap_or(0) as usize;
                if list.len() != wanted {
                    return Err(format!(
                        "{label} lists {} items; it needs one for each of the {wanted} set by {length_key:?}",
                        list.len()
                    ));
                }
            }
            Ok(Value::from(list))
        }
    }
}

fn known_choice(field: &SettingField, value: &str) -> Result<(), String> {
    let choices = field.choices.as_deref().unwrap_or_default();
    if choices.iter().any(|choice| choice.value == value) {
        Ok(())
    } else {
        Err(format!(
            "{} cannot be {value:?}; the choices are {}",
            field.label,
            choices
                .iter()
                .map(|choice| format!("{:?}", choice.value))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

/// Typed reads of settings that [`normalize`] has already checked.
pub trait Read {
    fn int(&self, key: &str) -> i64;
    fn float(&self, key: &str) -> f64;
    fn flag(&self, key: &str) -> bool;
    fn text(&self, key: &str) -> String;
    fn list(&self, key: &str) -> Vec<String>;
}

impl Read for Settings {
    fn int(&self, key: &str) -> i64 {
        self.get(key).and_then(Value::as_i64).unwrap_or(0)
    }

    fn float(&self, key: &str) -> f64 {
        self.get(key).and_then(Value::as_f64).unwrap_or(0.0)
    }

    fn flag(&self, key: &str) -> bool {
        self.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn text(&self, key: &str) -> String {
        self.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    fn list(&self, key: &str) -> Vec<String> {
        self.get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn form() -> Vec<SettingField> {
        vec![
            field("heats", "Heats", "Shape", "").int(1, 5, 3, None),
            field("rate", "Rate", "Shape", "").float(0.0, 1.0, 0.05, 0.25, None),
            field("on", "On", "Shape", "").boolean(true),
            field("pick", "Pick", "Shape", "").choice(
                vec![
                    choice("a", "A", None, true),
                    choice("b", "B", Some("down".into()), false),
                ],
                "a",
            ),
            field("list", "List", "Shape", "").choice_list(
                vec![choice("x", "X", None, true), choice("y", "Y", None, true)],
                "heats",
                vec!["x".into(), "y".into(), "x".into()],
            ),
            field("seed", "Seed", "Shape", "").text(""),
        ]
    }

    fn settings(value: serde_json::Value) -> Settings {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn defaults_fill_what_is_left_out() {
        let out = normalize(&form(), &Settings::new()).unwrap();
        assert_eq!(out.int("heats"), 3);
        assert_eq!(out.float("rate"), 0.25);
        assert!(out.flag("on"));
        assert_eq!(out.list("list"), vec!["x", "y", "x"]);
    }

    #[test]
    fn values_are_checked_and_the_message_names_the_setting() {
        let cases = [
            (json!({"nope": 1}), "no setting called \"nope\""),
            (json!({"heats": 2.5}), "Heats must be a whole number"),
            (json!({"heats": 9}), "the most allowed is 5"),
            (json!({"rate": -0.1}), "the least allowed is 0"),
            (json!({"on": "yes"}), "On must be true or false"),
            (json!({"pick": "c"}), "Pick cannot be \"c\""),
            (
                json!({"list": ["x", "y"]}),
                "it needs one for each of the 3",
            ),
            (json!({"heats": 2}), "it needs one for each of the 2"),
            (json!({"list": ["x", "z", "y"]}), "List cannot be \"z\""),
            (json!({"seed": "s".repeat(201)}), "Seed is 201 bytes"),
        ];
        for (input, needle) in cases {
            let error = normalize(&form(), &settings(input.clone())).unwrap_err();
            assert!(error.contains(needle), "{input}: {error}");
        }
    }

    #[test]
    fn an_unavailable_choice_is_still_a_valid_value() {
        let out = normalize(&form(), &settings(json!({"pick": "b"}))).unwrap();
        assert_eq!(out.text("pick"), "b");
    }
}
