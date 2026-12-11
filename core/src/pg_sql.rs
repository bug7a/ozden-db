// Bismillah
//
// pg_sql.rs - Ozden DB v0.4
// THE SQL TEXT OF POSTGRESQL, read as PostgreSQL reads it: a text '...' (a quote written twice; E'...' with its
// backslashes), a name "...", a text between dollars ($$...$$, $tag$...$tag$), a comment -- or /* */ (one in
// another too). The SQL tab runs its statements one by one (a ";" in the body of a function of SQL, BEGIN ATOMIC ...
// END, is not an end, as psql reads it), the field of the condition never runs a second one, and an export runs one
// statement that reads.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::DbResult;

// WHY a list: DECLARE CURSOR, which streams the rows of an export, takes only these
const READING_WORDS: &[&str] = &["SELECT", "WITH", "TABLE", "VALUES", "("];

/// The statements of a text in their order, each without the ";" after it (a part of only spaces and comments is
/// left out)
pub(crate) fn split_statements(sql: &str) -> Vec<&str> {
    let mut statements = Vec::new();
    let mut start = 0;
    let mut has_code = false;
    let mut depths = Depths::default();
    let mut scanner = Scanner::new(sql);
    while let Some(piece) = scanner.next_piece() {
        match piece {
            Piece::Separator(_) if depths.is_open() => {}
            Piece::Separator(at) => {
                if has_code {
                    statements.push(sql[start..at].trim());
                }
                start = at + 1;
                has_code = false;
                depths = Depths::default();
            }
            Piece::Word(from, to) => {
                has_code = true;
                depths.read_word(&sql[from..to]);
            }
            Piece::Code(at) => {
                has_code = true;
                depths.read_code(sql.as_bytes()[at]);
            }
            Piece::Comment => {}
        }
    }
    if has_code {
        statements.push(sql[start..].trim());
    }
    statements
}

/// Where a ";" does not end a statement, as psql reads it: in parentheses, and in the body of a function or a
/// procedure of SQL (CREATE [OR REPLACE] FUNCTION | PROCEDURE ... BEGIN ATOMIC ...; ...; END, a CASE ... END in it)
#[derive(Default)]
struct Depths {
    /// The words of the statement read so far, and the first letter of the first four when it is one of CREATE, OR,
    /// REPLACE, FUNCTION, PROCEDURE
    words: usize,
    starts: [u8; 4],
    begins: usize,
    parens: usize,
}

impl Depths {
    fn is_open(&self) -> bool {
        self.begins > 0 || self.parens > 0
    }

    fn read_code(&mut self, byte: u8) {
        match byte {
            b'(' => self.parens += 1,
            b')' => self.parens = self.parens.saturating_sub(1),
            _ => {}
        }
    }

    fn read_word(&mut self, word: &str) {
        let word = word.to_ascii_lowercase();
        let is_start_word = matches!(
            word.as_str(),
            "create" | "or" | "replace" | "function" | "procedure"
        );
        if self.words < self.starts.len() && is_start_word {
            self.starts[self.words] = word.as_bytes()[0];
        }
        self.words += 1;
        if !self.makes_routine() || self.parens > 0 {
            return;
        }
        match word.as_str() {
            "begin" => self.begins += 1,
            // WHY only in a body: a CASE ends with an END too
            "case" if self.begins > 0 => self.begins += 1,
            "end" => self.begins = self.begins.saturating_sub(1),
            _ => {}
        }
    }

    /// CREATE FUNCTION, CREATE PROCEDURE, CREATE OR REPLACE FUNCTION, CREATE OR REPLACE PROCEDURE
    fn makes_routine(&self) -> bool {
        let [create, second, third, fourth] = self.starts;
        let is_routine = |letter: u8| letter == b'f' || letter == b'p';
        create == b'c'
            && (is_routine(second) || (second == b'o' && third == b'r' && is_routine(fourth)))
    }
}

