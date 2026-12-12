// Bismillah
//
// sqlite_plan.rs - Ozden DB v0.4
// DOES A CHANGE FIND ITS ROWS BY A KEY? SQLite has no safe updates of its own, so the plan of an UPDATE or a DELETE is
// read before it runs: the table it changes must be found by a key or an index (SEARCH), else the person is asked.
// The plan names every table of the statement, so the name of the changed one is read from its text.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::sql::{first_word, from_first_word};
use rusqlite::{Connection, Statement};

// The first words of the statements that find the rows they change
const FINDING_WORDS: &[&str] = &["UPDATE", "DELETE", "WITH"];

/// The text of a statement without the empty statements before it (";; /* x */ ; UPDATE ...")
pub(crate) fn without_empty(sql: &str) -> String {
    let mut text = from_first_word(sql);
    while let Some(rest) = text.strip_prefix(';') {
        text = from_first_word(rest);
    }
    text
}

/// An UPDATE or a DELETE that finds its rows with no index (no WHERE on a key column, or none). text: the statement,
/// without_empty()
pub(crate) fn may_change_every_row(conn: &Connection, statement: &Statement, text: &str) -> bool {
    if statement.readonly() {
        return false;
    }
    let word = first_word(text).to_uppercase();
    if !FINDING_WORDS.contains(&word.as_str()) {
        return false;
    }
    // WHY true when it can not be read, here and below: it is asked, not run
    let target = match changed_table(text) {
        Changed::Table(target) => target,
        Changed::AddsRows => return false,
        Changed::Unknown => return true,
    };
    let Ok(steps) = read_plan(conn, text) else {
        return true;
    };
    // WHY the name: "UPDATE products ... FROM rates WHERE rates.id = 1" finds a row of rates by its key, and changes
    // every row of products. The plan of a view (changed by its INSTEAD OF trigger) has the names of its tables.
    let search = if is_view(conn, &target.table) {
        "SEARCH ".to_string()
    } else {
        format!("SEARCH {} USING ", target.shown)
    };
    !steps.iter().any(|step| step.starts_with(&search))
}

/// The lines of the plan of a statement out of its subqueries (Ex: "SEARCH products USING INTEGER PRIMARY KEY
/// (rowid=?)": by a key or an index, "SCAN products": every row)
fn read_plan(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<String>> {
    let mut explain = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
    let lines = explain.query_map([], |row| {
        Ok((row.get::<_, i64>(1)?, row.get::<_, String>(3)?))
    })?;
    Ok(lines
        .flatten()
        .filter(|(parent, _)| *parent == 0)
        .map(|(_, detail)| detail)
        .collect())
}

fn is_view(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM pragma_table_list WHERE name = ?1 COLLATE NOCASE AND type = 'view'",
        [name],
        |row| row.get::<_, i64>(0),
    )
    .is_ok_and(|count| count > 0)
}

/// The table a statement changes
#[derive(Debug, PartialEq)]
enum Changed {
    Table(Target),
    /// An INSERT (after a WITH): it adds rows, it finds none to change
    AddsRows,
    Unknown,
}

#[derive(Debug, PartialEq)]
struct Target {
    /// Its name, without its schema
    table: String,
    /// Its name in the plan: the alias, else the name as the statement has it ("main.products")
    shown: String,
}

#[derive(Debug, PartialEq)]
enum Token {
    /// A word of SQL or a name without quotes
    Word(String),
    /// A name in quotes: "a", `a`, [a] or 'a', without them
    Quoted(String),
    Sign(char),
}

impl Token {
    fn is_word(&self, word: &str) -> bool {
        matches!(self, Token::Word(text) if text.eq_ignore_ascii_case(word))
    }

    fn name(&self) -> Option<&str> {
        match self {
            Token::Word(text) | Token::Quoted(text) => Some(text),
            Token::Sign(_) => None,
        }
    }
}

