// Bismillah
//
// sql.rs - Ozden DB v0.3
// Checks of a piece of SQL that every driver shares.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::DbResult;
use std::iter::Peekable;
use std::str::Chars;

/// The condition of the rows of a table (the text after WHERE) is one expression. A ";" outside a text, a name or a
/// comment would end the SELECT and start another statement: the field of the condition must never run one.
pub fn check_condition(condition: &str) -> DbResult<()> {
    if has_separator(condition) {
        return Err("The condition is one expression: it can not have a \";\" in it.".to_string());
    }
    Ok(())
}

/// The condition without its line comments (# and "-- " to the end of their line), each one a space. WHY: the field
/// of the condition is one line, so a comment in it would swallow a condition put after it (Filter by this value)
pub fn without_line_comments(condition: &str) -> String {
    let mut out = String::with_capacity(condition.len());
    let mut letters = condition.chars().peekable();
    while let Some(letter) = letters.next() {
        let is_line_comment_start = letter == '#' || (letter == '-' && is_line_comment(&letters));
        if is_line_comment_start {
            skip_line(&mut letters);
            out.push(' ');
            continue;
        }
        out.push(letter);
        if matches!(letter, '\'' | '"' | '`') {
            copy_quoted(&mut letters, letter, &mut out);
        } else if letter == '/' && is_block_comment(&letters) {
            copy_block(&mut letters, &mut out);
        }
    }
    out
}

/// The one statement of a query, without the ";" at its end. An export runs its query again, so it must be one
/// statement (a second one could change data).
pub fn one_statement(sql: &str) -> DbResult<&str> {
    if !has_code(sql) {
        return Err("There is no statement to run.".to_string());
    }
    let Some(statement) = the_one_statement(sql) else {
        return Err(
            "An export runs one statement: run the one that gives the rows alone.".to_string(),
        );
    };
    let word = first_word(statement).to_uppercase();
    if !READING_WORDS.contains(&word.as_str()) {
        return Err(format!(
            "An export runs a statement that reads rows (SELECT, SHOW...), not {word}."
        ));
    }
    Ok(statement)
}

/// true: the text is one statement (its ";" at the end does not count, nor a comment after it)
pub fn is_one_statement(sql: &str) -> bool {
    the_one_statement(sql).is_some()
}

/// The statement of a text of one, without the ";" and the spaces and comments after it ("SELECT 1; -- all" is
/// "SELECT 1"). None: no statement, or more than one
fn the_one_statement(sql: &str) -> Option<&str> {
    let (first, rest) = split_at_first_end(sql);
    if !has_code(first) || rest.is_some_and(has_code) {
        return None;
    }
    Some(first.trim())
}

/// The text before its first ";" outside a text, a name or a comment, and the text after it (None: it has none)
fn split_at_first_end(sql: &str) -> (&str, Option<&str>) {
    for (at, _) in sql.match_indices(';') {
        // WHY the text up to it: a ";" in a text or a comment leaves the scan inside them
        if has_separator(&sql[..=at]) {
            return (&sql[..at], Some(&sql[at + 1..]));
        }
    }
    (sql, None)
}

/// true: the text has more than spaces, comments and ";"
fn has_code(sql: &str) -> bool {
    let mut letters = sql.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '#' => skip_line(&mut letters),
            '-' if is_line_comment(&letters) => skip_line(&mut letters),
            '/' if is_block_comment(&letters) => skip_block(&mut letters),
            ';' => {}
            _ if letter.is_whitespace() || letter == BYTE_ORDER_MARK => {}
            _ => return true,
        }
    }
    false
}

// WHY a space: a text copied from a file may start with it (SQLite reads it as a space)
const BYTE_ORDER_MARK: char = '\u{feff}';

// WHY a list: a statement that changes the structure (DROP, ALTER) ends the read-only transaction of an export and
// runs; one that changes rows fails in it
const READING_WORDS: &[&str] = &[
    "SELECT", "WITH", "SHOW", "DESC", "DESCRIBE", "EXPLAIN", "TABLE", "VALUES", "(",
];

/// The first word of a statement, after its spaces and comments ("(" for a SELECT in parentheses)
pub(crate) fn first_word(sql: &str) -> String {
    let text = from_first_word(sql);
    if text.starts_with('(') {
        return "(".to_string();
    }
    text.chars()
        .take_while(|letter| letter.is_alphanumeric() || *letter == '_')
        .collect()
}

/// A statement without the spaces and the comments before it
pub(crate) fn from_first_word(sql: &str) -> String {
    let mut letters = sql.chars().peekable();
    while let Some(&letter) = letters.peek() {
        if letter.is_whitespace() || letter == BYTE_ORDER_MARK {
            letters.next();
            continue;
        }
        if letter == '#' {
            skip_line(&mut letters);
            continue;
        }
        let mut after = letters.clone();
        after.next();
        // WHY also without a space after it: PostgreSQL and SQLite read "--x" as a comment, and no statement of any
        // kind starts with a minus
        if letter == '-' && after.peek() == Some(&'-') {
            skip_line(&mut letters);
            continue;
        }
        if letter == '/' && is_block_comment(&after) {
            letters.next();
            skip_block(&mut letters);
            continue;
        }
        break;
    }
    letters.collect()
}

/// A ";" outside a text, a name or a comment
fn has_separator(sql: &str) -> bool {
    let mut letters = sql.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\'' | '"' | '`' => skip_quoted(&mut letters, letter),
            '#' => skip_line(&mut letters),
            '-' if is_line_comment(&letters) => skip_line(&mut letters),
            '/' if is_block_comment(&letters) => skip_block(&mut letters),
            ';' => return true,
            _ => {}
        }
    }
    false
}

