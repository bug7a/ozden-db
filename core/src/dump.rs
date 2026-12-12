// Bismillah
//
// dump.rs - Ozden DB v0.4
// THE FILE OF A WHOLE DATABASE: its tables with their rows, views, triggers, functions... as SQL that the client of the
// kind runs too (mysql, psql, sqlite3). What every kind shares is here: the choices of the person, the progress, the
// form of the file and its reader (an import takes only a file of this form). The statements are written by the driver
// of the kind: mysql_dump.rs, pg_dump.rs, sqlite_dump.rs.
//
//   -- Ozden DB export 1                     the form and its version
//   -- Kind: mysql
//   -- Holds: structure and rows
//   -- From: shop (MySQL 8.4.11)
//   SET ...;                                 lines for other programs: an import of Ozden DB sets its session itself
//   -- [table 214] customers                 a statement of 214 bytes comes after the line, then ";"
//   CREATE TABLE `customers` (...);
//   -- [rows 8120 100] customers             100 rows
//   INSERT INTO `customers` ...;
//   -- End of the export: 12 tables, 48210 rows, sha256 9f86d0...
// A file of only the rows has the columns of each table and their types first ("columns", a comment for the others): an
// import writes into tables that are there only when they are the same.
//
// WHY the bytes of each statement: a reader takes a statement of any size from the file without reading the SQL in it.
// WHY the sum at the end: a file cut half way, or changed by an editor, is not taken for a whole one.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::export::{comment_text, hex, not_written, StatementFile};
use crate::DbResult;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) const STOPPED_TEXT: &str = "It was stopped.";

// *** THE CHOICES AND THE ANSWER

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DumpContent {
    All,
    Structure,
    Rows,
}

impl DumpContent {
    pub fn has_structure(self) -> bool {
        self != Self::Rows
    }

    pub fn has_rows(self) -> bool {
        self != Self::Structure
    }

    fn words(self) -> &'static str {
        match self {
            Self::All => "structure and rows",
            Self::Structure => "structure",
            Self::Rows => "rows",
        }
    }

    fn of_words(words: &str) -> Option<Self> {
        [Self::All, Self::Structure, Self::Rows]
            .into_iter()
            .find(|content| content.words() == words)
    }
}

/// What goes into the file
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseExport {
    pub database: String,
    pub content: DumpContent,
    /// The tables and the views by their names; None: all of them
    #[serde(default)]
    pub tables: Option<Vec<String>>,
    /// cancel_query() stops the read of the rows by it ("" for none); Progress::stop() stops the work between them
    #[serde(default)]
    pub cancel_key: String,
}