/// The first word of a statement, after its spaces and comments (one in another too), in capitals; "(" for a SELECT in
/// parentheses
pub(crate) fn first_word(sql: &str) -> String {
    let mut scanner = Scanner::new(sql);
    match scanner.next_code() {
        Some(Piece::Word(from, to)) => sql[from..to].to_ascii_uppercase(),
        Some(Piece::Code(at)) if sql.as_bytes()[at] == b'(' => "(".to_string(),
        _ => String::new(),
    }
}

/// The statement an EXPLAIN runs: EXPLAIN ANALYZE [VERBOSE] ..., EXPLAIN (ANALYZE, BUFFERS) ... (not ANALYZE false).
/// None: the statement is no EXPLAIN that runs one. WHY: EXPLAIN ANALYZE DELETE FROM t deletes the rows it plans
pub(crate) fn analyzed_statement(sql: &str) -> Option<&str> {
    let mut scanner = Scanner::new(sql);
    let word_of = |piece: &Piece| match piece {
        Piece::Word(from, to) => sql[*from..*to].to_ascii_uppercase(),
        _ => String::new(),
    };
    if word_of(&scanner.next_code()?) != "EXPLAIN" {
        return None;
    }
    let next = scanner.next_code()?;
    if matches!(next, Piece::Code(at) if sql.as_bytes()[at] == b'(') {
        return options_analyze(&mut scanner, sql).then(|| &sql[scanner.at.min(sql.len())..]);
    }
    if !ANALYZE_WORDS.contains(&word_of(&next).as_str()) {
        return None;
    }
    let after_analyze = scanner.at;
    match scanner.next_code() {
        Some(piece) if word_of(&piece) == "VERBOSE" => Some(&sql[scanner.at.min(sql.len())..]),
        _ => Some(&sql[after_analyze..]),
    }
}

const ANALYZE_WORDS: &[&str] = &["ANALYZE", "ANALYSE"];
const FALSE_WORDS: &[&str] = &["FALSE", "OFF", "0"];

/// The options of an EXPLAIN ( ... ) up to their ")": true when ANALYZE is one of them, and not set false
fn options_analyze(scanner: &mut Scanner, sql: &str) -> bool {
    let mut analyzes = false;
    let mut previous = String::new();
    while let Some(piece) = scanner.next_code() {
        let word = match piece {
            Piece::Code(at) if sql.as_bytes()[at] == b')' => return analyzes,
            Piece::Word(from, to) => sql[from..to].to_ascii_uppercase(),
            _ => String::new(),
        };
        if ANALYZE_WORDS.contains(&word.as_str()) {
            analyzes = true;
        }
        if ANALYZE_WORDS.contains(&previous.as_str()) && FALSE_WORDS.contains(&word.as_str()) {
            analyzes = false;
        }
        previous = word;
    }
    false
}

/// The condition of the rows of a table (the text after WHERE) is one expression: a ";" would end the SELECT
pub(crate) fn check_condition(condition: &str) -> DbResult<()> {
    if has_end(condition) {
        return Err("The condition is one expression: it can not have a \";\" in it.".to_string());
    }
    Ok(())
}

/// The condition without its line comments (-- to the end of their line), each one a space. WHY: the field of the
/// condition is one line, so a comment in it would swallow a condition put after it (Filter by this value)
pub(crate) fn without_line_comments(condition: &str) -> String {
    let bytes = condition.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut scanner = Scanner::new(condition);
    let mut start = 0;
    while let Some(piece) = scanner.next_piece() {
        // WHY min: a backslash at the very end of an E'...' text steps past the end
        let end = scanner.at.min(bytes.len());
        let part = &bytes[start..end];
        if matches!(piece, Piece::Comment) && part.starts_with(b"--") {
            out.push(b' ');
        } else {
            out.extend_from_slice(part);
        }
        start = end;
    }
    // WHY it is always UTF-8: a comment starts with "-" and ends after a new line or at the end
    String::from_utf8(out).unwrap_or_else(|_| condition.to_string())
}

