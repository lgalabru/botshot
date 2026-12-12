//! Recognising organizers and players (`docs/api.md`, "Who is calling").

use axum::http::HeaderMap;
use botshot_engine::api::{AdminSession, AdminVia};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// The header Google's sign-in proxy sets on every request it lets through.
pub const IDENTITY_HEADER: &str = "x-goog-authenticated-user-email";

/// How organizers are recognised, fixed at start-up.
#[derive(Clone)]
pub struct AdminAuth {
    key: Option<String>,
    emails: Vec<String>,
}

impl std::fmt::Debug for AdminAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminAuth")
            .field("key", &self.key.as_ref().map(|_| "<redacted>"))
            .field("emails", &self.emails.len())
            .finish()
    }
}

impl AdminAuth {
    /// `key` from `BOTSHOT_ADMIN_KEY`; `emails` from `BOTSHOT_ADMIN_EMAILS`, separated by commas
    /// or whitespace. With neither, everyone who can reach the server is an organizer.
    pub fn new(key: Option<String>, emails: &str) -> Self {
        Self {
            key: key.filter(|key| !key.is_empty()),
            emails: emails
                .split([',', ' ', '\n', '\t'])
                .map(|email| email.trim().to_ascii_lowercase())
                .filter(|email| !email.is_empty())
                .collect(),
        }
    }

    pub fn from_env() -> Self {
        Self::new(
            std::env::var("BOTSHOT_ADMIN_KEY").ok(),
            &std::env::var("BOTSHOT_ADMIN_EMAILS").unwrap_or_default(),
        )
    }

    pub fn open() -> Self {
        Self::new(None, "")
    }

    pub fn is_open(&self) -> bool {
        self.key.is_none() && self.emails.is_empty()
    }

    /// Whether this token is the organizer key, compared in constant time.
    pub fn is_key(&self, token: &str) -> bool {
        match &self.key {
            Some(key) => key.as_bytes().ct_eq(token.as_bytes()).into(),
            None => false,
        }
    }

    /// The organizer session these headers carry, if any.
    pub fn recognise(&self, headers: &HeaderMap) -> Option<AdminSession> {
        if self.is_open() {
            return Some(AdminSession {
                via: AdminVia::Open,
                identity: None,
            });
        }
        if let Some(token) = bearer(headers)
            && self.is_key(token)
        {
            return Some(AdminSession {
                via: AdminVia::Key,
                identity: None,
            });
        }
        let identity = identity(headers)?;
        self.emails
            .iter()
            .any(|email| email.as_bytes().ct_eq(identity.as_bytes()).into())
            .then_some(AdminSession {
                via: AdminVia::Identity,
                identity: Some(identity),
            })
    }

    /// Whether these headers carry an organizer identity, or the server is open: what lets a
    /// feed client say `as: "admin"` without a key.
    pub fn admin_without_key(&self, headers: &HeaderMap) -> bool {
        self.is_open()
            || identity(headers).is_some_and(|identity| {
                self.emails
                    .iter()
                    .any(|email| email.as_bytes().ct_eq(identity.as_bytes()).into())
            })
    }
}

/// The header the web app sends a seat token or the organizer key in.
pub const TOKEN_HEADER: &str = "x-botshot-token";

/// The caller's token: `X-Botshot-Token: <token>`, or else `Authorization: Bearer <token>`.
///
/// The app's own header comes first, and is the one the web app uses. Behind Google's sign-in
/// proxy the `Authorization` header is the proxy's: it reads a bearer token there as a
/// credential for itself.
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    if let Some(token) = headers
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        return Some(token);
    }
    let value = headers.get("authorization")?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then_some(token.trim())
        .filter(|token| !token.is_empty())
}

/// The signed-in address from the proxy's header, which looks like
/// `accounts.google.com:someone@example.com`.
fn identity(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(IDENTITY_HEADER)?.to_str().ok()?;
    let address = value.rsplit_once(':').map_or(value, |(_, address)| address);
    let address = address.trim().to_ascii_lowercase();
    address.contains('@').then_some(address)
}

/// Seat tokens are looked up by their SHA-256, so the lookup's timing says nothing about the
/// token being tried.
pub fn token_digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// A secret from the system's random source: 32 bytes as hex.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random source");
    hex::encode(bytes)
}

