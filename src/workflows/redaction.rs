//! The payload policy: which JSON keys and values are hidden before anything leaves the server.
//!
//! Every payload (a run's input and output, a step's output, a resumed value) and every error and
//! attribute value goes through a [`PayloadPolicy`] before the reader returns it:
//!
//! - `SPINTO_PAYLOADS=hidden` replaces every payload with [`Known::Redacted`].
//! - A JSON key that looks secret has its whole value replaced with `"[redacted]"`, and its JSON
//!   pointer is listed in `redactedPaths`. A key is secret when it contains one of
//!   [`SECRET_KEY_PARTS`], when one of its words is in [`SECRET_KEY_WORDS`], when its last word is
//!   `key` (`api_key`, `signing-key`, `publicKey`), or when it contains one of the extra substrings
//!   in `SPINTO_REDACT_KEYS`.
//! - A JSON key or an attribute name that itself looks like a credential is replaced by
//!   `[redacted N]`, numbered in order within the payload or the run's attributes, and its value is
//!   replaced too. Its `redactedPaths` entry names the replacement, never the key.
//! - A string value that looks like a credential, anywhere, has the credential replaced: bearer
//!   and basic authorization values, provider keys such as `sk_live_…` and `tok_…`, JWTs,
//!   `password=…`-style pairs whose name is secret by the key rule, passwords in URLs, and long hex
//!   or base64 strings. Emails stay.
//! - A payload whose redacted JSON is larger than `SPINTO_PAYLOAD_LIMIT` bytes is cut: `json`
//!   becomes a string holding the first bytes of the redacted JSON text, and `truncated` is set.
//!
//! Error messages and attribute values get the value patterns too. The policy errs towards hiding:
//! `tokenizer` contains `token` and is hidden. Short words such as `auth`, `card` and `ssn` match
//! only as whole words, so `author`, `discard` and `classname` stay visible.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

use crate::config::SpintoConfig;
use crate::contracts::{ErrorRecord, Known, Payload, RedactedJson};

/// What a redacted value is replaced with.
pub const REDACTED: &str = "[redacted]";

/// Key fragments that mark a value as secret wherever they appear in a key, matched
/// case-insensitively: `user_password`, `accessToken`, `x-api-key`, `sessionid`.
pub const SECRET_KEY_PARTS: [&str; 15] = [
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "authorization",
    "authkey",
    "cookie",
    "credential",
    "private",
    "creditcard",
    "cardnumber",
    "sessionid",
    "sessid",
];

/// Short key words that would over-match as substrings (`author`, `discard`, `classname`), so they
/// mark a value as secret only as a whole word of the key: `auth_header`, `cardNumber`, `userSSN`,
/// `x-session-id`, `cvc2`. Words split at anything that isn't a letter and at lower-to-upper case
/// changes.
pub const SECRET_KEY_WORDS: [&str; 8] = [
    "auth", "oauth", "session", "card", "cvv", "cvc", "iban", "ssn",
];

/// How much of a payload the dashboard shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadMode {
    /// Show payloads with secret-looking keys and values replaced.
    Redacted,
    /// Show no payloads at all.
    Hidden,
}

/// The policy every payload, error and attribute passes through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadPolicy {
    pub mode: PayloadMode,
    /// Extra key substrings to redact, lowercased.
    pub extra_keys: Vec<String>,
    /// The most bytes of redacted JSON a payload may show.
    pub limit: usize,
}

impl Default for PayloadPolicy {
    fn default() -> Self {
        Self {
            mode: PayloadMode::Redacted,
            extra_keys: Vec::new(),
            limit: 65_536,
        }
    }
}

impl PayloadPolicy {
    /// The policy `SPINTO_PAYLOADS`, `SPINTO_REDACT_KEYS` and `SPINTO_PAYLOAD_LIMIT` describe. Any
    /// `SPINTO_PAYLOADS` value other than `redacted` hides payloads, so a typo never shows more.
    pub fn from_config(config: &SpintoConfig) -> Self {
        Self {
            mode: if config.payloads.trim().eq_ignore_ascii_case("redacted") {
                PayloadMode::Redacted
            } else {
                PayloadMode::Hidden
            },
            extra_keys: config
                .redact_keys
                .iter()
                .map(|key| key.trim().to_ascii_lowercase())
                .filter(|key| !key.is_empty())
                .collect(),
            limit: config.payload_limit,
        }
    }

    /// The policy's name, as `Capabilities.payloads` reports it.
    pub fn describe(&self) -> String {
        match self.mode {
            PayloadMode::Hidden => "hidden".into(),
            PayloadMode::Redacted => "redacted".into(),
        }
    }

