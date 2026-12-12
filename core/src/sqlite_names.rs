// Bismillah
//
// sqlite_names.rs - Ozden DB v0.4
// A NAME IN DOUBLE QUOTES IS A NAME. SQLite reads one that is no column as a text, for its oldest programs: a letter that
// is wrong in DELETE ... WHERE "stauts" <> 'done' finds every row, with no error, and a view whose column is dropped
// shows the name of the column in every row. So the statements of the person run without that rule (as in the sqlite3
// program). The views and the triggers of a file may need it: their texts are read as they were.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use rusqlite::config::DbConfig;
use rusqlite::Connection;
use std::cell::Cell;

const RULES: [DbConfig; 2] = [
    DbConfig::SQLITE_DBCONFIG_DQS_DML,
    DbConfig::SQLITE_DBCONFIG_DQS_DDL,
];
/// What SQLite says of such a name: no such column: "stauts" - should this be a string literal in single-quotes?
const NO_COLUMN: &str = "no such column: ";
const HINT: &str = " - should this be a string literal";

/// While it is there, a name in double quotes of the statements in typed must be one
pub(crate) struct QuotedNames<'a> {
    conn: &'a Connection,
    typed: &'a str,
    /// The rule of SQLite as it is now
    is_text: Cell<bool>,
}

impl<'a> QuotedNames<'a> {
    /// typed: what the person wrote (a statement, a condition)
    pub(crate) fn of(conn: &'a Connection, typed: &'a str) -> Self {
        let names = Self {
            conn,
            typed,
            is_text: Cell::new(true),
        };
        names.read_as_texts(false);
        names
    }

    /// What work gives. When it fails on a name the person did not write, a view or a trigger has a text there: it runs
    /// once more with the rule it was made for. WHY that rule stays until the next run(): SQLite reads a statement again
    /// at its first row when the rule changed after it was made
    pub(crate) fn run<T>(
        &self,
        mut work: impl FnMut() -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        self.read_as_texts(false);
        let done = work();
        let name = match &done {
            Err(error) => text_name(&error.to_string()),
            Ok(_) => None,
        };
        if name.is_none_or(|name| has_name(self.typed, &name)) {
            return done;
        }
        self.read_as_texts(true);
        work()
    }

    fn read_as_texts(&self, is_on: bool) {
        if self.is_text.replace(is_on) == is_on {
            return;
        }
        for rule in RULES {
            // (it can not fail: the two rules are in every SQLite of the app)
            let _ = self.conn.set_db_config(rule, is_on);
        }
    }
}

impl Drop for QuotedNames<'_> {
    fn drop(&mut self) {
        self.read_as_texts(true);
    }
}

/// The name an error is about, when it would be read as a text (without its quotes: the person may have written none)
fn text_name(error: &str) -> Option<String> {
    let (_, rest) = error.split_once(NO_COLUMN)?;
    let (name, _) = rest.split_once(HINT)?;
    let bare = name
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    Some(bare.unwrap_or(name).to_string())
}

/// true: name stands in the text on its own, in letters of any size (not in a longer word). WHY the quotes as one: SQLite
/// tells a quote of a name once, and a statement has it twice
fn has_name(text: &str, name: &str) -> bool {
    let plain = |text: &str| text.to_lowercase().replace("\"\"", "\"");
    let (text, name) = (plain(text), plain(name));
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    text.match_indices(&name).any(|(start, found)| {
        let before = text[..start].chars().next_back();
        let after = text[start + found.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_is_back_at_the_end() {
        let conn = Connection::open_in_memory().unwrap();
        let read = "SELECT \"a text\"";
        {
            let names = QuotedNames::of(&conn, "SELECT \"A TEXT\"");
            let error = names.run(|| conn.prepare(read).map(|_| ())).unwrap_err();
            assert_eq!(
                text_name(&error.to_string()).as_deref(),
                Some("a text"),
                "{error}"
            );
        }
        {
            // (a name the person did not write)
            let names = QuotedNames::of(&conn, "SELECT 1");
            let mut made = names.run(|| conn.prepare(read)).unwrap();
            let text: String = made.query_row([], |row| row.get(0)).unwrap();
            assert_eq!(text, "a text");
            assert!(names.run(|| conn.prepare("SELECT \"a\", 1")).is_ok());
        }
        assert!(conn.prepare(read).is_ok());
        assert_eq!(text_name("no such column: x"), None);
        assert!(has_name("DROP COLUMN Place;", "place"));
        assert!(has_name("DROP COLUMN \"6\"\" pipe\"", "6\" pipe"));
        assert!(!has_name("UPDATE tasks SET a = 1", "ta") && !has_name("", "a"));
    }
}
