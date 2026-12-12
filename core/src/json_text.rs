// Bismillah
//
// json_text.rs - Ozden DB v0.4
// A JSON AS IT IS WRITTEN: a key written twice in one object. JSON of MySQL and jsonb of PostgreSQL keep only one of
// its values, with no error, so such a JSON is not written and no column of texts becomes a JSON with it. The json of
// PostgreSQL, the JSON of MariaDB and the one of SQLite are texts and keep both.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashSet;

/// Why a column would lose a value of the JSON (None: it has no key twice). keeper: "a JSON of MySQL"
pub(crate) fn repeated_key_reason(text: &str, keeper: &str) -> Option<String> {
    let key = repeated_key(text)?;
    Some(format!(
        "{keeper} keeps only one value of the key \"{key}\", and one object has it twice"
    ))
}

/// The first key an object of the JSON has twice, at any depth (a text that is no JSON is refused by the server)
fn repeated_key(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    // The keys of the objects open at this place
    let mut objects: Vec<HashSet<String>> = Vec::new();
    let mut place = 0;
    while place < bytes.len() {
        match bytes[place] {
            b'{' => objects.push(HashSet::new()),
            b'}' => {
                objects.pop();
            }
            b'"' => {
                let end = end_of_text(bytes, place);
                let after = bytes[end..].iter().find(|byte| !byte.is_ascii_whitespace());
                let keys = objects.last_mut().filter(|_| after == Some(&b':'));
                if let Some(keys) = keys {
                    let key = letters_of(&text[place..end]);
                    if !keys.insert(key.clone()) {
                        return Some(key);
                    }
                }
                place = end;
                continue;
            }
            _ => {}
        }
        place += 1;
    }
    None
}

/// The place after the quote that ends the text started at start
fn end_of_text(bytes: &[u8], start: usize) -> usize {
    let mut place = start + 1;
    while place < bytes.len() && bytes[place] != b'"' {
        place += if bytes[place] == b'\\' { 2 } else { 1 };
    }
    (place + 1).min(bytes.len())
}

/// The letters of a text in its quotes. WHY read: "a" and "a" are the same key
fn letters_of(quoted: &str) -> String {
    serde_json::from_str(quoted).unwrap_or_else(|_| quoted.trim_matches('"').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_twice_in_one_object_is_found() {
        for (text, key) in [
            (r#"{"status":"pending","status":"shipped"}"#, "status"),
            (r#"{"a": [1, {"b": {}, "b" : 2}]}"#, "b"),
            (r#"{"a": 1, "x": {"a": 2}, "a": 3}"#, "a"),
            (r#"{"a\"": 1e400, "a\"": 2}"#, "a\""),
        ] {
            assert_eq!(repeated_key(text).as_deref(), Some(key), "{text}");
        }
        for text in [
            r#"[{"a": 1}, {"a": 2}]"#,
            r#"{"a": {"a": {"a": "a"}}, "b": "a", "A": "\"a\": 1, \"a\": 2"}"#,
            r#""a""#,
            "{\"ünlü\": \"ü\\",
            "",
        ] {
            assert_eq!(repeated_key(text), None, "{text}");
        }
    }
}