    /// Whether a JSON key or an attribute name marks its value as secret: [`secret_name`], or one
    /// of the `SPINTO_REDACT_KEYS`.
    pub fn is_secret_key(&self, key: &str) -> bool {
        let lower = key.to_ascii_lowercase();

        secret_name(key)
            || self
                .extra_keys
                .iter()
                .any(|part| lower.contains(part.as_str()))
    }

    /// A stored JSON text, as the dashboard may show it.
    pub fn payload(&self, stored: &str) -> Payload {
        if self.mode == PayloadMode::Hidden {
            return Known::redacted("SPINTO_PAYLOADS=hidden: the dashboard shows no payloads");
        }
        let Ok(value) = serde_json::from_str::<Value>(stored) else {
            return Known::unknown(
                "the stored text isn't JSON, so the payload policy can't check it",
            );
        };
        let mut paths = Vec::new();
        let value = self.redact_value(value, &mut String::new(), &mut paths, &mut Names::default());
        let text = serde_json::to_string(&value).unwrap_or_default();
        let (json, truncated) = if text.len() > self.limit {
            (Value::String(cut(&text, self.limit).to_owned()), true)
        } else {
            (value, false)
        };

        Known::value(RedactedJson {
            json,
            redacted_paths: paths,
            truncated,
            bytes: stored.len(),
        })
    }

    /// Redact a JSON value, recording the JSON pointer of each value it replaces. `keys` numbers
    /// the keys that look like credentials, so one payload never shows two under the same name.
    pub fn redact_value(
        &self,
        value: Value,
        pointer: &mut String,
        paths: &mut Vec<String>,
        keys: &mut Names,
    ) -> Value {
        match value {
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(key, value)| {
                        let (key, secret) = if Names::replaces(&key) {
                            (keys.show(&key), true)
                        } else {
                            let secret = self.is_secret_key(&key);
                            (key, secret)
                        };
                        let length = pointer.len();
                        pointer.push('/');
                        pointer.push_str(&key.replace('~', "~0").replace('/', "~1"));
                        let value = if secret {
                            paths.push(pointer.clone());
                            Value::String(REDACTED.into())
                        } else {
                            self.redact_value(value, pointer, paths, keys)
                        };
                        pointer.truncate(length);
                        (key, value)
                    })
                    .collect(),
            ),
            Value::Array(items) => Value::Array(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(index, value)| {
                        let length = pointer.len();
                        pointer.push('/');
                        pointer.push_str(&index.to_string());
                        let value = self.redact_value(value, pointer, paths, keys);
                        pointer.truncate(length);
                        value
                    })
                    .collect(),
            ),
            Value::String(text) => {
                let redacted = redact_text(&text);
                if redacted != text {
                    paths.push(pointer.clone());
                }
                Value::String(redacted)
            }
            other => other,
        }
    }

    /// Free text, such as an error message or an attribute value, with credential-looking values
    /// replaced.
    pub fn text(&self, text: &str) -> String {
        redact_text(text)
    }

    /// A run's attributes as Spinto shows them. A name that looks like a credential is replaced by
    /// `[redacted N]`, numbered in name order, and its value is hidden; other values go through
    /// [`Self::attribute`].
    pub fn attributes(&self, stored: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut names = Names::default();
        stored
            .iter()
            .map(|(name, value)| {
                if Names::replaces(name) {
                    (names.show(name), REDACTED.to_owned())
                } else {
                    (name.clone(), self.attribute(name, value))
                }
            })
            .collect()
    }

    /// An attribute's value, hidden entirely when its name looks secret.
    pub fn attribute(&self, name: &str, value: &str) -> String {
        if self.is_secret_key(name) {
            REDACTED.into()
        } else {
            redact_text(value)
        }
    }

    /// An error message, redacted, with its first line.
    pub fn error(&self, message: &str) -> ErrorRecord {
        let message = redact_text(message);
        let first_line = first_line(&message);

        ErrorRecord {
            message,
            first_line,
        }
    }
}

/// Entry names and wait tokens as Spinto shows them (R2, C10). A name that looks like a credential
/// is replaced whole by `[redacted N]`, numbered in the order the run reached it, so entry IDs stay
/// unique within the run without holding the secret, or a hash of it that would confirm a guess. A
/// stored name that already holds `[redacted` is replaced too, so every `[redacted N]` shown is
/// Spinto's own.
///
/// One `Names` serves one run: its journal first, then whatever else names its entries, such as
/// Spinto's observations of its steps. A run's attribute names, and the keys of one payload, are
/// numbered by their own `Names`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Names {
    replaced: Vec<String>,
}

