// Bismillah
//
// mysql_sql.rs - Ozden DB v0.4
// THE SQL TEXT OF MYSQL, read as the mysql client reads it: the statements of the SQL tab are sent one by one, so a
// Stop ends the run where it is (a SLEEP that ends with no error does not let the statements after it run) and
// DELIMITER changes the end of a statement. A text '...' or "..." (with its backslashes, unless the session has
// NO_BACKSLASH_ESCAPES), a name `...`, a comment # or "-- " or /* */ (/*! is code: MySQL runs it). A ";" in the body
// of a routine (CREATE PROCEDURE | FUNCTION | TRIGGER | EVENT ... BEGIN ...; ... END, MariaDB's BEGIN NOT ATOMIC) is
// no end: the server read it whole before, when the text went to it at once.
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::DbResult;

const DEFAULT_DELIMITER: &str = ";";
const DELIMITER_WORD: &str = "delimiter";
// The kinds of a CREATE whose body may hold statements
const ROUTINE_WORDS: &[&str] = &["procedure", "function", "trigger", "event"];
// END IF, END LOOP...: the end of a block whose start is not counted (IF is a function too, REPEAT a text function)
const UNCOUNTED_BLOCK_WORDS: &[&str] = &["if", "loop", "while", "repeat", "for"];

/// A text of statements, read one statement at a time (the mode of the backslashes may change after a statement)
#[derive(Clone)]
pub(crate) struct Script<'a> {
    sql: &'a str,
    at: usize,
    delimiter: String,
}

impl<'a> Script<'a> {
    pub(crate) fn new(sql: &'a str) -> Self {
        Self {
            sql,
            at: 0,
            delimiter: DEFAULT_DELIMITER.to_string(),
        }
    }

    /// The next statement, without its delimiter and its spaces; None: no statement is left. A DELIMITER line is read
    /// here, never sent. backslashes: false when the session reads a backslash in a text as itself
    pub(crate) fn next_statement(&mut self, backslashes: bool) -> DbResult<Option<&'a str>> {
        loop {
            let mut scanner = Scanner::new(self.sql, self.at, backslashes);
            let Some(first) = scanner.next_code(&self.delimiter) else {
                self.at = self.sql.len();
                return Ok(None);
            };
            if let Piece::Word(from, to) = first {
                if self.sql[from..to].eq_ignore_ascii_case(DELIMITER_WORD)
                    && self.is_command_end(to)
                {
                    self.read_delimiter(to)?;
                    continue;
                }
            }
            let start = first.start();
            let end = self.end_of_statement(&mut scanner, first);
            self.at = scanner.at;
            let statement = self.sql[start..end].trim();
            if !statement.is_empty() {
                return Ok(Some(statement));
            }
        }
    }

    /// true: a statement is left after the ones read (a DELIMITER without its new delimiter counts as one)
    pub(crate) fn has_more(&self, backslashes: bool) -> bool {
        let mut rest = self.clone();
        !matches!(rest.next_statement(backslashes), Ok(None))
    }

    // WHY the word must end there: DELIMITER is a command of the client, its argument on its line
    fn is_command_end(&self, after_word: usize) -> bool {
        self.sql
            .as_bytes()
            .get(after_word)
            .is_none_or(|byte| byte.is_ascii_whitespace())
    }

    /// DELIMITER // : the first word after it on its line is the new delimiter
    fn read_delimiter(&mut self, after_word: usize) -> DbResult<()> {
        let line_end = self.sql[after_word..]
            .find('\n')
            .map_or(self.sql.len(), |at| after_word + at);
        let delimiter = self.sql[after_word..line_end]
            .split_whitespace()
            .next()
            .unwrap_or("");
        if delimiter.is_empty() {
            return Err(
                "DELIMITER needs the new end of a statement after it on its line: DELIMITER //"
                    .to_string(),
            );
        }
        // WHY: the mysql client refuses it too (a backslash starts a command of its own)
        if delimiter.contains('\\') {
            return Err(format!(
                "A delimiter can not have a backslash in it: {delimiter}"
            ));
        }
        self.delimiter = delimiter.to_string();
        self.at = (line_end + 1).min(self.sql.len());
        Ok(())
    }

    /// The byte where the statement that starts with first ends (its delimiter, or the end of the text)
    fn end_of_statement(&self, scanner: &mut Scanner, first: Piece) -> usize {
        let is_default = self.delimiter == DEFAULT_DELIMITER;
        let mut body = Body::default();
        let mut piece = Some(first);
        while let Some(current) = piece {
            match current {
                Piece::End(at) => {
                    body.read_end();
                    // WHY only with ";": a delimiter of its own (DELIMITER //) is how a body is written for the client
                    if !is_default || !body.is_open() {
                        return at;
                    }
                }
                Piece::Word(from, to) => body.read_word(&self.sql[from..to]),
                Piece::Code(at) => body.read_code(self.sql.as_bytes()[at]),
                Piece::Comment => {}
            }
            piece = scanner.next_piece(&self.delimiter);
        }
        self.sql.len()
    }
}