/// The one statement of a query that reads rows, without its ";" (an export runs it again)
pub(crate) fn one_statement(sql: &str) -> DbResult<&str> {
    let statements = split_statements(sql);
    let [statement] = statements.as_slice() else {
        if statements.is_empty() {
            return Err("There is no statement to run.".to_string());
        }
        return Err(
            "An export runs one statement: run the one that gives the rows alone.".to_string(),
        );
    };
    let word = first_word(statement).to_uppercase();
    if !READING_WORDS.contains(&word.as_str()) {
        return Err(format!(
            "An export runs a statement that reads rows (SELECT, WITH, TABLE, VALUES), not {word}."
        ));
    }
    Ok(statement)
}

/// A ";" outside a text, a name and a comment, even with nothing after it
fn has_end(sql: &str) -> bool {
    let mut scanner = Scanner::new(sql);
    while let Some(piece) = scanner.next_piece() {
        if let Piece::Separator(_) = piece {
            return true;
        }
    }
    false
}

enum Piece {
    /// A ";" at this byte
    Separator(usize),
    /// A word (a name, a key word, a number) from its first byte to the byte after it
    Word(usize, usize),
    /// Other code (a sign, a text, a quoted name) that starts at this byte
    Code(usize),
    Comment,
}

struct Scanner<'a> {
    sql: &'a str,
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Scanner<'a> {
    fn new(sql: &'a str) -> Self {
        Self {
            sql,
            bytes: sql.as_bytes(),
            at: 0,
        }
    }

    fn peek(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.at + ahead).copied()
    }

    /// The next piece that is not a comment or a space
    fn next_code(&mut self) -> Option<Piece> {
        loop {
            let piece = self.next_piece()?;
            if !matches!(piece, Piece::Comment) {
                return Some(piece);
            }
        }
    }

    /// The next piece: a ";", a word, another part of code (a text, a name...) or a comment; None at the end
    fn next_piece(&mut self) -> Option<Piece> {
        let byte = self.peek(0)?;
        let start = self.at;
        self.at += 1;
        if is_name_byte(byte) {
            // WHY "$" in it: a name of PostgreSQL may have one after its first letter (a$b)
            while self
                .peek(0)
                .is_some_and(|next| is_name_byte(next) || next == b'$')
            {
                self.at += 1;
            }
            return Some(Piece::Word(start, self.at));
        }
        match byte {
            b';' => return Some(Piece::Separator(start)),
            b'-' if self.peek(0) == Some(b'-') => {
                self.skip_line();
                return Some(Piece::Comment);
            }
            b'/' if self.peek(0) == Some(b'*') => {
                self.skip_block();
                return Some(Piece::Comment);
            }
            b'\'' => self.skip_text(self.is_escape_text(start)),
            b'"' => self.skip_to(b'"'),
            b'$' => self.skip_dollar_text(start),
            _ if byte.is_ascii_whitespace() => return Some(Piece::Comment),
            _ => {}
        }
        Some(Piece::Code(start))
    }

    // WHY the letter before: E'...' keeps its backslashes as escapes, a word that ends with an E does not
    fn is_escape_text(&self, quote: usize) -> bool {
        if quote == 0 || !matches!(self.bytes[quote - 1], b'E' | b'e') {
            return false;
        }
        quote < 2 || !is_name_byte(self.bytes[quote - 2])
    }

    fn skip_text(&mut self, has_escapes: bool) {
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            if has_escapes && byte == b'\\' {
                self.at += 1;
                continue;
            }
            if byte == b'\'' {
                // WHY: a quote written twice is a quote in the text
                if self.peek(0) == Some(b'\'') {
                    self.at += 1;
                    continue;
                }
                return;
            }
        }
    }

    fn skip_to(&mut self, end: u8) {
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            if byte == end {
                // WHY: a quote written twice is a quote in the name
                if self.peek(0) == Some(end) {
                    self.at += 1;
                    continue;
                }
                return;
            }
        }
    }

    /// $$...$$ or $tag$...$tag$; a "$" of a name (a$b) or of a parameter ($1) is code
    fn skip_dollar_text(&mut self, dollar: usize) {
        if dollar > 0 && is_name_byte(self.bytes[dollar - 1]) {
            return;
        }
        let rest = &self.sql[self.at..];
        let Some(tag_end) = rest.find('$') else {
            return;
        };
        let tag = &rest[..tag_end];
        let is_tag = tag.is_empty()
            || (tag.bytes().all(is_name_byte) && !tag.as_bytes()[0].is_ascii_digit());
        if !is_tag {
            return;
        }
        let opening = format!("${tag}$");
        let body = self.at + tag_end + 1;
        match self.sql[body..].find(&opening) {
            Some(end) => self.at = body + end + opening.len(),
            None => self.at = self.bytes.len(),
        }
    }

    // WHY "\r" too: PostgreSQL ends a line there, so "-- a\rSELECT 2" is a comment and a statement
    fn skip_line(&mut self) {
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            if byte == b'\n' || byte == b'\r' {
                return;
            }
        }
    }

    // WHY a depth: a comment of PostgreSQL may hold another one
    fn skip_block(&mut self) {
        self.at += 1;
        let mut depth = 1;
        while let Some(byte) = self.peek(0) {
            if byte == b'/' && self.peek(1) == Some(b'*') {
                depth += 1;
                self.at += 2;
                continue;
            }
            if byte == b'*' && self.peek(1) == Some(b'/') {
                depth -= 1;
                self.at += 2;
                if depth == 0 {
                    return;
                }
                continue;
            }
            self.at += 1;
        }
    }
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