// WHY out of every (...): the tables of a WITH are in them, and the statement itself comes after
fn changed_table(sql: &str) -> Changed {
    let mut depth = 0;
    let mut tokens = Vec::new();
    for token in read_tokens(sql) {
        match token {
            Token::Sign('(') => depth += 1,
            Token::Sign(')') => depth -= 1,
            token if depth == 0 => tokens.push(token),
            _ => {}
        }
    }
    let start = tokens.iter().position(|token| {
        ["UPDATE", "DELETE", "INSERT", "REPLACE"]
            .iter()
            .any(|word| token.is_word(word))
    });
    let Some(start) = start else {
        return Changed::Unknown;
    };
    let rest = &tokens[start + 1..];
    let target = if tokens[start].is_word("DELETE") {
        // FROM
        rest.get(1..)
    } else if tokens[start].is_word("UPDATE") {
        // OR IGNORE, OR REPLACE...
        let has_or = rest.first().is_some_and(|token| token.is_word("OR"));
        rest.get(if has_or { 2 } else { 0 }..)
    } else {
        return Changed::AddsRows;
    };
    match target.and_then(read_target) {
        Some(target) => Changed::Table(target),
        None => Changed::Unknown,
    }
}

/// "name", "schema.name", "name AS alias"
fn read_target(tokens: &[Token]) -> Option<Target> {
    let mut table = tokens.first()?.name()?.to_string();
    let mut shown = table.clone();
    let mut next = 1;
    if tokens.get(next) == Some(&Token::Sign('.')) {
        table = tokens.get(next + 1)?.name()?.to_string();
        shown = format!("{shown}.{table}");
        next += 2;
    }
    if tokens.get(next).is_some_and(|token| token.is_word("AS")) {
        shown = tokens.get(next + 1)?.name()?.to_string();
    }
    Some(Target { table, shown })
}

/// The words, the names in quotes and the signs of a statement, without its spaces and comments
fn read_tokens(sql: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut letters = sql.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            _ if letter.is_whitespace() => {}
            '-' if letters.peek() == Some(&'-') => {
                letters.by_ref().find(|next| *next == '\n');
            }
            '/' if letters.peek() == Some(&'*') => {
                letters.next();
                let mut previous = ' ';
                for next in letters.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            '"' | '`' | '\'' | '[' => {
                let end = if letter == '[' { ']' } else { letter };
                let mut name = String::new();
                while let Some(next) = letters.next() {
                    let is_end = next == end;
                    // a quote written twice is a quote of the name ([...] has none)
                    if is_end && (end == ']' || letters.next_if_eq(&end).is_none()) {
                        break;
                    }
                    name.push(next);
                }
                tokens.push(Token::Quoted(name));
            }
            _ if is_name_letter(letter) => {
                let mut word = String::from(letter);
                while let Some(next) = letters.next_if(|next| is_name_letter(*next)) {
                    word.push(next);
                }
                tokens.push(Token::Word(word));
            }
            _ => tokens.push(Token::Sign(letter)),
        }
    }
    tokens
}

fn is_name_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || letter == '$' || !letter.is_ascii()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changed_table_is_named_as_the_plan_names_it() {
        for (sql, table, shown) in [
            ("UPDATE products SET price = 1", "products", "products"),
            (
                "update or ignore Products set a = 1 from x",
                "Products",
                "Products",
            ),
            ("UPDATE main.products AS p SET a = 1", "products", "p"),
            ("UPDATE \"a \"\"b\"\"\" SET a = 1", "a \"b\"", "a \"b\""),
            (
                "DELETE FROM main.[the rows] WHERE a = 'UPDATE x'",
                "the rows",
                "main.the rows",
            ),
            ("-- UPDATE a\nDELETE /* FROM b */ FROM c", "c", "c"),
            (
                "WITH a(n) AS (DELETE FROM b), c AS (SELECT 1) DELETE FROM d AS e",
                "d",
                "e",
            ),
        ] {
            let target = Target {
                table: table.to_string(),
                shown: shown.to_string(),
            };
            assert_eq!(changed_table(sql), Changed::Table(target), "{sql}");
        }
        let adds = "WITH a AS (SELECT 1) INSERT INTO b SELECT * FROM a";
        assert_eq!(changed_table(adds), Changed::AddsRows);
        assert_eq!(
            changed_table("WITH a AS (SELECT 1) SELECT 1"),
            Changed::Unknown
        );
        assert_eq!(changed_table("UPDATE"), Changed::Unknown);
    }
}
