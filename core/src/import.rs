// Bismillah
//
// import.rs - Ozden DB v0.3
// A CSV FILE READ ROW BY ROW (RFC 4180), for an import: a value in quotes may hold the delimiter, a quote written
// twice and lines; an empty value without quotes is NULL and "" is an empty text (as export.rs writes them), so a
// file of an export comes back as it was. The file is never held whole in memory. Only UTF-8 text is read (the mark
// of Excel at its start is skipped): a file of another encoding is refused, never read wrong.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::DbResult;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::time::UNIX_EPOCH;

/// The rows a preview shows under the names of the columns
pub const PREVIEW_ROWS: usize = 10;
const QUOTE: u8 = b'"';
const UTF8_MARK: &[u8] = b"\xEF\xBB\xBF";
/// The delimiters a file may have: the first row that has a value chooses among them
const DELIMITERS: &[u8] = b",;\t|";
/// The most bytes read to find the delimiter (a first row longer than it is counted up to here)
const HEAD_MAX: usize = 1 << 20;
const NOT_UTF8_TEXT: &str =
    "the file is not UTF-8 text. Save it as \"CSV UTF-8\" (Excel: Save As, CSV UTF-8) and import it again.";

/// How a file is read
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CsvOptions {
    /// ",", ";", "\t" or "|"
    pub delimiter: String,
    /// The first row holds the names of the columns (it is not imported)
    pub has_header: bool,
}

impl CsvOptions {
    pub fn delimiter_byte(&self) -> DbResult<u8> {
        match self.delimiter.as_bytes() {
            [byte] if DELIMITERS.contains(byte) => Ok(*byte),
            _ => Err(format!(
                "\"{}\" is not a delimiter of a CSV file (a comma, a semicolon, a tab or |).",
                self.delimiter
            )),
        }
    }
}

/// The first rows of a file, as the dialog of an import shows them
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CsvPreview {
    /// The delimiter it was read with (the one its first row has most, when none was given)
    pub delimiter: String,
    /// The values of the first row when it holds the names ([] when it does not)
    pub header: Vec<String>,
    /// The first PREVIEW_ROWS rows after it
    pub rows: Vec<Vec<Option<String>>>,
    /// CsvFile::stamp of the file these rows are of
    pub stamp: String,
}

/// What an import writes: the file is read with options, and its value i goes into the column columns[i] of the table
/// (None: that value is not imported)
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CsvImport {
    pub database: String,
    pub table: String,
    pub options: CsvOptions,
    pub columns: Vec<Option<String>>,
}

/// The start of the error of a file that is not the one of the preview (the page reads the preview again)
const FILE_CHANGED_MARK: &str = "CSV_CHANGED ";

/// A CSV file of the person, read from its first byte
pub struct CsvFile {
    pub input: BufReader<SteadyFile>,
    /// What tells the file from the same one changed later (stamp_of)
    pub stamp: String,
}

/// A file that is an error from the moment it changes. WHY: another program may write it again while its rows are read,
/// and the rest would be the rest of another file, in other columns
pub struct SteadyFile {
    file: File,
    stamp: String,
}

impl Read for SteadyFile {
    // WHY after the bytes: they are the ones of the stamp when the file still has it (at its end too)
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.file.read(buffer)?;
        if stamp_of(&self.file)? != self.stamp {
            return Err(std::io::Error::other(format!(
                "{FILE_CHANGED_MARK}The file changed while it was read, so the import stopped. These are its rows now: look \
                 at the columns, then import."
            )));
        }
        Ok(count)
    }
}

/// The size of a file and the time of its last change (a disk that keeps no time: 0)
fn stamp_of(file: &File) -> std::io::Result<String> {
    let about = file.metadata()?;
    let changed = about
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    Ok(format!("{} {changed}", about.len()))
}

impl CsvFile {
    pub fn open(path: &str) -> DbResult<Self> {
        let cannot_open = |error| format!("The file could not be opened: {error}");
        let file = File::open(path).map_err(cannot_open)?;
        let stamp = stamp_of(&file).map_err(cannot_open)?;
        let file = SteadyFile {
            file,
            stamp: stamp.clone(),
        };
        Ok(Self {
            input: BufReader::new(file),
            stamp,
        })
    }

    pub fn preview(&mut self, delimiter: &str, has_header: bool) -> DbResult<CsvPreview> {
        let read = preview(&mut self.input, delimiter, has_header)?;
        Ok(CsvPreview {
            stamp: self.stamp.clone(),
            ..read
        })
    }

