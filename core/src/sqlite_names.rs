// Bismillah
//
// sqlite_names.rs - Ozden DB v0.4
// A NAME IN DOUBLE QUOTES IS A NAME. SQLite reads one that is no column as a text, for its oldest programs: a letter that
// is wrong in DELETE ... WHERE "stauts" <> 'done' finds every row, with no error, and a view whose column is dropped
// shows the name of the column in every row. So the statements of the person run without that rule (as in the sqlite3
// program). The views and the triggers of a file may need it: their texts are read as they were, and the names of the
// statement itself stay names then too.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::sql::first_word;
use crate::sqlite::quote;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, Error, Statement};
use std::cell::Cell;

const RULES: [DbConfig; 2] = [
    DbConfig::SQLITE_DBCONFIG_DQS_DML,
    DbConfig::SQLITE_DBCONFIG_DQS_DDL,
];
/// What SQLite says of such a name: no such column: "stauts" - should this be a string literal in single-quotes?
const NO_COLUMN: &str = "no such column: ";
const HINT: &str = " - should this be a string literal in single-quotes?";
/// WHY a table made and dropped: a renamed column makes SQLite write every text of the views and the triggers in
/// single quotes (it reads them all then), and no statement does only that
const WRITE_TEXTS_AS_TEXTS: &str = "CREATE TABLE main.\"ozden db texts\" (a); \
     ALTER TABLE main.\"ozden db texts\" RENAME COLUMN a TO b; \
     DROP TABLE main.\"ozden db texts\"";

/// While it is there, a name in double quotes of a statement made by it must be one
pub(crate) struct QuotedNames<'a> {
    conn: &'a Connection,
    /// The rule of SQLite as it is now
    is_text: Cell<bool>,
}

impl<'a> QuotedNames<'a> {
    pub(crate) fn of(conn: &'a Connection) -> Self {
        let names = Self {
            conn,
            is_text: Cell::new(true),
        };
        names.read_as_texts(false);
        names
    }

    pub(crate) fn prepare(&self, sql: &str) -> rusqlite::Result<Statement<'a>> {
        let made = self.next(|| self.conn.prepare(sql).map(Some))?;
        made.ok_or(Error::InvalidQuery)
    }

    /// The statement read() makes (the next one of a batch). When it fails on a name that would be a text, a view or a
    /// trigger may have that text: it is made once more with the rule they were made for. WHY that rule stays until the
    /// next one: SQLite reads a statement again at its first row when the rule changed after it was made
    pub(crate) fn next(
        &self,
        mut read: impl FnMut() -> rusqlite::Result<Option<Statement<'a>>>,
    ) -> rusqlite::Result<Option<Statement<'a>>> {
        self.read_as_texts(false);
        let made = read();
        if !made.as_ref().is_err_and(is_about_text) {
            return made;
        }
        self.read_as_texts(true);
        let made = read()?;
        if let Some(sql) = made.as_ref().and_then(Statement::expanded_sql) {
            self.check_names(&sql)?;
        }
        Ok(made)
    }

    /// WHY in other quotes: SQLite reads `a name` as a text under no rule
    fn check_names(&self, sql: &str) -> rusqlite::Result<()> {
        match self.conn.prepare(&in_back_quotes(sql)) {
            Ok(_) => Ok(()),
            Err(error) => Err(as_written(error, sql)),
        }
    }

    /// work runs a statement that is made. WHY more for an ALTER TABLE: it reads the views and the triggers while it
    /// runs, and stops at a text of one. With the rule of texts it would go on, but a column another view uses would go
    /// with no error, and its name would be a text there for ever. So their texts are written as texts first; before a
    /// new name that one of them has as a text too ("active" of a view would be the new column, without a word)
    pub(crate) fn run<T>(
        &self,
        sql: &str,
        mut work: impl FnMut() -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let is_alter = first_word(sql).eq_ignore_ascii_case("ALTER");
        if !is_alter || !self.has_text_named_in(sql)? {
            let done = work();
            if !is_alter || !done.as_ref().is_err_and(is_about_text) {
                return done;
            }
        }
        self.conn.execute_batch("SAVEPOINT texts")?;
        self.read_as_texts(true);
        let written = self.conn.execute_batch(WRITE_TEXTS_AS_TEXTS);
        self.read_as_texts(false);
        let done = written.and_then(|()| work());
        if done.is_err() {
            self.conn.execute_batch("ROLLBACK TO texts")?;
        }
        self.conn.execute_batch("RELEASE texts")?;
        done
    }

    /// true: a view or a trigger has a name in double quotes that is in sql too (a column of it, or a text)
    fn has_text_named_in(&self, sql: &str) -> rusqlite::Result<bool> {
        let sql = sql.to_lowercase();
        let mut read = self.conn.prepare(
            "SELECT sql FROM main.sqlite_schema WHERE type IN ('view', 'trigger') AND sql LIKE '%\"%'",
        )?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let made: String = row.get(0)?;
            let names = names_in_double_quotes(&made.to_lowercase());
            if names.iter().any(|name| has_name(&sql, name)) {
                return Ok(true);
            }
        }
        Ok(false)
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