impl DatabaseExport {
    pub(crate) fn takes(&self, table: &str) -> bool {
        match &self.tables {
            Some(tables) => tables.iter().any(|name| name == table),
            None => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DumpedTable {
    pub name: String,
    pub rows: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseExported {
    /// The tables of the file and their rows
    pub tables: Vec<DumpedTable>,
    /// What is not in the file, and what to know of what is in it; each a sentence for the person
    pub notes: Vec<String>,
}

impl DatabaseExported {
    pub(crate) fn rows(&self) -> u64 {
        self.tables.iter().map(|table| table.rows).sum()
    }
}

/// What every file of a database leaves out, whatever is in it
pub(crate) const NEVER_IN_FILE_TEXT: &str =
    "Users, passwords and permissions are not in the file: they belong to the server, not to the database.";

// *** THE PROGRESS OF A LONG WORK: the page reads it once a second, and stops the work with it

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressState {
    /// What is written or read now: the name of a table ("" at the start)
    pub step: String,
    /// The rows of all the tables so far
    pub rows: u64,
    /// How much of a file is read or copied (0..100); None: how much there is in all is not known
    pub percent: Option<u8>,
}

#[derive(Default)]
pub struct Progress {
    state: Mutex<ProgressState>,
    is_stopped: Arc<AtomicBool>,
    /// What a work that did not end leaves behind (or may leave): sentences for the person
    left: Mutex<Vec<String>>,
}

impl Progress {
    pub fn read(&self) -> ProgressState {
        self.lock().clone()
    }

    pub fn stop(&self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.is_stopped.load(Ordering::Relaxed)
    }

    /// What a long statement of SQLite asks while it runs
    pub(crate) fn stop_mark(&self) -> Arc<AtomicBool> {
        self.is_stopped.clone()
    }

    pub(crate) fn check(&self) -> DbResult<()> {
        if self.is_stopped() {
            return Err(STOPPED_TEXT.to_string());
        }
        Ok(())
    }

    pub(crate) fn add(&self, step: &str, rows: u64) {
        let mut state = self.lock();
        if state.step != step {
            state.step = step.to_string();
        }
        state.rows += rows;
    }

    pub(crate) fn set_percent(&self, step: &str, percent: i64) {
        let mut state = self.lock();
        if state.step != step {
            state.step = step.to_string();
        }
        state.percent = Some(percent.clamp(0, 100) as u8);
    }

    /// The end of the work: a Stop says it was stopped, whatever the server said of it, and what it left behind
    pub(crate) fn end<T>(&self, done: DbResult<T>) -> DbResult<T> {
        match done {
            Err(_) if self.is_stopped() => {
                let mut texts = vec![STOPPED_TEXT.to_string()];
                texts.append(&mut self.lock_left());
                Err(texts.join("\n\n"))
            }
            done => done,
        }
    }

    pub(crate) fn leaves(&self, text: &str) {
        self.lock_left().push(text.to_string());
    }

    fn lock_left(&self) -> MutexGuard<'_, Vec<String>> {
        self.left
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock(&self) -> MutexGuard<'_, ProgressState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

// *** THE FILE

const FIRST_LINE: &str = "-- Ozden DB export 1";
const FIRST_LINE_START: &str = "-- Ozden DB export ";
const KIND_START: &str = "-- Kind: ";
const HOLDS_START: &str = "-- Holds: ";
const FROM_START: &str = "-- From: ";
const CHARSET_START: &str = "-- Character set: ";
const PART_START: &str = "-- [";
const END_START: &str = "-- End of the export: ";
/// The part of the rows of a table (the others are the statements of the structure)
pub(crate) const ROWS_PART: &str = "rows";
/// The part of a table in a file of only the rows: the columns the rows have, and their types
pub(crate) const COLUMNS_PART: &str = "columns";
/// PostgreSQL: an extension the file needs
pub(crate) const EXTENSION_PART: &str = "extension";
/// The columns are a comment: the other programs that run the file skip them
const COMMENT_START: &str = "-- ";

/// The first lines of a file: what it is
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DumpHead {
    /// "mysql", "postgres" or "sqlite"
    pub kind: String,
    pub content: DumpContent,
    /// The database the file was made from, and its server. Ex: "shop (MySQL 8.4.11)"
    pub source: String,
    /// MySQL: the character set and the collation of the database. Ex: "utf8mb4 utf8mb4_0900_ai_ci" ("" for the others)
    pub charset: String,
}

pub(crate) struct DumpWriter<'a> {
    out: &'a mut (dyn Write + Send),
    sum: Sha256,
    progress: &'a Progress,
}

impl<'a> DumpWriter<'a> {
    pub fn start(
        out: &'a mut (dyn Write + Send),
        head: &DumpHead,
        progress: &'a Progress,
    ) -> DbResult<Self> {
        let mut writer = Self {
            out,
            sum: Sha256::new(),
            progress,
        };
        let mut lines = format!(
            "{FIRST_LINE}\n{KIND_START}{}\n{HOLDS_START}{}\n{FROM_START}{}\n",
            head.kind,
            head.content.words(),
            comment_text(&head.source)
        );
        if !head.charset.is_empty() {
            lines.push_str(&format!("{CHARSET_START}{}\n", head.charset));
        }
        writer.write(&lines)?;
        Ok(writer)
    }

    /// Lines for the other programs that run the file (a setting of their session): an import of Ozden DB skips them
    pub fn other_lines(&mut self, text: &str) -> DbResult<()> {
        debug_assert!(!text.lines().any(|line| line.starts_with(PART_START)));
        self.write(text)
    }

    /// One statement, without the ";" at its end. part: "table", "view"...; name: of what it makes, for the reader
    pub fn statement(&mut self, part: &str, name: &str, statement: &str) -> DbResult<()> {
        self.progress.check()?;
        self.progress.add(name, 0);
        self.write(&format!(
            "\n{PART_START}{part} {}] {}\n{statement};\n",
            statement.len(),
            comment_text(name)
        ))
    }

    /// The columns the rows of a table have: [(name, type)]
    pub fn columns(&mut self, table: &str, columns: &[(String, String)]) -> DbResult<()> {
        let text = serde_json::to_string(columns).map_err(|error| error.to_string())?;
        self.statement(COLUMNS_PART, table, &format!("{COMMENT_START}{text}"))
    }

    /// A statement with ";" in it (the body of a trigger): the mysql client needs another end for it
    pub fn statement_with_body(&mut self, part: &str, name: &str, statement: &str) -> DbResult<()> {
        self.other_lines("\nDELIMITER ;;")?;
        self.progress.check()?;
        self.write(&format!(
            "\n{PART_START}{part} {}] {}\n{statement};;\nDELIMITER ;\n",
            statement.len(),
            comment_text(name)
        ))
    }

    pub fn finish(mut self, exported: &DatabaseExported) -> DbResult<()> {
        self.progress.check()?;
        self.write("\n")?;
        let sum = hex(&self.sum.finalize_reset()).to_lowercase();
        self.write(&format!(
            "{END_START}{} tables, {} rows, sha256 {sum}\n",
            exported.tables.len(),
            exported.rows()
        ))?;
        self.out.flush().map_err(not_written)
    }

    fn write(&mut self, text: &str) -> DbResult<()> {
        self.sum.update(text.as_bytes());
        self.out.write_all(text.as_bytes()).map_err(not_written)
    }
}

impl StatementFile for DumpWriter<'_> {
    fn insert(&mut self, table: &str, statement: &str, rows: u64) -> DbResult<()> {
        self.progress.check()?;
        self.write(&format!(
            "\n{PART_START}{ROWS_PART} {} {rows}] {}\n{statement};\n",
            statement.len(),
            comment_text(table)
        ))?;
        self.progress.add(table, rows);
        Ok(())
    }
}

/// A statement of a file
#[derive(Debug, PartialEq)]
pub(crate) struct DumpPart {
    /// "table", "rows", "view"...
    pub part: String,
    pub name: String,
    pub statement: String,
    pub rows: u64,
}

impl DumpPart {
    /// The columns of a part of DumpWriter::columns()
    pub fn columns(&self) -> DbResult<Vec<(String, String)>> {
        let text = self.statement.strip_prefix(COMMENT_START);
        text.and_then(|text| serde_json::from_str(text).ok())
            .ok_or_else(|| CHANGED_TEXT.to_string())
    }
}

/// The counts of the last line of a file
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DumpCounts {
    pub tables: u64,
    pub rows: u64,
}

const NOT_OURS_TEXT: &str =
    "This file was not written by \"Export the database\" of Ozden DB: only such a file is imported here. Another .sql \
     file runs in the SQL tab, or in the client of the server.";
const CUT_TEXT: &str =
    "The file is not whole: its end is missing (a copy or a download cut half way). Nothing is imported.";
const CHANGED_TEXT: &str =
    "The file was changed after Ozden DB wrote it: the sum at its end is not the one of its text. Nothing is imported.";

/// Reads a file of DumpWriter, statement by statement
pub(crate) struct DumpReader<R: BufRead> {
    input: R,
    sum: Sha256,
    /// The bytes read so far
    pub bytes: u64,
    pub head: DumpHead,
}

impl<R: BufRead> DumpReader<R> {
    pub fn open(mut input: R) -> DbResult<Self> {
        let mut sum = Sha256::new();
        let first = read_line(&mut input, &mut sum)?.unwrap_or_default();
        if !first.starts_with(FIRST_LINE_START) {
            return Err(NOT_OURS_TEXT.to_string());
        }
        if first != FIRST_LINE {
            return Err(
                "The file was written by a newer Ozden DB: this version can not read it."
                    .to_string(),
            );
        }
        let mut value_of = |start: &str| -> DbResult<String> {
            let line = read_line(&mut input, &mut sum)?.unwrap_or_default();
            line.strip_prefix(start)
                .map(str::to_string)
                .ok_or_else(|| CHANGED_TEXT.to_string())
        };
        let kind = value_of(KIND_START)?;
        let content = DumpContent::of_words(&value_of(HOLDS_START)?).ok_or(CHANGED_TEXT)?;
        let source = value_of(FROM_START)?;
        let charset = if kind == "mysql" {
            value_of(CHARSET_START)?
        } else {
            String::new()
        };
        Ok(Self {
            input,
            sum,
            bytes: 0,
            head: DumpHead {
                kind,
                content,
                source,
                charset,
            },
        })
    }

    /// The next statement; None after the last one (the sum of the file is right then)
    pub fn next_part(&mut self) -> DbResult<Option<DumpPart>> {
        loop {
            let sum_before = self.sum.clone();
            let Some(line) = read_line(&mut self.input, &mut self.sum)? else {
                return Err(CUT_TEXT.to_string());
            };
            self.bytes += line.len() as u64 + 1;
            if let Some(end) = line.strip_prefix(END_START) {
                let sum = hex(&sum_before.finalize()).to_lowercase();
                let written = end.rsplit(' ').next().unwrap_or_default();
                return match written == sum {
                    true => Ok(None),
                    // (the file was cut in its last line)
                    false if written.len() < sum.len() => Err(CUT_TEXT.to_string()),
                    false => Err(CHANGED_TEXT.to_string()),
                };
            }
            if let Some(mark) = line.strip_prefix(PART_START) {
                let part = self.read_part(mark);
                let is_at_end = part.is_err() && self.input.fill_buf().is_ok_and(<[u8]>::is_empty);
                // (cut in the line of the part)
                return match is_at_end {
                    true => Err(CUT_TEXT.to_string()),
                    false => part.map(Some),
                };
            }
        }
    }

    /// mark: the line of a part after "-- [". Ex: "rows 8120 100] customers"
    fn read_part(&mut self, mark: &str) -> DbResult<DumpPart> {
        let (words, name) = mark.split_once("] ").ok_or(CHANGED_TEXT)?;
        let mut words = words.split(' ');
        let part = words.next().unwrap_or_default().to_string();
        let mut number = |missing: Option<u64>| match words.next() {
            Some(word) => word.parse::<u64>().ok(),
            None => missing,
        };
        let size = number(None).ok_or(CHANGED_TEXT)?;
        let rows = number(Some(0)).ok_or(CHANGED_TEXT)?;
        let mut bytes = Vec::new();
        // WHY take: a wrong number of a broken file must not ask for that much memory
        let read = Read::take(&mut self.input, size)
            .read_to_end(&mut bytes)
            .map_err(not_read)?;
        if read as u64 != size {
            return Err(CUT_TEXT.to_string());
        }
        self.sum.update(&bytes);
        self.bytes += size;
        Ok(DumpPart {
            part,
            name: name.to_string(),
            statement: String::from_utf8(bytes).map_err(|_| CHANGED_TEXT)?,
            rows,
        })
    }
}

fn not_read(error: std::io::Error) -> String {
    format!("The file could not be read: {error}")
}

// The most bytes of a line the reader looks for: the names and the settings (the statements are read by their size)
const LINE_BYTES_MAX: u64 = 1024 * 1024;

/// A line without its end; None at the end of the file
fn read_line(input: &mut impl BufRead, sum: &mut Sha256) -> DbResult<Option<String>> {
    let mut bytes = Vec::new();
    Read::take(input, LINE_BYTES_MAX)
        .read_until(b'\n', &mut bytes)
        .map_err(not_read)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    sum.update(&bytes);
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    // (bytes that are no text: a file of another program, whose first line is asked about first)
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The counts of a file, from its last line (text: its last bytes). They are only shown: an import counts again
pub(crate) fn counts_of_end(text: &str) -> DbResult<DumpCounts> {
    let line = text.trim_end().lines().next_back().unwrap_or_default();
    let counts = line.strip_prefix(END_START).and_then(|end| {
        let mut numbers = end.split(", ").map(|words| words.split(' ').next());
        let mut number = || numbers.next()??.parse::<u64>().ok();
        Some(DumpCounts {
            tables: number()?,
            rows: number()?,
        })
    });
    counts.ok_or_else(|| CUT_TEXT.to_string())
}

/// Reads a file to its end: whole and unchanged, or an error
pub fn check_dump(
    input: &mut (dyn BufRead + Send),
    progress: &Progress,
) -> DbResult<(DumpHead, DumpCounts)> {
    let mut reader = DumpReader::open(input)?;
    let mut counts = DumpCounts { tables: 0, rows: 0 };
    while let Some(part) = reader.next_part()? {
        progress.check()?;
        counts.tables += u64::from(["table", COLUMNS_PART].contains(&part.part.as_str()));
        counts.rows += part.rows;
    }
    Ok((reader.head, counts))
}

// *** WHAT THE DRIVERS SHARE

/// Items in an order where each comes after the ones it needs; needs(a, b): a needs b. (Of two that need each other one
/// comes first all the same.)
pub(crate) fn order_by_needs<T>(items: Vec<T>, needs: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let mut seen = vec![false; items.len()];
    let mut order = Vec::new();
    for place in 0..items.len() {
        visit(place, &items, &needs, &mut seen, &mut order);
    }
    let mut waiting: Vec<Option<T>> = items.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|place: usize| waiting[place].take())
        .collect()
}

/// Adds what the item at place needs to order, then the item
fn visit<T>(
    place: usize,
    items: &[T],
    needs: &impl Fn(&T, &T) -> bool,
    seen: &mut [bool],
    order: &mut Vec<usize>,
) {
    if std::mem::replace(&mut seen[place], true) {
        return;
    }
    for other in 0..items.len() {
        if !seen[other] && needs(&items[place], &items[other]) {
            visit(other, items, needs, seen, order);
        }
    }
    order.push(place);
}

/// true: text names database as the place of something ("shop.customers", `shop`.`customers`, "shop"."customers")
pub(crate) fn names_database(text: &str, database: &str) -> bool {
    let text = text.to_lowercase();
    let name = database.to_lowercase();
    let mut from = 0;
    while let Some(found) = text[from..].find(&name) {
        let start = from + found;
        let end = start + name.len();
        let before = text[..start].chars().next_back();
        let is_whole =
            !before.is_some_and(|letter| letter.is_alphanumeric() || "_$.".contains(letter));
        let after = text[end..].trim_start_matches(['`', '"']).trim_start();
        if is_whole && after.starts_with('.') {
            return true;
        }
        from = end;
    }
    false
}

/// Ex: ["a"] → "a"; ["a", "b", "c"] → "a, b and c"; more than NAMED_MAX of them: "a, b, ... and 12 others"
pub(crate) fn list_names(names: &[String]) -> String {
    const NAMED_MAX: usize = 8;
    if names.len() > NAMED_MAX {
        let others = names.len() - NAMED_MAX + 1;
        return format!("{} and {others} others", names[..NAMED_MAX - 1].join(", "));
    }
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [names @ .., last] => format!("{} and {last}", names.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head() -> DumpHead {
        DumpHead {
            kind: "mysql".to_string(),
            content: DumpContent::All,
            source: "shop\nDROP DATABASE shop; (MySQL 8.4)".to_string(),
            charset: "utf8mb4 utf8mb4_bin".to_string(),
        }
    }

    fn write_file() -> String {
        let progress = Progress::default();
        let mut out: Vec<u8> = Vec::new();
        let mut writer = DumpWriter::start(&mut out, &head(), &progress).unwrap();
        writer.other_lines("\nSET NAMES utf8mb4;\n").unwrap();
        writer
            .statement(
                "table",
                "odd ] name\n-- [x",
                "CREATE TABLE t (\n-- [rows 3] x\nid INT)",
            )
            .unwrap();
        writer
            .insert(
                "t",
                "INSERT INTO t VALUES\n('a;\n-- End of the export: İ')",
                1,
            )
            .unwrap();
        writer
            .statement_with_body(
                "trigger",
                "keeps",
                "CREATE TRIGGER ... BEGIN SET @a = 1; END",
            )
            .unwrap();
        let exported = DatabaseExported {
            tables: vec![DumpedTable {
                name: "t".to_string(),
                rows: 1,
            }],
            notes: Vec::new(),
        };
        writer.finish(&exported).unwrap();
        assert_eq!(progress.read().rows, 1);
        String::from_utf8(out).unwrap()
    }

    fn read_all(file: &str) -> DbResult<(DumpHead, Vec<DumpPart>)> {
        let mut input = file.as_bytes();
        let mut reader = DumpReader::open(&mut input)?;
        let mut parts = Vec::new();
        while let Some(part) = reader.next_part()? {
            parts.push(part);
        }
        Ok((reader.head, parts))
    }

    #[test]
    fn a_file_is_read_as_it_was_written() {
        let file = write_file();
        let (read, parts) = read_all(&file).unwrap();
        assert_eq!(read.source, "shop DROP DATABASE shop; (MySQL 8.4)");
        assert_eq!(
            (read.kind.as_str(), read.content),
            ("mysql", DumpContent::All)
        );
        assert_eq!(read.charset, "utf8mb4 utf8mb4_bin");
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].part, "table");
        assert_eq!(
            parts[0].statement,
            "CREATE TABLE t (\n-- [rows 3] x\nid INT)"
        );
        assert_eq!((parts[1].rows, parts[1].name.as_str()), (1, "t"));
        assert_eq!(
            parts[2].statement,
            "CREATE TRIGGER ... BEGIN SET @a = 1; END"
        );
        let (_, counts) = check_dump(&mut file.as_bytes(), &Progress::default()).unwrap();
        assert_eq!(counts, DumpCounts { tables: 1, rows: 1 });
    }

    #[test]
    fn a_file_that_is_cut_changed_or_of_another_program_is_refused() {
        let file = write_file();
        // Every place it could be cut at
        for end in (0..file.len()).filter(|end| file.is_char_boundary(*end)) {
            let is_whole = end == file.len() - 1; // only the last line end is missing
            assert_eq!(read_all(&file[..end]).is_ok(), is_whole, "cut at {end}");
        }
        for (old, new) in [
            ("id INT", "id INt"),
            ("SET NAMES utf8mb4", "SET NAMES latin1"),
            ("\n", "\r\n"),
            ("rows, sha256", "rows more, sha256"),
            ("1 tables", "2 tables"),
        ] {
            let changed = file.replacen(old, new, 1);
            let is_only_the_end = old.contains("rows, ") || old == "1 tables";
            assert_eq!(read_all(&changed).is_ok(), is_only_the_end, "{old}");
        }
        let error = read_all("CREATE TABLE t (id INT);").unwrap_err();
        assert!(error.contains("not written by"), "{error}");
        let newer = file.replacen("export 1", "export 2", 1);
        assert!(read_all(&newer).unwrap_err().contains("newer Ozden DB"));
        assert!(read_all("").is_err());
    }

    #[test]
    fn a_stop_ends_the_file_between_two_statements() {
        let progress = Progress::default();
        let mut out: Vec<u8> = Vec::new();
        let mut writer = DumpWriter::start(&mut out, &head(), &progress).unwrap();
        progress.stop();
        let stopped = writer.statement("table", "t", "CREATE TABLE t (id INT)");
        assert_eq!(stopped, Err(STOPPED_TEXT.to_string()));
        let error: DbResult<()> = Err("Query execution was interrupted".to_string());
        assert_eq!(progress.end(error), Err(STOPPED_TEXT.to_string()));
    }

    #[test]
    fn what_needs_another_comes_after_it() {
        let needs = |a: &&str, b: &&str| {
            [("a", "c"), ("c", "b"), ("x", "y"), ("y", "x")].contains(&(*a, *b))
        };
        assert_eq!(order_by_needs(vec!["a", "b", "c"], needs), ["b", "c", "a"]);
        assert_eq!(order_by_needs(vec!["x", "y", "b"], needs), ["y", "x", "b"]);
    }

    #[test]
    fn a_text_that_names_the_database_is_found() {
        for text in [
            "SELECT * FROM shop.orders",
            "select `Shop`.`orders`.`id`",
            "UPDATE \"shop\".orders SET n = 1",
            "INSERT INTO shop . orders",
        ] {
            assert!(names_database(text, "shop"), "{text}");
        }
        for text in [
            "SELECT * FROM shop",
            "myshop.orders",
            "a.shop.id",
            "shops.id",
            "shop_2.x",
        ] {
            assert!(!names_database(text, "shop"), "{text}");
        }
    }

    #[test]
    fn many_names_are_not_all_written() {
        let names = |count: usize| (0..count).map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(list_names(&names(1)), "0");
        assert_eq!(list_names(&names(3)), "0, 1 and 2");
        assert_eq!(list_names(&names(20)), "0, 1, 2, 3, 4, 5, 6 and 13 others");
    }
}