    /// Err: the file changed since it had this stamp. WHY: it is read again for the import, and a column moved in a
    /// spreadsheet since the preview would go into the column chosen for another one
    pub fn check_stamp(&self, stamp: &str) -> DbResult<()> {
        if self.stamp == stamp {
            return Ok(());
        }
        Err(format!(
            "{FILE_CHANGED_MARK}The file changed after its first rows were shown here, so nothing is imported. These are \
             its rows now: look at the columns, then import."
        ))
    }
}

impl CsvImport {
    /// The reader at the first row to import
    pub(crate) fn start_reading<'a>(
        &self,
        input: &'a mut (dyn BufRead + Send),
    ) -> DbResult<CsvReader<'a>> {
        let has_header = self.options.has_header;
        let mut reader = CsvReader::new(input, self.options.delimiter_byte()?, has_header);
        if has_header {
            reader.next_record()?;
        }
        Ok(reader)
    }
}

/// A row of a file: the line it starts on (from 1) and its values (None: NULL)
#[derive(Debug, PartialEq)]
pub struct CsvRecord {
    pub line: u64,
    pub values: Vec<Option<String>>,
}

pub struct CsvReader<'a> {
    input: &'a mut (dyn BufRead + Send),
    delimiter: u8,
    line: u64,
    is_started: bool,
    has_header: bool,
    /// The count of the values of the first line that has one (None: no such line yet)
    column_count: Option<usize>,
    /// The blank lines above that line, then the line: rows when the file has one column and no header
    waiting: VecDeque<CsvRecord>,
}

impl<'a> CsvReader<'a> {
    pub fn new(input: &'a mut (dyn BufRead + Send), delimiter: u8, has_header: bool) -> Self {
        Self {
            input,
            delimiter,
            line: 1,
            is_started: false,
            has_header,
            column_count: None,
            waiting: VecDeque::new(),
        }
    }

    fn peek_byte(&mut self) -> DbResult<Option<u8>> {
        let buffer = self.input.fill_buf().map_err(read_error)?;
        Ok(buffer.first().copied())
    }

    fn next_byte(&mut self) -> DbResult<Option<u8>> {
        let byte = self.peek_byte()?;
        if let Some(byte) = byte {
            self.input.consume(1);
            if byte == b'\n' {
                self.line += 1;
            }
        }
        Ok(byte)
    }

    fn skip_utf8_mark(&mut self) -> DbResult<()> {
        let buffer = self.input.fill_buf().map_err(read_error)?;
        if buffer.starts_with(UTF8_MARK) {
            self.input.consume(UTF8_MARK.len());
        }
        Ok(())
    }