/// A join code: eight characters from an alphabet without look-alikes (no 0/O, 1/I/L).
pub fn random_code() -> String {
    random_from("ABCDEFGHJKMNPQRSTUVWXYZ23456789", 8)
}

/// A match id: twelve lowercase letters and digits.
pub fn random_id() -> String {
    random_from("abcdefghijklmnopqrstuvwxyz0123456789", 12)
}

fn random_from(alphabet: &str, len: usize) -> String {
    let alphabet = alphabet.as_bytes();
    // Bytes at or above the largest multiple of the alphabet's size are dropped, so every
    // character is equally likely.
    let zone = 256 - 256 % alphabet.len();
    let mut out = String::with_capacity(len);
    while out.len() < len {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the system's random source");
        for byte in bytes {
            if (byte as usize) < zone && out.len() < len {
                out.push(alphabet[byte as usize % alphabet.len()] as char);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn with_nothing_configured_everyone_is_an_organizer() {
        let auth = AdminAuth::new(None, "");
        assert!(auth.is_open());
        assert_eq!(
            auth.recognise(&HeaderMap::new()).unwrap().via,
            AdminVia::Open
        );
    }

    #[test]
    fn a_key_is_recognised_only_when_it_matches() {
        let auth = AdminAuth::new(Some("s3cret".into()), "");
        assert!(!auth.is_open());
        assert_eq!(
            auth.recognise(&headers(&[("authorization", "Bearer s3cret")]))
                .unwrap()
                .via,
            AdminVia::Key
        );
        assert!(
            auth.recognise(&headers(&[("authorization", "Bearer s3cre")]))
                .is_none()
        );
        assert!(
            auth.recognise(&headers(&[("authorization", "s3cret")]))
                .is_none()
        );
        assert!(auth.recognise(&HeaderMap::new()).is_none());
        assert!(!format!("{auth:?}").contains("s3cret"));
    }

    #[test]
    fn the_apps_own_header_carries_a_token_and_comes_before_authorization() {
        let auth = AdminAuth::new(Some("s3cret".into()), "");
        assert_eq!(
            auth.recognise(&headers(&[("x-botshot-token", "s3cret")]))
                .unwrap()
                .via,
            AdminVia::Key
        );
        // Behind the sign-in proxy `Authorization` holds the proxy's token, not ours.
        let both = headers(&[
            ("authorization", "Bearer a-proxy-token"),
            ("x-botshot-token", "s3cret"),
        ]);
        assert_eq!(bearer(&both), Some("s3cret"));
        assert_eq!(auth.recognise(&both).unwrap().via, AdminVia::Key);
        assert!(
            auth.recognise(&headers(&[("x-botshot-token", "wrong")]))
                .is_none()
        );
        assert_eq!(bearer(&headers(&[("x-botshot-token", "  ")])), None);
    }

    #[test]
    fn an_identity_from_the_proxy_header_is_matched_without_case() {
        let auth = AdminAuth::new(None, "Organizer@Example.com, other@example.com");
        let session = auth
            .recognise(&headers(&[(
                "x-goog-authenticated-user-email",
                "accounts.google.com:organizer@example.com",
            )]))
            .unwrap();
        assert_eq!(session.via, AdminVia::Identity);
        assert_eq!(session.identity.as_deref(), Some("organizer@example.com"));
        assert!(
            auth.recognise(&headers(&[(
                "x-goog-authenticated-user-email",
                "accounts.google.com:stranger@example.com",
            )]))
            .is_none()
        );
        assert!(!auth.admin_without_key(&HeaderMap::new()));
    }

    #[test]
    fn a_key_and_identities_can_both_be_set() {
        let auth = AdminAuth::new(Some("k".into()), "a@example.com");
        assert!(
            auth.recognise(&headers(&[("authorization", "Bearer k")]))
                .is_some()
        );
        assert!(
            auth.recognise(&headers(&[(
                "x-goog-authenticated-user-email",
                "accounts.google.com:a@example.com"
            )]))
            .is_some()
        );
    }

    #[test]
    fn random_secrets_have_their_shapes() {
        let token = random_token();
        assert_eq!(token.len(), 64);
        assert_ne!(token, random_token());
        let code = random_code();
        assert_eq!(code.len(), 8);
        assert!(
            code.chars()
                .all(|c| "ABCDEFGHJKMNPQRSTUVWXYZ23456789".contains(c))
        );
        assert_eq!(random_id().len(), 12);
    }
}