/// The blocks a routine opened (BEGIN ... END, a CASE ... END in it): a ";" in them does not end the statement
#[derive(Default)]
struct Body {
    words: usize,
    first: String,
    previous: String,
    /// CREATE ... PROCEDURE | FUNCTION | TRIGGER | EVENT, or BEGIN NOT ATOMIC
    is_routine: bool,
    /// A "(" came before the kind of the CREATE: CREATE TABLE t (begin DATE...) makes no routine
    is_plain: bool,
    begins: usize,
    /// An END was read; the word after it says what it closes
    end_waits: bool,
}

impl Body {
    fn is_open(&self) -> bool {
        self.begins > 0
    }

    fn read_word(&mut self, word: &str) {
        let word = word.to_ascii_lowercase();
        if !self.closes_with(&word) {
            self.find_routine(&word);
            if self.is_routine {
                self.count(&word);
            }
        }
        if self.words == 0 {
            self.first = word.clone();
        }
        self.words += 1;
        self.previous = word;
    }

    fn read_code(&mut self, byte: u8) {
        self.close_waiting_end();
        // WHY not after CURRENT_USER: CREATE DEFINER = CURRENT_USER() PROCEDURE is a routine
        if byte == b'(' && !self.is_routine && self.previous != "current_user" {
            self.is_plain = true;
        }
    }

    fn read_end(&mut self) {
        self.close_waiting_end();
    }

    /// The word after an END: END IF, END LOOP... close nothing counted; END CASE closes a CASE; END lbl and an END
    /// alone close a BEGIN or a CASE. true: the word was read so
    fn closes_with(&mut self, word: &str) -> bool {
        if !self.end_waits {
            return false;
        }
        self.end_waits = false;
        if UNCOUNTED_BLOCK_WORDS.contains(&word) {
            return true;
        }
        self.begins = self.begins.saturating_sub(1);
        word == "case"
    }

    fn close_waiting_end(&mut self) {
        if self.end_waits {
            self.end_waits = false;
            self.begins = self.begins.saturating_sub(1);
        }
    }

    fn find_routine(&mut self, word: &str) {
        if self.is_routine {
            return;
        }
        let makes_routine =
            self.first == "create" && !self.is_plain && ROUTINE_WORDS.contains(&word);
        // MariaDB: BEGIN NOT ATOMIC ... END runs a block outside a routine (a BEGIN alone starts a transaction)
        let is_block =
            self.words == 2 && self.first == "begin" && self.previous == "not" && word == "atomic";
        if makes_routine {
            self.is_routine = true;
        }
        if is_block {
            self.is_routine = true;
            self.begins = 1;
        }
    }