/// An error about a name that would be read as a text
fn is_about_text(error: &Error) -> bool {
    let text = error.to_string();
    text.contains(NO_COLUMN) && text.contains(HINT)
}

/// The error of a name written in back quotes, as SQLite says it of the name the person wrote in double quotes
fn as_written(error: Error, sql: &str) -> Error {
    let Error::SqlInputError {
        error,
        msg,
        sql: tried,
        offset,
    } = error
    else {
        return error;
    };
    let written = msg
        .strip_prefix(NO_COLUMN)
        .map(quote)
        .filter(|name| sql.contains(name));
    Error::SqlInputError {
        error,
        msg: written.map_or(msg, |name| format!("{NO_COLUMN}{name}{HINT}")),
        sql: tried,
        offset,
    }
}

/// The statement with each name in double quotes written in back quotes
fn in_back_quotes(sql: &str) -> String {
    let mut written = String::with_capacity(sql.len());
    for part in parts_of(sql) {
        match name_of(part) {
            Some(name) => written.push_str(&format!("`{}`", name.replace('`', "``"))),
            None => written.push_str(part),
        }
    }
    written
}

fn names_in_double_quotes(sql: &str) -> Vec<String> {
    parts_of(sql).into_iter().filter_map(name_of).collect()
}

/// true: the name is a word of sql (one with another letter in it, as a space: it is there)
fn has_name(sql: &str, name: &str) -> bool {
    let is_of_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    match name.chars().all(is_of_word) {
        true => {
            !name.is_empty()
                && sql
                    .split(|letter| !is_of_word(letter))
                    .any(|word| word == name)
        }
        false => sql.contains(name),
    }
}

/// a"b of "a""b"
fn name_of(part: &str) -> Option<String> {
    let name = part.strip_prefix('"')?.strip_suffix('"')?;
    Some(name.replace("\"\"", "\""))
}

/// Each text, name in quotes and comment as one part; any other letter alone
fn parts_of(sql: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = sql;
    while let Some(first) = rest.chars().next() {
        let length = match first {
            '"' | '\'' | '`' => quoted_length(rest, first),
            '[' => rest.find(']').map_or(rest.len(), |end| end + 1),
            '-' if rest.starts_with("--") => rest.find('\n').unwrap_or(rest.len()),
            '/' if rest.starts_with("/*") => rest[2..].find("*/").map_or(rest.len(), |end| end + 4),
            _ => first.len_utf8(),
        };
        let (part, after) = rest.split_at(length);
        parts.push(part);
        rest = after;
    }
    parts
}

/// The length of a text or a name in quotes at the start of sql (a quote in it is written twice)
fn quoted_length(sql: &str, quote: char) -> usize {
    let mut letters = sql.char_indices().skip(1).peekable();
    while let Some((place, letter)) = letters.next() {
        if letter == quote && letters.next_if(|(_, next)| *next == quote).is_none() {
            return place + 1;
        }
    }
    sql.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_name_in_double_quotes_gets_other_quotes() {
        for (sql, written) in [
            ("SELECT \"a b\", 'c \"d\"'", "SELECT `a b`, 'c \"d\"'"),
            ("\"a \"\"b\"\" `c\"", "`a \"b\" ``c`"),
            (
                "[\"a\"] `\"b\"` 'it''s \"c\"' \"d\"",
                "[\"a\"] `\"b\"` 'it''s \"c\"' `d`",
            ),
            (
                "-- \"a\"\n\"b\" /* \"c\" */ \"d\"",
                "-- \"a\"\n`b` /* \"c\" */ `d`",
            ),
            ("\"ğ\" = 'ş' -- \"", "`ğ` = 'ş' -- \""),
            ("\"open", "\"open"),
            ("/* open \"a\"", "/* open \"a\""),
        ] {
            assert_eq!(in_back_quotes(sql), written);
        }
    }

    #[test]
    fn the_rule_is_back_at_the_end() {
        let conn = Connection::open_in_memory().unwrap();
        let read = "SELECT \"a text\"";
        let error = QuotedNames::of(&conn)
            .prepare(read)
            .map(|_| ())
            .unwrap_err();
        assert!(is_about_text(&error), "{error}");
        assert!(error.to_string().contains("\"a text\""), "{error}");
        assert!(conn.prepare(read).is_ok());
    }
}