#[cfg(test)]
mod tests {
    use super::{
        analyzed_statement, check_condition, first_word, one_statement, split_statements,
        without_line_comments,
    };

    #[test]
    fn the_statements_are_split_as_postgresql_reads_them() {
        let sql = "SELECT 1; INSERT INTO t VALUES ('a;b', \"x;y\");\n-- a note; here\nSELECT E'it\\'s; one';";
        assert_eq!(
            split_statements(sql),
            vec![
                "SELECT 1",
                "INSERT INTO t VALUES ('a;b', \"x;y\")",
                "-- a note; here\nSELECT E'it\\'s; one'"
            ]
        );
        let function = "CREATE FUNCTION f() RETURNS int AS $body$ SELECT 1; $body$ LANGUAGE sql; SELECT $$a;b$$";
        assert_eq!(split_statements(function).len(), 2);
        assert_eq!(
            split_statements("/* one /* in another; */ still; */ SELECT 2"),
            vec!["/* one /* in another; */ still; */ SELECT 2"]
        );
        assert_eq!(
            split_statements("SELECT 'it''s; one'; -- only a comment"),
            vec!["SELECT 'it''s; one'"]
        );
        assert_eq!(
            split_statements("SELECT a$b; SELECT $1"),
            vec!["SELECT a$b", "SELECT $1"]
        );
        assert!(split_statements(" ; -- \n ; ").is_empty());
        assert_eq!(
            split_statements("SELECT 1; -- a note\rSELECT 2;\rSELECT 3"),
            vec!["SELECT 1", "-- a note\rSELECT 2", "SELECT 3"]
        );
    }

    #[test]
    fn a_body_of_sql_is_one_statement() {
        let atomic = "CREATE FUNCTION two() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT CASE WHEN true \
                      THEN 2 END; END";
        assert_eq!(
            split_statements(&format!("{atomic}; SELECT two(); DELETE FROM t")),
            vec![atomic, "SELECT two()", "DELETE FROM t"]
        );
        let replace = "create or replace procedure p() begin atomic insert into t values (1); end";
        assert_eq!(
            split_statements(&format!("{replace};BEGIN; END;")),
            vec![replace, "BEGIN", "END"]
        );
        assert_eq!(
            split_statements("SELECT (1; 2); SELECT 3").len(),
            2,
            "a \";\" in parentheses is no end, as psql reads it"
        );
        assert_eq!(split_statements("BEGIN; SELECT 1; END").len(), 3);
    }

    #[test]
    fn the_first_word_comes_after_the_comments() {
        assert_eq!(first_word("/* a /* b; */ c */ DELETE FROM t"), "DELETE");
        assert_eq!(first_word("-- x\r commit"), "COMMIT");
        assert_eq!(first_word(" (SELECT 1)"), "(");
        assert_eq!(first_word("  "), "");
    }