    /// The next row; None at the end of the file. A blank line is skipped, but in a file of one column it is a row: a
    /// NULL (as an export writes it). Above the header it is never one.
    pub fn next_record(&mut self) -> DbResult<Option<CsvRecord>> {
        if !self.is_started {
            self.is_started = true;
            self.skip_utf8_mark()?;
        }
        if self.column_count.is_none() {
            self.read_first_line()?;
        }
        if let Some(record) = self.waiting.pop_front() {
            return Ok(Some(record));
        }
        while let Some(record) = self.read_record()? {
            if record.values != [None] || self.column_count == Some(1) {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// Reads up to the first line that has a value: it says how many columns the file has
    fn read_first_line(&mut self) -> DbResult<()> {
        while let Some(record) = self.read_record()? {
            if record.values == [None] {
                self.waiting.push_back(record);
                continue;
            }
            let column_count = record.values.len();
            self.column_count = Some(column_count);
            if self.has_header || column_count != 1 {
                self.waiting.clear();
            }
            self.waiting.push_back(record);
            return Ok(());
        }
        self.waiting.clear();
        Ok(())
    }

    fn read_record(&mut self) -> DbResult<Option<CsvRecord>> {
        let line = self.line;
        let mut values = Vec::new();
        let mut field: Vec<u8> = Vec::new();
        let mut is_quoted = false;
        let mut is_in_quotes = false;
        let mut is_empty = true;
        loop {
            let Some(byte) = self.next_byte()? else {
                if is_empty {
                    return Ok(None);
                }
                if is_in_quotes {
                    return Err(format!(
                        "Line {line}: a quote is not closed before the end of the file."
                    ));
                }
                values.push(field_value(field, is_quoted, line)?);
                return Ok(Some(CsvRecord { line, values }));
            };
            is_empty = false;
            if is_in_quotes {
                if byte != QUOTE {
                    field.push(byte);
                } else if self.peek_byte()? == Some(QUOTE) {
                    self.next_byte()?;
                    field.push(QUOTE);
                } else {
                    is_in_quotes = false;
                }
                continue;
            }
            if byte == QUOTE && field.is_empty() && !is_quoted {
                is_quoted = true;
                is_in_quotes = true;
                continue;
            }
            if byte == self.delimiter {
                values.push(field_value(std::mem::take(&mut field), is_quoted, line)?);
                is_quoted = false;
                continue;
            }
            if byte == b'\r' && self.peek_byte()? == Some(b'\n') {
                continue;
            }
            if byte == b'\n' {
                values.push(field_value(field, is_quoted, line)?);
                return Ok(Some(CsvRecord { line, values }));
            }
            if is_quoted {
                return Err(format!(
                    "Line {line}: a value in quotes goes on after its closing quote."
                ));
            }
            field.push(byte);
        }
    }
}

fn read_error(error: std::io::Error) -> String {
    let text = error.to_string();
    match text.starts_with(FILE_CHANGED_MARK) {
        true => text,
        false => format!("The file could not be read: {text}"),
    }
}

/// None: an empty value without quotes (NULL)
fn field_value(bytes: Vec<u8>, is_quoted: bool, line: u64) -> DbResult<Option<String>> {
    if bytes.is_empty() && !is_quoted {
        return Ok(None);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| format!("Line {line}: {NOT_UTF8_TEXT}"))
}

/// The start of a file, read to find its delimiter: its bytes up to the end of the first row that has a value (a new
/// line in quotes does not end it), and the count of each of DELIMITERS in that row, outside quotes
struct FileHead {
    bytes: Vec<u8>,
    counts: [usize; DELIMITERS.len()],
}

impl FileHead {
    fn read(input: &mut (dyn BufRead + Send)) -> DbResult<Self> {
        let mut bytes = Vec::new();
        let mut counts = [0usize; DELIMITERS.len()];
        let mut is_in_quotes = false;
        let mut is_after_quote = false;
        let mut is_value_start = true;
        let mut has_value = false;
        while bytes.len() < HEAD_MAX {
            let Some(byte) = input.fill_buf().map_err(read_error)?.first().copied() else {
                break;
            };
            input.consume(1);
            bytes.push(byte);
            if is_in_quotes {
                is_in_quotes = byte != QUOTE;
                is_after_quote = !is_in_quotes;
                continue;
            }
            if UTF8_MARK.starts_with(&bytes) || byte == b'\r' {
                continue;
            }
            // WHY after a quote too: "" in a value in quotes is a quote of it, not its end
            if byte == QUOTE && (is_value_start || is_after_quote) {
                is_in_quotes = true;
                is_value_start = false;
                has_value = true;
                continue;
            }
            is_after_quote = false;
            if byte == b'\n' {
                if has_value {
                    break;
                }
                continue;
            }
            has_value = true;
            let place = DELIMITERS.iter().position(|delimiter| *delimiter == byte);
            is_value_start = place.is_some();
            if let Some(place) = place {
                counts[place] += 1;
            }
        }
        Ok(Self { bytes, counts })
    }

    /// The delimiter the row has most; a comma when it has none
    fn delimiter(&self) -> u8 {
        let most = self
            .counts
            .iter()
            .enumerate()
            .max_by_key(|(at, count)| (**count, std::cmp::Reverse(*at)))
            .map(|(at, _)| at)
            .unwrap_or(0);
        DELIMITERS[most]
    }
}

/// The first rows of a file. delimiter: "" finds it.
pub fn preview(
    input: &mut (dyn BufRead + Send),
    delimiter: &str,
    has_header: bool,
) -> DbResult<CsvPreview> {
    if delimiter.is_empty() {
        let head = FileHead::read(input)?;
        let found = head.delimiter();
        // WHY together: what the head read is not in input any more
        let mut whole = std::io::Cursor::new(head.bytes).chain(input);
        return preview_rows(&mut whole, found, has_header);
    }
    let options = CsvOptions {
        delimiter: delimiter.to_string(),
        has_header,
    };
    preview_rows(input, options.delimiter_byte()?, has_header)
}

fn preview_rows(
    input: &mut (dyn BufRead + Send),
    delimiter: u8,
    has_header: bool,
) -> DbResult<CsvPreview> {
    let mut reader = CsvReader::new(input, delimiter, has_header);
    let mut header = Vec::new();
    if has_header {
        if let Some(record) = reader.next_record()? {
            header = record
                .values
                .into_iter()
                .map(Option::unwrap_or_default)
                .collect();
        }
    }
    let mut rows = Vec::new();
    while rows.len() < PREVIEW_ROWS {
        match reader.next_record()? {
            Some(record) => rows.push(record.values),
            None => break,
        }
    }
    Ok(CsvPreview {
        delimiter: (delimiter as char).to_string(),
        header,
        rows,
        stamp: String::new(),
    })
}

/// The error of a row the table left out without an error of its own (ON CONFLICT IGNORE of SQLite, a trigger). WHY
/// the import stops: its count would name a row that is not in the table
pub(crate) fn not_taken_text(line: u64) -> String {
    format!(
        "Line {line}: the table did not take the row (a rule of the table or a trigger left it out). Nothing is imported."
    )
}

/// The bytes of a value of a binary column written as 0x and its hex (as an export writes them); None: it is not
pub fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))?;
    if digits.len() % 2 != 0 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(text: &str, delimiter: u8) -> DbResult<Vec<CsvRecord>> {
        read_all(text, delimiter, true)
    }