impl Names {
    /// `name` as Spinto shows it.
    pub fn show(&mut self, name: &str) -> String {
        if !Self::replaces(name) {
            return name.to_owned();
        }
        let number = match self.replaced.iter().position(|known| known == name) {
            Some(index) => index + 1,
            None => {
                self.replaced.push(name.to_owned());
                self.replaced.len()
            }
        };

        format!("[redacted {number}]")
    }

    /// Whether [`Names::show`] replaces `name`: it looks like a credential, or holds `[redacted`.
    pub fn replaces(name: &str) -> bool {
        name.contains("[redacted") || redact_text(name) != name
    }

    /// Whether a shown name is one [`Names::show`] replaced.
    pub fn is_replaced(shown: &str) -> bool {
        shown.contains("[redacted")
    }
}

/// Never prints the names it replaced.
impl std::fmt::Debug for Names {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Names({} replaced)", self.replaced.len())
    }
}

/// Whether a name marks its value as secret, by the built-in rule that JSON keys, attribute names
/// and `name=value` pairs in text share: it contains one of [`SECRET_KEY_PARTS`], one of its words
/// is in [`SECRET_KEY_WORDS`], or its last word is `key`.
fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let words = key_words(name);

    SECRET_KEY_PARTS.iter().any(|part| lower.contains(part))
        || words
            .iter()
            .any(|word| SECRET_KEY_WORDS.contains(&word.as_str()))
        || words.last().is_some_and(|word| word == "key")
}

/// A key's lowercased words: `cardNumber` is `card`, `number`; `x-api-key` is `x`, `api`, `key`;
/// `cvc2` is `cvc`.
fn key_words(key: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;

    for character in key.chars() {
        if !character.is_ascii_alphabetic() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = false;
            continue;
        }
        if character.is_ascii_uppercase() && previous_lower && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        previous_lower = character.is_ascii_lowercase();
        word.push(character.to_ascii_lowercase());
    }
    if !word.is_empty() {
        words.push(word);
    }

    words
}

/// The first non-empty line of a message, trimmed and cut to 300 characters.
pub fn first_line(message: &str) -> String {
    let line = message
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    match line.char_indices().nth(300) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

/// The longest prefix of `text` that is at most `limit` bytes and ends on a character boundary.
fn cut(text: &str, limit: usize) -> &str {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `Bearer …` and `Basic …` authorization values.
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(Bearer|bearer|BEARER|Basic)(\s+)([A-Za-z0-9\-._~+/]{8,}=*)")
        .expect("valid pattern")
});

/// The name and separator of a `name=value`, `name: value` or `"name":"value"` pair in free text,
/// JSON-escaped quotes included. [`redact_pairs`] decides by the name.
static PAIR_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b([a-z0-9_\-]+)\\?["']?\s*[=:]\s*"#).expect("valid pattern")
});

/// The value of a [`PAIR_NAME`], matched at the start of the text after its separator: a quoted
/// string up to its real closing quote, past backslash escapes (or, for a single-quoted value that
/// only closes without them, such as `'C:\dir\'`, up to its next quote), or else one word, after a
/// capitalized scheme word such as `Token` when there is one.
static PAIR_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"^(?:\\"(?:\\\\\\"|\\[^"]|[^"\\])*\\"|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|'[^'\n]*'"#,
        r#"|(?:[A-Z][a-z]+\s+)?(?:\\?["'])?[^\s"',;&\\]+)"#,
    ))
    .expect("valid pattern")
});

/// The password in a URL such as `postgres://user:password@host` or `redis://:password@host`. The
/// password runs to the last `@` before the host, so a raw `@` in it is hidden too. It can't hold
/// a raw `/`, so `localhost:5173/@vite` is a port and a path.
static URL_PASSWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b([a-z][a-z0-9+.\-]*://[^\s:/@]*:)([^\s/?#"']{1,256})(@)"#)
        .expect("valid pattern")
});