    fn count(&mut self, word: &str) {
        match word {
            "begin" => self.begins += 1,
            // WHY only in a body: a CASE of an expression ends with an END too, a CASE of a body with END CASE
            "case" if self.begins > 0 => self.begins += 1,
            "end" if self.begins > 0 => self.end_waits = true,
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
enum Piece {
    /// The delimiter at this byte
    End(usize),
    /// A word (a name, a key word, a number) from its first byte to the byte after it
    Word(usize, usize),
    /// Other code (a sign, a text, a quoted name) that starts at this byte
    Code(usize),
    Comment,
}

impl Piece {
    fn start(&self) -> usize {
        match self {
            Piece::End(at) | Piece::Word(at, _) | Piece::Code(at) => *at,
            Piece::Comment => 0,
        }
    }
}

struct Scanner<'a> {
    bytes: &'a [u8],
    at: usize,
    backslashes: bool,
}

impl<'a> Scanner<'a> {
    fn new(sql: &'a str, at: usize, backslashes: bool) -> Self {
        Self {
            bytes: sql.as_bytes(),
            at,
            backslashes,
        }
    }

    fn peek(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.at + ahead).copied()
    }

    /// The next piece that is not a comment or a space
    fn next_code(&mut self, delimiter: &str) -> Option<Piece> {
        loop {
            let piece = self.next_piece(delimiter)?;
            if !matches!(piece, Piece::Comment) {
                return Some(piece);
            }
        }
    }

    /// The next piece: the delimiter, a word, another part of code or a comment; None at the end. WHY the delimiter
    /// first: the client looks for it before a text or a comment starts (DELIMITER $$ ... END$$)
    fn next_piece(&mut self, delimiter: &str) -> Option<Piece> {
        let byte = self.peek(0)?;
        let start = self.at;
        if self.bytes[start..].starts_with(delimiter.as_bytes()) {
            self.at += delimiter.len();
            return Some(Piece::End(start));
        }
        self.at += 1;
        if is_name_byte(byte) {
            // WHY the delimiter: END$$ after DELIMITER $$ is END and the end ("$" is a letter of a name)
            while self.peek(0).is_some_and(is_name_byte)
                && !self.bytes[self.at..].starts_with(delimiter.as_bytes())
            {
                self.at += 1;
            }
            return Some(Piece::Word(start, self.at));
        }
        match byte {
            b'#' => {
                self.skip_line();
                return Some(Piece::Comment);
            }
            // WHY a space or a control letter after "--": MySQL reads "5--3" as 5 minus -3
            b'-' if self.peek(0) == Some(b'-') && self.peek(1).is_none_or(|next| next <= b' ') => {
                self.skip_line();
                return Some(Piece::Comment);
            }
            // WHY not "/*!": MySQL runs the code in it
            b'/' if self.peek(0) == Some(b'*') && self.peek(1) != Some(b'!') => {
                self.skip_block();
                return Some(Piece::Comment);
            }
            b'\'' | b'"' => self.skip_quoted(byte, self.backslashes),
            b'`' => self.skip_quoted(byte, false),
            _ if byte.is_ascii_whitespace() => return Some(Piece::Comment),
            _ => {}
        }
        Some(Piece::Code(start))
    }

    fn skip_quoted(&mut self, quote: u8, has_escapes: bool) {
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            if has_escapes && byte == b'\\' {
                self.at = (self.at + 1).min(self.bytes.len());
                continue;
            }
            // WHY nothing for a quote written twice: it ends the text and starts it again at once
            if byte == quote {
                return;
            }
        }
    }

    fn skip_line(&mut self) {
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            if byte == b'\n' {
                return;
            }
        }
    }

    // WHY no depth: a comment of MySQL ends at the first "*/"
    fn skip_block(&mut self) {
        self.at += 1;
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            if byte == b'*' && self.peek(0) == Some(b'/') {
                self.at += 1;
                return;
            }
        }
    }
}

// WHY "$": a name of MySQL may have one (a$b), and the bytes of a letter that is not ASCII
fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

#[cfg(test)]
mod tests {
    use super::Script;

    fn statements(sql: &str, backslashes: bool) -> Vec<&str> {
        let mut script = Script::new(sql);
        let mut found = Vec::new();
        while let Some(statement) = script.next_statement(backslashes).unwrap() {
            found.push(statement);
        }
        found
    }