    fn read_all(text: &str, delimiter: u8, has_header: bool) -> DbResult<Vec<CsvRecord>> {
        let mut input: &[u8] = text.as_bytes();
        let mut reader = CsvReader::new(&mut input, delimiter, has_header);
        let mut found = Vec::new();
        while let Some(record) = reader.next_record()? {
            found.push(record);
        }
        Ok(found)
    }

    fn text(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    /// Written a minute ago. WHY: two writes one after the other may have the same time (15 ms in Windows)
    fn set_back(path: &std::path::Path) {
        let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        let file = File::options().write(true).open(path);
        file.and_then(|file| file.set_modified(earlier)).unwrap();
    }

    #[test]
    fn a_file_changed_after_its_preview_is_told() {
        let name = format!("ozden-db-test-stamp-{}.csv", std::process::id());
        let path = std::env::temp_dir().join(name);
        let open = || CsvFile::open(path.to_str().unwrap()).unwrap();
        // (the same size, the same first row and no header: only the columns moved)
        std::fs::write(&path, "A,0,0\nB,12,3\n").unwrap();
        let stamp = open().preview(",", false).unwrap().stamp;
        assert_eq!(open().check_stamp(&stamp), Ok(()));
        set_back(&path);
        let stamp = open().stamp;
        std::fs::write(&path, "A,0,0\nB,3,12\n").unwrap();
        let error = open().check_stamp(&stamp).unwrap_err();
        assert!(error.starts_with(FILE_CHANGED_MARK), "{error}");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_that_changes_while_it_is_read_is_an_error() {
        let name = format!("ozden-db-test-steady-{}.csv", std::process::id());
        let path = std::env::temp_dir().join(name);
        let rows = 5_000;
        let read_rest = |changed: Option<&str>| {
            std::fs::write(&path, "003,120\n".repeat(rows)).unwrap();
            set_back(&path);
            let mut file = CsvFile::open(path.to_str().unwrap()).unwrap();
            let mut reader = CsvReader::new(&mut file.input, b',', false);
            reader.next_record().unwrap();
            if let Some(row) = changed {
                std::fs::write(&path, row.repeat(rows)).unwrap();
            }
            let mut count = 1;
            while reader.next_record()?.is_some() {
                count += 1;
            }
            Ok::<usize, String>(count)
        };
        assert_eq!(read_rest(None), Ok(rows));
        // (the same size; shorter: its end comes early; longer)
        for row in ["120,003\n", "1,2\n", "1200,0034\n"] {
            let error = read_rest(Some(row)).unwrap_err();
            assert!(error.starts_with(FILE_CHANGED_MARK), "{row}: {error}");
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_is_read_as_an_export_writes_it() {
        let file = "\u{FEFF}id,name,note\r\n1,\"Ayşe, the \"\"first\"\"\",\"two\nlines\"\r\n2,,\"\"\n\n3,x,\n";
        let found = records(file, b',').unwrap();
        assert_eq!(found.len(), 4);
        assert_eq!(
            found[0].values,
            vec![text("id"), text("name"), text("note")]
        );
        assert_eq!(found[1].line, 2);
        assert_eq!(
            found[1].values,
            vec![text("1"), text("Ayşe, the \"first\""), text("two\nlines")]
        );
        assert_eq!(
            found[2].line, 4,
            "the line of a row after a value of two lines"
        );
        assert_eq!(found[2].values, vec![text("2"), None, text("")]);
        assert_eq!(found[3].line, 6, "a blank line is skipped");
        assert_eq!(found[3].values, vec![text("3"), text("x"), None]);
    }

    #[test]
    fn a_blank_line_of_a_file_of_one_column_is_a_null() {
        let values = |text: &str, has_header: bool| -> Vec<Option<String>> {
            let found = read_all(text, b',', has_header).unwrap();
            found.into_iter().flat_map(|row| row.values).collect()
        };
        assert_eq!(
            values("\nname\n\nx\n\"\"\n\n", true),
            vec![text("name"), None, text("x"), text(""), None]
        );
        assert_eq!(values("\r\n\r\nx\r\n", false), vec![None, None, text("x")]);
        assert_eq!(values("\n\n1,2\n\n", false), vec![text("1"), text("2")]);
        assert_eq!(values("\n\n", false), vec![]);
        assert_eq!(
            values("x", false),
            vec![text("x")],
            "no line break at the end"
        );
        assert_eq!(records("a\n\nb", b',').unwrap()[2].line, 3);
    }

    #[test]
    fn a_broken_file_is_refused_with_its_line() {
        assert!(records("a,\"b\n", b',')
            .unwrap_err()
            .starts_with("Line 1: a quote is not closed"));
        assert!(records("a\n\"b\"c\n", b',')
            .unwrap_err()
            .starts_with("Line 2: a value in quotes goes on"));
        let latin = *b"a\n\xFE\n";
        let mut input: &[u8] = &latin;
        let mut reader = CsvReader::new(&mut input, b',', true);
        reader.next_record().unwrap();
        assert!(reader
            .next_record()
            .unwrap_err()
            .starts_with("Line 2: the file is not UTF-8 text"));
    }

    /// The file is read through a small buffer, as one whose first row is longer than the buffer of the app
    #[test]
    fn the_delimiter_is_found_in_the_first_row_that_has_a_value() {
        let long = format!("\"{}\";\"b\"\n1;2\n", "a, \"\"x\"\"\n".repeat(2000));
        for (file, has_header, first) in [
            ("\n\r\n\"id\";\"c1\"\n1;2\n", true, "1"),
            ("\u{FEFF}\n\"id\";\"c1\"\n1;2\n", true, "1"),
            ("\u{FEFF}\"a,b,c\"\"|\";x\n", false, "a,b,c\"|"),
            ("5\" pipe, long;1;2\n", false, "5\" pipe, long"),
            (long.as_str(), true, "1"),
        ] {
            let mut input = std::io::BufReader::with_capacity(16, file.as_bytes());
            let found = preview(&mut input, "", has_header).unwrap();
            let shown: String = file.chars().take(20).collect();
            assert_eq!(found.delimiter, ";", "{shown}");
            assert_eq!(found.rows[0][0], text(first), "{shown}");
        }
    }

    #[test]
    fn the_preview_finds_the_delimiter() {
        let mut input: &[u8] = b"name;city;\"a;b,c\"\nAy\xC5\x9Fe;\xC4\xB0zmir;1,5\n";
        let found = preview(&mut input, "", true).unwrap();
        assert_eq!(found.delimiter, ";");
        assert_eq!(found.header, vec!["name", "city", "a;b,c"]);
        assert_eq!(
            found.rows,
            vec![vec![text("Ayşe"), text("İzmir"), text("1,5")]]
        );
        let mut tabs: &[u8] = b"a\tb\n1\t2\n";
        assert_eq!(preview(&mut tabs, "", false).unwrap().rows.len(), 2);
        let mut one: &[u8] = b"a\n1\n";
        assert_eq!(preview(&mut one, "", true).unwrap().delimiter, ",");
        let mut wrong: &[u8] = b"a\n";
        assert!(preview(&mut wrong, "x", true).is_err());
    }

    #[test]
    fn bytes_come_back_from_their_hex() {
        assert_eq!(hex_bytes("0x89504E47"), Some(vec![0x89, 0x50, 0x4E, 0x47]));
        assert_eq!(hex_bytes("0x"), Some(vec![]));
        assert_eq!(hex_bytes("0x123"), None);
        assert_eq!(hex_bytes("abc"), None);
    }
}