/// Keys and tokens that providers prefix, and JWTs. A prefix counts at the start of a word or
/// after an underscore, and the words joined before it go with it: `stripe_sk_live_…` is replaced
/// whole, while `risk_live_…` and `task_test_…` aren't keys.
static PREFIXED_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\b(?:[A-Za-z0-9_]*_)?(?:",
        r"(?:sk|pk|rk)_(?:live|test)_[A-Za-z0-9_]{4,}",
        r"|(?:tok|whsec|seti|pi_secret)_[A-Za-z0-9_]{6,}",
        r"|sk-[A-Za-z0-9_\-]{20,}",
        r"|gh[pousr]_[A-Za-z0-9]{20,}",
        r"|github_pat_[A-Za-z0-9_]{20,}",
        r"|glpat-[A-Za-z0-9_\-]{20,}",
        r"|xox[abprs]-[A-Za-z0-9\-]{10,}",
        r"|AKIA[0-9A-Z]{16}",
        r"|AIza[0-9A-Za-z_\-]{35}",
        r"|eyJ[A-Za-z0-9_\-]{5,}\.eyJ[A-Za-z0-9_\-]{5,}\.[A-Za-z0-9_\-]{5,}",
        r")"
    ))
    .expect("valid pattern")
});

/// Long runs of hex or base64, checked further in [`looks_random`].
static LONG_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9+/_\-]{32,}={0,2}").expect("valid pattern"));

/// Replace every credential-looking part of `text`.
pub fn redact_text(text: &str) -> String {
    let text = AUTHORIZATION.replace_all(text, |caps: &Captures<'_>| {
        let credential = &caps[3];
        // `Basic` precedes ordinary words in prose, so it needs something base64-looking after it.
        let encoded = credential.contains('=')
            || credential
                .chars()
                .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
        if &caps[1] == "Basic" && !encoded {
            caps[0].to_owned()
        } else {
            format!("{}{}{REDACTED}", &caps[1], &caps[2])
        }
    });
    let text = URL_PASSWORD.replace_all(&text, |caps: &Captures<'_>| {
        format!("{}{REDACTED}{}", &caps[1], &caps[3])
    });
    let text = redact_pairs(&text);
    let text = PREFIXED_KEY.replace_all(&text, REDACTED);
    let text = LONG_TOKEN.replace_all(&text, |caps: &Captures<'_>| hide_random(&caps[0]));

    text.into_owned()
}

/// Replace the value of every pair whose name is secret by [`secret_name`], keeping its quotes.
/// Every name is found in one pass, so the `password=…` in `note: password=…` is found too, and a
/// name inside a value already hidden is passed over. Each text is read a bounded number of times.
fn redact_pairs(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut copied = 0;
    for pair in PAIR_NAME.captures_iter(text) {
        let separated = pair.get(0).expect("a match").end();
        if pair.get(0).expect("a match").start() < copied || !secret_name(&pair[1]) {
            continue;
        }
        let Some(value) = PAIR_VALUE.find(&text[separated..]) else {
            continue;
        };
        let value = value.as_str();
        if value.ends_with(REDACTED) {
            continue;
        }
        let quote = ["\\\"", "\"", "'"]
            .into_iter()
            .find(|quote| value.starts_with(quote))
            .unwrap_or("");
        let closed = !quote.is_empty() && value.len() > quote.len() && value.ends_with(quote);
        shown.push_str(&text[copied..separated]);
        shown.push_str(quote);
        shown.push_str(REDACTED);
        shown.push_str(if closed { quote } else { "" });
        copied = separated + value.len();
    }
    shown.push_str(&text[copied..]);

    shown
}

/// Whether a long token looks like a secret: 32 or more hex digits, alone or joined to words by
/// `-`, `_`, `/` or `+` (`key-…`, `deploy_…`, `objects/…`), or 40 or more base64 characters
/// mixing upper case, lower case and digits. Words joined by underscores, paths and UUIDs (whose
/// dashes keep each hex run short) don't qualify.
fn looks_random(token: &str) -> bool {
    let body = token.trim_end_matches('=');

    body.split(['-', '_', '/', '+'])
        .any(|part| part.len() >= 32 && part.chars().all(|c| c.is_ascii_hexdigit()))
        || looks_base64(body)
}

/// 40 or more characters mixing upper case, lower case and digits.
fn looks_base64(body: &str) -> bool {
    body.len() >= 40
        && body.chars().any(|c| c.is_ascii_digit())
        && body.chars().any(|c| c.is_ascii_uppercase())
        && body.chars().any(|c| c.is_ascii_lowercase())
}

/// A long token with what [`looks_random`] hidden. A path keeps its other parts, so
/// `16686/trace/<hex>` keeps `16686/trace/`. Anything else is hidden whole, base64 (which may
/// hold `/`) and `key-…` included.
fn hide_random(token: &str) -> String {
    if !looks_random(token) {
        return token.to_owned();
    }
    if !token.contains('/') || looks_base64(token.trim_end_matches('=')) {
        return REDACTED.to_owned();
    }

    token
        .split('/')
        .map(|part| if looks_random(part) { REDACTED } else { part })
        .collect::<Vec<_>>()
        .join("/")
}