    #[test]
    fn the_statements_are_split_as_the_client_reads_them() {
        let sql = "SELECT 1; INSERT INTO t VALUES ('a;b', \"x;y\", `c;d`);\n-- a note; here\n# another; one\nSELECT 'it\\'s; one' /* a; b */;;\n  ";
        assert_eq!(
            statements(sql, true),
            vec![
                "SELECT 1",
                "INSERT INTO t VALUES ('a;b', \"x;y\", `c;d`)",
                "SELECT 'it\\'s; one' /* a; b */",
            ]
        );
        assert_eq!(
            statements("SELECT 5--3; SELECT 2", true),
            vec!["SELECT 5--3", "SELECT 2"]
        );
        assert_eq!(
            statements("/*!40101 SET NAMES utf8mb4 */;\nSELECT 'it''s; one'", true),
            vec!["/*!40101 SET NAMES utf8mb4 */", "SELECT 'it''s; one'"]
        );
        assert!(statements(" -- only a comment\n ;; ", true).is_empty());
    }

    #[test]
    fn a_backslash_follows_the_mode_of_the_session() {
        let sql = "SELECT 'a\\'; SELECT 2";
        assert_eq!(statements(sql, false), vec!["SELECT 'a\\'", "SELECT 2"]);
        assert_eq!(statements(sql, true), vec![sql]);
    }

    #[test]
    fn delimiter_changes_the_end_of_a_statement() {
        let sql = "-- a procedure\nDELIMITER //\nCREATE PROCEDURE p()\nBEGIN\n  SELECT 1;\n  SELECT 2;\nEND//\ndelimiter ;\nCALL p();\nDELIMITER $$\nSELECT 3$$ SELECT 'a$$b' END$$\r\nDELIMITER ;";
        assert_eq!(
            statements(sql, true),
            vec![
                "CREATE PROCEDURE p()\nBEGIN\n  SELECT 1;\n  SELECT 2;\nEND",
                "CALL p()",
                "SELECT 3",
                "SELECT 'a$$b' END",
            ]
        );
        let mut script = Script::new("SELECT 1;\nDELIMITER\nSELECT 2");
        assert_eq!(script.next_statement(true), Ok(Some("SELECT 1")));
        assert!(script.next_statement(true).is_err());
    }

    #[test]
    fn a_body_of_a_routine_is_one_statement() {
        let procedure = "CREATE DEFINER = CURRENT_USER() PROCEDURE p(n INT)\nBEGIN\n  DECLARE x INT DEFAULT 0;\n  IF n > 0 THEN SET x = CASE WHEN n > 5 THEN 2 ELSE 1 END; END IF;\n  CASE x WHEN 1 THEN SELECT 1; ELSE SELECT 2; END CASE;\n  inner_block: BEGIN SELECT x; END inner_block;\n  WHILE x > 0 DO SET x = x - 1; END WHILE;\nEND";
        let sql = format!("{procedure};\nCALL p(3);");
        assert_eq!(statements(&sql, true), vec![procedure, "CALL p(3)"]);
        let trigger = "CREATE TRIGGER t BEFORE INSERT ON x FOR EACH ROW BEGIN SET NEW.a = 1; END";
        assert_eq!(
            statements(&format!("{trigger}; SELECT 1"), true),
            vec![trigger, "SELECT 1"]
        );
        let block = "BEGIN NOT ATOMIC SELECT 1; SELECT 2; END";
        assert_eq!(
            statements(&format!("{block}; SELECT 3"), true),
            vec![block, "SELECT 3"]
        );
        assert_eq!(
            statements("BEGIN; UPDATE t SET a = 1; COMMIT", true),
            vec!["BEGIN", "UPDATE t SET a = 1", "COMMIT"]
        );
        assert_eq!(
            statements("CREATE TABLE ranges (begin DATE, end DATE); SELECT 1", true),
            vec!["CREATE TABLE ranges (begin DATE, end DATE)", "SELECT 1"]
        );
        assert_eq!(
            statements("CREATE FUNCTION f() RETURNS INT RETURN 1; SELECT f()", true),
            vec!["CREATE FUNCTION f() RETURNS INT RETURN 1", "SELECT f()"]
        );
    }

    #[test]
    fn what_is_left_is_known() {
        let mut script = Script::new("DELETE FROM t; -- every row\n");
        assert_eq!(script.next_statement(true), Ok(Some("DELETE FROM t")));
        assert!(!script.has_more(true));
        let mut two = Script::new("DELETE FROM t; SELECT 1");
        assert_eq!(two.next_statement(true), Ok(Some("DELETE FROM t")));
        assert!(two.has_more(true));
    }
}
