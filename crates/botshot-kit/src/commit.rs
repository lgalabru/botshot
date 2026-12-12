//! Commit to a value now, open it later (`docs/platform.md`, section 9): a sealed bid, a hidden
//! card, a referee's verdict written before the play. The commitment is
//! `SHA-256(salt ‖ canonical JSON)`, shown as lowercase hex.
//!
//! The salt is derived from a seed the caller supplies (normally from the stage's seeded random
//! source), so a re-run stage commits to exactly the same bytes.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// What is published before the reveal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commitment {
    /// Lowercase hex of the SHA-256 digest.
    pub digest: String,
}

/// What is published at the reveal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    /// Lowercase hex of the 32-byte salt.
    pub salt: String,
    pub value: Value,
}

impl Commitment {
    /// Commits to `value` with a salt derived from `seed` and `label`. The label keeps two
    /// commitments made from the same seed apart.
    pub fn commit(value: &Value, seed: u64, label: &str) -> (Commitment, Opening) {
        let salt = derive_salt(seed, label);
        let digest = digest(&salt, value);
        (
            Commitment { digest },
            Opening {
                salt: hex(&salt),
                value: value.clone(),
            },
        )
    }

    /// Whether `opening` is what was committed to.
    pub fn verify(&self, opening: &Opening) -> bool {
        match unhex(&opening.salt) {
            Some(salt) => digest(&salt, &opening.value) == self.digest,
            None => false,
        }
    }
}

impl Opening {
    /// Checks the opening against a commitment and hands back the value.
    pub fn open(self, commitment: &Commitment) -> Result<Value, String> {
        if commitment.verify(&self) {
            Ok(self.value)
        } else {
            Err("the opening does not match the commitment".into())
        }
    }
}

fn derive_salt(seed: u64, label: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"botshot-commit-salt\0");
    hasher.update(seed.to_le_bytes());
    hasher.update(label.as_bytes());
    hasher.finalize().into()
}

fn digest(salt: &[u8], value: &Value) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(canonical(value).as_bytes());
    hex(&hasher.finalize())
}

/// JSON with object keys sorted at every depth and no whitespace, so that the same value always
/// hashes the same whatever order its fields were built in.
pub fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_opening_verifies_and_a_changed_one_does_not() {
        let bid = json!({"seat": "s1", "bid": 120});
        let (commitment, opening) = Commitment::commit(&bid, 7, "bid:s1");
        assert_eq!(commitment.digest.len(), 64);
        assert!(commitment.verify(&opening));
        assert_eq!(opening.clone().open(&commitment).unwrap(), bid);

        let mut changed = opening.clone();
        changed.value = json!({"seat": "s1", "bid": 121});
        assert!(!commitment.verify(&changed));
        assert!(changed.open(&commitment).is_err());

        let mut bad_salt = opening.clone();
        bad_salt.salt = "zz".into();
        assert!(!commitment.verify(&bad_salt));
    }

    #[test]
    fn the_same_seed_commits_the_same_bytes_and_labels_differ() {
        let value = json!({"b": 1, "a": [1, {"y": 2, "x": 1}]});
        let reordered = json!({"a": [1, {"x": 1, "y": 2}], "b": 1});
        let (first, _) = Commitment::commit(&value, 7, "card");
        let (again, _) = Commitment::commit(&reordered, 7, "card");
        assert_eq!(first, again, "field order does not matter");
        assert_ne!(Commitment::commit(&value, 7, "other").0, first);
        assert_ne!(Commitment::commit(&value, 8, "card").0, first);
        assert_eq!(canonical(&value), r#"{"a":[1,{"x":1,"y":2}],"b":1}"#);
    }

    #[test]
    fn the_digest_is_sha256_of_salt_then_canonical_json() {
        let value = json!({"k": "v"});
        let (commitment, opening) = Commitment::commit(&value, 1, "x");
        let mut hasher = Sha256::new();
        hasher.update(unhex(&opening.salt).unwrap());
        hasher.update(br#"{"k":"v"}"#);
        assert_eq!(commitment.digest, hex(&hasher.finalize()));
    }
}