    #[test]
    fn an_explain_that_runs_its_statement_is_found() {
        assert_eq!(
            analyzed_statement("EXPLAIN ANALYZE DELETE FROM t").map(str::trim),
            Some("DELETE FROM t")
        );
        assert_eq!(
            analyzed_statement("explain analyse verbose update t set n = 1").map(str::trim),
            Some("update t set n = 1")
        );
        assert_eq!(
            analyzed_statement("EXPLAIN (BUFFERS, ANALYZE) /* x */ DELETE FROM t").map(str::trim),
            Some("/* x */ DELETE FROM t")
        );
        assert_eq!(
            analyzed_statement("EXPLAIN (ANALYZE true) DELETE FROM t").map(str::trim),
            Some("DELETE FROM t")
        );
        assert_eq!(
            analyzed_statement("EXPLAIN (ANALYZE false) DELETE FROM t"),
            None
        );
        assert_eq!(
            analyzed_statement("EXPLAIN (ANALYZE 0, COSTS) DELETE FROM t"),
            None
        );
        assert_eq!(analyzed_statement("EXPLAIN DELETE FROM t"), None);
        assert_eq!(analyzed_statement("ANALYZE t"), None);
    }

    #[test]
    fn a_backslash_ends_a_standard_text() {
        // WHY: in a standard text a backslash is itself, so the quote after it ends the text and ";" is code
        assert!(check_condition("name = 'a\\'; DROP TABLE customers; --'").is_err());
        assert!(check_condition("name = 'a\\' OR id = 2").is_ok());
        assert!(check_condition("name = E'a\\'; still a text'").is_ok());
    }

    #[test]
    fn a_condition_is_one_expression() {
        assert!(check_condition("").is_ok());
        assert!(check_condition("city = 'İzmir' AND email IS NOT NULL").is_ok());
        assert!(check_condition("note = 'a;b' OR \"odd;name\" = 1 OR body = $$x;y$$").is_ok());
        assert!(check_condition("id = 5 -- the fifth; not this").is_ok());
        assert!(check_condition("id = 5 /* a; b */").is_ok());
        assert!(check_condition("1 = 1; DROP TABLE customers").is_err());
        assert!(check_condition("id = 5;").is_err());
        assert!(check_condition("id = 5 -- a comment\n; DROP TABLE customers").is_err());
    }

    #[test]
    fn an_export_runs_one_statement_that_reads() {
        assert_eq!(one_statement("SELECT 1;  \n"), Ok("SELECT 1"));
        assert!(one_statement("SELECT 1; DELETE FROM t").is_err());
        assert!(one_statement(" ;; ").is_err());
        assert!(one_statement("-- the cities\nWITH c AS (SELECT 1) SELECT * FROM c").is_ok());
        assert!(one_statement("DELETE FROM customers").is_err());
        assert!(one_statement("SHOW server_version").is_err());
        assert_eq!(
            split_statements("DELETE FROM t WHERE note = 'a;b';").len(),
            1
        );
        assert_eq!(split_statements("SELECT 1; SELECT 2").len(), 2);
    }

    #[test]
    fn the_line_comments_of_a_condition_go() {
        assert_eq!(without_line_comments("id > 5 -- big ones"), "id > 5  ");
        assert_eq!(without_line_comments("id > 5--big"), "id > 5 ");
        assert_eq!(without_line_comments("flags # 2 = 3"), "flags # 2 = 3");
        assert_eq!(
            without_line_comments("note = '-- a' OR \"b -- c\" = $$--$$ /* -- d */ AND 1"),
            "note = '-- a' OR \"b -- c\" = $$--$$ /* -- d */ AND 1"
        );
        assert_eq!(
            without_line_comments("a = 1 -- x\nAND b = 2"),
            "a = 1  AND b = 2"
        );
        assert_eq!(
            without_line_comments("city = 'İzmir' -- ş"),
            "city = 'İzmir'  "
        );
        assert_eq!(without_line_comments("note = E'a\\"), "note = E'a\\");
    }
}
