// Bismillah
//
// sql.rs - Ozden DB v0.1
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
    let mut letters = condition.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\'' | '"' | '`' => skip_quoted(&mut letters, letter),
            '#' => skip_line(&mut letters),
            '-' if is_line_comment(&letters) => skip_line(&mut letters),
            '/' if is_block_comment(&letters) => skip_block(&mut letters),
            ';' => {
                return Err(
                    "The condition is one expression: it can not have a \";\" in it.".to_string(),
                )
            }
            _ => {}
        }
    }
    Ok(())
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
    use super::check_condition;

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
    fn a_second_statement_is_refused() {
        assert!(check_condition("1 = 1; DROP TABLE customers").is_err());
        assert!(check_condition("id = 5--3; DROP TABLE customers").is_err());
        assert!(check_condition("id = 5 /*! ; DROP TABLE customers */").is_err());
        assert!(check_condition("id = 5 -- a comment\n; DROP TABLE customers").is_err());
    }
}