// WHY the space: "--" starts a comment only before a space ("5--3" is 5 minus -3, and a ";" after it is code)
fn is_line_comment(letters: &Peekable<Chars>) -> bool {
    let mut next = letters.clone();
    if next.next() != Some('-') {
        return false;
    }
    match next.next() {
        None => true,
        Some(letter) => letter.is_whitespace(),
    }
}

// WHY not "/*!": MySQL runs the code in it
fn is_block_comment(letters: &Peekable<Chars>) -> bool {
    let mut next = letters.clone();
    next.next() == Some('*') && next.next() != Some('!')
}

fn skip_quoted(letters: &mut Peekable<Chars>, quote: char) {
    while let Some(letter) = letters.next() {
        // WHY not in a name: a backslash escapes only in a text
        if letter == '\\' && quote != '`' {
            letters.next();
            continue;
        }
        if letter == quote {
            return;
        }
    }
}

// As skip_quoted, the letters copied into out
fn copy_quoted(letters: &mut Peekable<Chars>, quote: char, out: &mut String) {
    while let Some(letter) = letters.next() {
        out.push(letter);
        if letter == '\\' && quote != '`' {
            if let Some(escaped) = letters.next() {
                out.push(escaped);
            }
            continue;
        }
        if letter == quote {
            return;
        }
    }
}

// As skip_block, the letters copied into out
fn copy_block(letters: &mut Peekable<Chars>, out: &mut String) {
    if let Some(star) = letters.next() {
        out.push(star);
    }
    let mut previous = ' ';
    for letter in letters.by_ref() {
        out.push(letter);
        if previous == '*' && letter == '/' {
            return;
        }
        previous = letter;
    }
}

fn skip_line(letters: &mut Peekable<Chars>) {
    for letter in letters.by_ref() {
        if letter == '\n' {
            return;
        }
    }
}

fn skip_block(letters: &mut Peekable<Chars>) {
    letters.next();
    let mut previous = ' ';
    for letter in letters.by_ref() {
        if previous == '*' && letter == '/' {
            return;
        }
        previous = letter;
    }
}

#[cfg(test)]
mod tests {
    use super::{check_condition, is_one_statement, one_statement, without_line_comments};

    #[test]
    fn an_export_runs_one_statement() {
        assert_eq!(one_statement("SELECT 1;  \n"), Ok("SELECT 1"));
        assert_eq!(one_statement("SELECT ';' AS a"), Ok("SELECT ';' AS a"));
        assert!(one_statement("SELECT 1; DELETE FROM t").is_err());
        assert!(one_statement(" ;; ").is_err());
        assert!(one_statement("-- the cities\n/* all */ show tables").is_ok());
        assert!(one_statement("(SELECT 1) UNION (SELECT 2)").is_ok());
        assert!(one_statement("DROP TABLE customers").is_err());
        assert!(one_statement("/* x */ UPDATE customers SET name = ''").is_err());
        assert!(is_one_statement("DELETE FROM t WHERE note = 'a;b';"));
        assert!(!is_one_statement("SELECT 1; DELETE FROM t"));
        assert!(!is_one_statement(" ; "));
        assert!(is_one_statement("DELETE FROM t; -- every row\n/* yes */ ;"));
        assert!(!is_one_statement("DELETE FROM t; -- every row\nSELECT 1"));
        assert_eq!(one_statement("SELECT 1; # the end"), Ok("SELECT 1"));
        assert_eq!(one_statement("SELECT ';'; -- x"), Ok("SELECT ';'"));
        assert!(one_statement("-- only; a comment").is_err());
    }

    #[test]
    fn a_condition_is_accepted() {
        assert!(check_condition("").is_ok());
        assert!(check_condition("city = 'İzmir' AND email IS NOT NULL").is_ok());
        assert!(check_condition("note = 'a;b' OR `odd;name` = 1 OR title = \"x;y\"").is_ok());
        assert!(check_condition("id = 5 -- the fifth; not this").is_ok());
        assert!(check_condition("id = 5 # a comment; here").is_ok());
        assert!(check_condition("id = 5 /* a comment; here */ AND 1").is_ok());
        assert!(check_condition("note = 'it\\'s; fine'").is_ok());
        assert!(check_condition("note = 'it''s; fine'").is_ok());
    }

    #[test]
    fn the_line_comments_of_a_condition_go() {
        assert_eq!(without_line_comments("id > 5 -- big ones"), "id > 5  ");
        assert_eq!(without_line_comments("id > 5 # big ones"), "id > 5  ");
        assert_eq!(without_line_comments("id = 5--3"), "id = 5--3");
        assert_eq!(
            without_line_comments("note = '-- a; # b' OR `a -- b` = \"#\" /* -- c */ AND 1"),
            "note = '-- a; # b' OR `a -- b` = \"#\" /* -- c */ AND 1"
        );
        assert_eq!(
            without_line_comments("note = 'it\\'s -- x'"),
            "note = 'it\\'s -- x'"
        );
        assert_eq!(
            without_line_comments("a = 1 -- x\nAND b = 2"),
            "a = 1  AND b = 2"
        );
        assert_eq!(
            without_line_comments("city = 'İzmir' # ş"),
            "city = 'İzmir'  "
        );
    }

    #[test]
    fn a_second_statement_is_refused() {
        assert!(check_condition("1 = 1; DROP TABLE customers").is_err());
        assert!(check_condition("id = 5--3; DROP TABLE customers").is_err());
        assert!(check_condition("id = 5 /*! ; DROP TABLE customers */").is_err());
        assert!(check_condition("id = 5 -- a comment\n; DROP TABLE customers").is_err());
    }
}
