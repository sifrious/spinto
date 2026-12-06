//! The cursors of lists that page by more than one column: `v1.` and the base64url of the ordered
//! key of the last row shown, as JSON. A cursor only says where a page starts, and readers treat it
//! as opaque text.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::workflows::ReaderError;

/// The version this build writes and reads. Change it whenever a list's order changes.
const VERSION: &str = "v1.";

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The cursor of the page after the row with `key`.
pub(crate) fn encode(key: &impl Serialize) -> String {
    let json = serde_json::to_vec(key).unwrap_or_default();
    let mut text = VERSION.to_owned();
    for chunk in json.chunks(3) {
        let bits = chunk
            .iter()
            .chain(&[0, 0])
            .take(3)
            .fold(0, |bits, byte| bits << 8 | usize::from(*byte));
        for place in 0..=chunk.len() {
            text.push(char::from(ALPHABET[bits >> (18 - 6 * place) & 63]));
        }
    }

    text
}

/// The key `encode` wrote. Anything else is refused, without repeating it: a cursor can hold
/// whatever a caller put there. `possible` says whether a row can have the key, since a database
/// can fail on a value none has.
pub(crate) fn decode<T: Serialize + DeserializeOwned>(
    cursor: &str,
    possible: impl Fn(&T) -> bool,
) -> laravel::Result<T> {
    let refuse = |why: &str| {
        ReaderError::InvalidFilter(format!("{why}; start from the first page")).into_error()
    };
    let Some(encoded) = cursor.strip_prefix(VERSION) else {
        return Err(refuse(
            "the cursor isn't from this version of Spinto, whose cursors start with `v1.`",
        ));
    };

    bytes(encoded)
        .and_then(|json| serde_json::from_slice::<T>(&json).ok())
        .filter(|key| encode(key) == cursor && possible(key))
        .ok_or_else(|| refuse("the cursor isn't one from a previous page of this list"))
}

fn bytes(encoded: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(encoded.len() * 3 / 4);
    for chunk in encoded.as_bytes().chunks(4) {
        let mut bits = 0;
        for place in 0..4 {
            let digit = match chunk.get(place) {
                Some(byte) => ALPHABET.iter().position(|digit| digit == byte)?,
                None => 0,
            };
            bits = bits << 6 | digit;
        }
        let decoded = u32::try_from(bits).ok()?.to_be_bytes();
        bytes.extend_from_slice(&decoded[1..chunk.len().max(1)]);
    }

    Some(bytes)
}

#[cfg(test)]
mod tests {
    use laravel::time::Timestamp;

    use super::{decode, encode};

    type Key = (Timestamp, String, i64);

    #[test]
    fn a_cursor_gives_back_the_key_it_was_made_from() {
        for (at, job) in [
            ("2026-12-02T05:32:49.273327Z", "database:42"),
            (
                "2026-12-02T05:32:49Z",
                "redis:01a2353d-9992-7387-bb93-318ccf43fce2",
            ),
            ("2026-12-02T05:32:49.123456789Z", "Warteschlange-süd:1"),
            ("1970-01-01T00:00:00Z", ""),
        ] {
            let key: Key = (at.parse().unwrap(), job.into(), 3);
            let cursor = encode(&key);

            assert!(cursor.starts_with("v1."));
            assert!(
                cursor[3..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
                "{cursor} is safe in a URL"
            );
            assert_eq!(decode::<Key>(&cursor, |_| true).unwrap(), key);
        }
    }

    #[test]
    fn anything_else_is_refused_without_being_repeated() {
        let good = encode(&("2026-12-02T05:32:49Z", "database:42", 3));
        for wrong in [
            "",
            "v1.",
            "v2.WyJhIl0",
            "2026-12-02T05:32:49.273327Z",
            "019ae0b2-5c41-7d3a-9e11-3f7c2a8b6d10",
            "v1.sk_live_canary",
            &good[..good.len() - 1],
            &format!("{good}A"),
            &format!("{good}="),
            &format!(" {good}"),
            &encode(&("2026-12-02T05:32:49Z", "database:42")),
            &encode(&("yesterday", "database:42", 3)),
            &encode(&("2026-12-02T00:32:49-05:00", "database:42", 3)),
            &encode(&("2026-12-02T05:32:49Z", "database:42", 0)),
        ] {
            let error = decode::<Key>(wrong, |key| key.2 > 0)
                .unwrap_err()
                .to_string();

            assert!(error.ends_with("start from the first page"), "{error}");
            assert!(wrong.len() < 4 || !error.contains(wrong), "{error}");
        }
    }
}
