// Bismillah
//
// filter.rs - Ozden DB v0.4
// THE CONDITIONS OF A TABLE AS ROWS (the window of the WHERE): what is asked of a column and its values, written as
// the SQL of a kind of database (write_filter), and a condition read back into its rows (read_filter).
// - The rows joined with AND go together; an OR starts a new group, and with more than one group each stands in
//   parentheses, so AND and OR are never read otherwise than they are shown.
// - A row is read back only when writing it again gives the same words; what is not such a row stays as it was
//   written, in a row of SQL (FilterAsk::Sql).
// - Three traps are closed here: the last day of a range of dates is whole (its hours are in), the rows with NULL
//   that "not equal" leaves out can be taken in (with_null), and AND / OR.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::conditions::{split_filter, strip_parentheses};
use crate::{DbResult, FilterAsk, FilterColumn, FilterRow, FilterText};

/// How a kind of database writes the parts of a condition
pub(crate) trait Dialect {
    fn quote(&self, name: &str) -> String;
    /// The condition that the column has the value (the one of "Filter by this value")
    fn equals(&self, column: &FilterColumn, value: &str) -> DbResult<String>;
    /// The column and the values as a comparison reads them; is_list: IN, NOT IN, "<>" (SQLite then gives both 5 and '5')
    fn compared(
        &self,
        column: &FilterColumn,
        values: &[&str],
        is_list: bool,
    ) -> DbResult<(String, Vec<String>)>;
    /// The column as LIKE reads it, and the LIKE that does not count the case where the server has one
    fn like(&self, column: &FilterColumn) -> (String, &'static str);
    fn text_literal(&self, text: &str) -> String;
    /// true: a value of this type of date has its hours
    fn has_hours(&self, type_name: &str) -> bool;
    /// true: the text is a number this column takes
    fn is_number(&self, _type_name: &str, text: &str) -> bool {
        is_plain_number(text) || text.trim().parse::<f64>().is_ok_and(f64::is_finite)
    }
    /// The values behind the literals of a condition of compared() (MySQL writes a FLOAT as the DOUBLE it is)
    fn values_of(&self, _type_name: &str, literals: Vec<String>) -> Vec<String> {
        literals
    }
    /// true: 0.1 and '0.1' are one value to a column of numbers (PostgreSQL takes the second as the type of the column)
    fn is_quoted_number_same(&self) -> bool {
        true
    }
    /// The name a bare word names (PostgreSQL reads City as city)
    fn is_same_name(&self, word: &str, name: &str) -> bool {
        word.eq_ignore_ascii_case(name)
    }
    /// The mark of a name in quotes ("`" of MySQL, where "..." is a text)
    fn name_mark(&self) -> char {
        '"'
    }
}

/// "5", "-3", "12.50": digits only, as a server writes an exact number
pub(crate) fn is_plain_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    is_digits(whole) && is_digits(part)
}

const ASKS_OF_ALL: &[FilterAsk] = &[FilterAsk::IsNull, FilterAsk::IsNotNull];
const ASKS_OF_VALUES: &[FilterAsk] = &[
    FilterAsk::Equals,
    FilterAsk::NotEquals,
    FilterAsk::InList,
    FilterAsk::NotInList,
];
const ASKS_OF_TEXTS: &[FilterAsk] = &[
    FilterAsk::Contains,
    FilterAsk::StartsWith,
    FilterAsk::EndsWith,
];
const ASKS_OF_ORDER: &[FilterAsk] = &[
    FilterAsk::Less,
    FilterAsk::LessOrEqual,
    FilterAsk::Greater,
    FilterAsk::GreaterOrEqual,
    FilterAsk::Between,
];

/// What can be asked of a kind of column (docs/api.md; the page offers the same list). WHY the ones of NULL first:
/// read_row() takes the first that writes the same words, and a list of only NULL is written IS NULL too
fn asks_of(kind: &str) -> Vec<FilterAsk> {
    let parts: &[&[FilterAsk]] = match kind {
        "number" | "date" => &[ASKS_OF_ALL, ASKS_OF_VALUES, ASKS_OF_ORDER],
        "text" => &[ASKS_OF_ALL, ASKS_OF_VALUES, ASKS_OF_TEXTS],
        _ => &[ASKS_OF_ALL],
    };
    parts.concat()
}

/// A condition written: its SQL, and whether it must stand in parentheses beside an OR
struct Written {
    sql: String,
    is_list: bool,
}

fn alone(sql: String) -> Written {
    Written {
        sql,
        is_list: false,
    }
}

/// The columns by the type that keeps their values. WHY: a domain of PostgreSQL is compared as its base, not as a text
/// ('10' < '9'), and ANY of SQLite is what its table makes of it
fn by_base_type(columns: &[FilterColumn]) -> Vec<FilterColumn> {
    let mut columns = columns.to_vec();
    for column in &mut columns {
        if let Some(base) = column.base_type.take() {
            column.type_name = base;
        }
    }
    columns
}

/// The rows as the text after WHERE; the error of each row ("" when it is right: no text while one is not)
pub(crate) fn write_filter(
    dialect: &dyn Dialect,
    columns: &[FilterColumn],
    rows: &[FilterRow],
) -> FilterText {
    let columns = &by_base_type(columns);
    let mut errors = Vec::new();
    let mut groups: Vec<Vec<Written>> = Vec::new();
    for (place, row) in rows.iter().enumerate() {
        let written = match write_row(dialect, columns, row, rows.len() == 1) {
            Ok(written) => {
                errors.push(String::new());
                written
            }
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        match groups.last_mut().filter(|_| place > 0 && !row.is_or) {
            Some(group) => group.push(written),
            None => groups.push(vec![written]),
        }
    }
    if errors.iter().any(|error| !error.is_empty()) {
        return FilterText {
            filter: String::new(),
            errors,
        };
    }
    let has_or = groups.len() > 1;
    let texts: Vec<String> = groups
        .iter()
        .map(|group| {
            let parts: Vec<&str> = group.iter().map(|written| written.sql.as_str()).collect();
            let joined = parts.join(" AND ");
            match has_or && (group.len() > 1 || group[0].is_list) {
                true => format!("({joined})"),
                false => joined,
            }
        })
        .collect();
    FilterText {
        filter: texts.join(" OR "),
        errors,
    }
}

fn write_row(
    dialect: &dyn Dialect,
    columns: &[FilterColumn],
    row: &FilterRow,
    is_only: bool,
) -> DbResult<Written> {
    if row.ask == FilterAsk::Sql {
        let sql = row.values.first().map(|sql| sql.trim()).unwrap_or_default();
        if sql.is_empty() {
            return Err("Write the condition.".to_string());
        }
        // WHY as it is when it is alone: the condition of the person, not changed by opening the window
        return Ok(alone(match is_only {
            true => sql.to_string(),
            false => format!("({sql})"),
        }));
    }
    let Some(column) = columns.iter().find(|column| column.name == row.column) else {
        return Err(format!("The table has no column \"{}\".", row.column));
    };
    if !asks_of(&column.kind).contains(&row.ask) {
        return Err(format!("This is not asked of \"{}\".", column.name));
    }
    // WHY without the spaces around it: a pasted '2026-11-30 ' is no day to day_after(), and the rest of the last day was
    // left out. Not in a list: its values were read from the column
    let is_list = matches!(row.ask, FilterAsk::InList | FilterAsk::NotInList);
    let values: Vec<&str> = row
        .values
        .iter()
        .map(|value| match is_list {
            true => value,
            false => without_spaces(column, value),
        })
        .collect();
    check_values(dialect, column, row, &values)?;
    let mut written = write_condition(dialect, column, row.ask, &values)?;
    if row.with_null {
        let or_null = is_null(dialect, column);
        written = match written.sql.is_empty() {
            true => alone(or_null),
            false => alone(format!("({} OR {or_null})", written.sql)),
        };
    }
    Ok(written)
}

/// WHY only a number and a day: a column of dates of SQLite may hold any text, and 'a ' is another one than 'a'
fn without_spaces<'a>(column: &FilterColumn, value: &'a str) -> &'a str {
    let trimmed = value.trim();
    let is_day = trimmed.get(..DAY_SIZE).and_then(parse_day).is_some();
    match column.kind.as_str() {
        "number" if !trimmed.is_empty() => trimmed,
        "date" if is_day => trimmed,
        _ => value,
    }
}

fn check_values(
    dialect: &dyn Dialect,
    column: &FilterColumn,
    row: &FilterRow,
    values: &[&str],
) -> DbResult<()> {
    let is_list = matches!(row.ask, FilterAsk::InList | FilterAsk::NotInList);
    let wanted = match row.ask {
        FilterAsk::IsNull | FilterAsk::IsNotNull => 0,
        FilterAsk::Between => 2,
        _ => 1,
    };
    if is_list && values.is_empty() && !row.with_null {
        return Err(format!("Choose the values of \"{}\".", column.name));
    }
    if !is_list && values.len() != wanted {
        return Err(format!("\"{}\" needs its value.", column.name));
    }
    let is_text = column.kind == "text";
    let is_like = ASKS_OF_TEXTS.contains(&row.ask);
    // (an empty text is a value of a text: name = '')
    if !is_list && values.iter().any(|value| value.is_empty()) && (!is_text || is_like) {
        return Err(format!("\"{}\" needs its value.", column.name));
    }
    // WHY not for a list: its values were read from the column (SQLite keeps a text in a column of numbers)
    if column.kind == "number" && !is_list {
        for value in values {
            if !dialect.is_number(&column.type_name, value) {
                return Err(format!(
                    "{} is a number: \"{value}\" is not one.",
                    column.name
                ));
            }
        }
    }
    Ok(())
}

fn is_null(dialect: &dyn Dialect, column: &FilterColumn) -> String {
    format!("{} IS NULL", dialect.quote(&column.name))
}

fn write_condition(
    dialect: &dyn Dialect,
    column: &FilterColumn,
    ask: FilterAsk,
    values: &[&str],
) -> DbResult<Written> {
    let sign = match ask {
        FilterAsk::IsNull => return Ok(alone(is_null(dialect, column))),
        FilterAsk::IsNotNull => {
            return Ok(alone(format!(
                "{} IS NOT NULL",
                dialect.quote(&column.name)
            )))
        }
        FilterAsk::Contains => return Ok(alone(write_like(dialect, column, values[0], "%", "%"))),
        FilterAsk::StartsWith => return Ok(alone(write_like(dialect, column, values[0], "", "%"))),
        FilterAsk::EndsWith => return Ok(alone(write_like(dialect, column, values[0], "%", ""))),
        FilterAsk::InList => return write_list(dialect, column, "IN", values),
        FilterAsk::NotInList => return write_list(dialect, column, "NOT IN", values),
        FilterAsk::Between => return write_between(dialect, column, values[0], values[1]),
        FilterAsk::Equals => return Ok(alone(dialect.equals(column, values[0])?)),
        FilterAsk::NotEquals => "<>",
        FilterAsk::Less => "<",
        FilterAsk::LessOrEqual => "<=",
        FilterAsk::Greater => ">",
        FilterAsk::GreaterOrEqual => ">=",
        FilterAsk::Sql => return Err("A row of SQL has no column.".to_string()),
    };
    let is_list = ask == FilterAsk::NotEquals;
    let (term, literals) = dialect.compared(column, values, is_list)?;
    // (a column of SQLite without a type holds 5 and '5': one value, two literals)
    if literals.len() > 1 {
        return Ok(alone(format!("{term} NOT IN ({})", literals.join(", "))));
    }
    Ok(alone(format!("{term} {sign} {}", literals[0])))
}

/// "" for no value (only the rows with NULL are asked: with_null)
fn write_list(
    dialect: &dyn Dialect,
    column: &FilterColumn,
    word: &str,
    values: &[&str],
) -> DbResult<Written> {
    if values.is_empty() {
        return Ok(alone(String::new()));
    }
    let (term, literals) = dialect.compared(column, values, true)?;
    Ok(alone(format!("{term} {word} ({})", literals.join(", "))))
}

/// from <= the column <= to. WHY the day after it when the column has hours: '2026-11-30' is its first moment, so the
/// rest of the last day would be left out without a word
fn write_between(
    dialect: &dyn Dialect,
    column: &FilterColumn,
    from: &str,
    to: &str,
) -> DbResult<Written> {
    let next = match column.kind == "date" && dialect.has_hours(&column.type_name) {
        true => day_after(to),
        false => None,
    };
    let Some(next) = next else {
        let (term, literals) = dialect.compared(column, &[from, to], false)?;
        return Ok(alone(format!(
            "{term} BETWEEN {} AND {}",
            literals[0], literals[1]
        )));
    };
    let (term, literals) = dialect.compared(column, &[from, &next], false)?;
    Ok(Written {
        sql: format!("{term} >= {} AND {term} < {}", literals[0], literals[1]),
        is_list: true,
    })
}

/// The letters of "2026-11-30"
const DAY_SIZE: usize = 10;
const LIKE_ESCAPE: char = '!';

/// WHY an escape of its own only when it is needed: a % or a _ of the text is a letter, not a wildcard, and a backslash
/// is the escape of LIKE until another one is named
fn write_like(
    dialect: &dyn Dialect,
    column: &FilterColumn,
    text: &str,
    before: &str,
    after: &str,
) -> String {
    let (term, like) = dialect.like(column);
    let needs_escape = text.contains(['%', '_', '\\']);
    if !needs_escape {
        let pattern = dialect.text_literal(&format!("{before}{text}{after}"));
        return format!("{term} {like} {pattern}");
    }
    let mut escaped = String::new();
    for letter in text.chars() {
        if matches!(letter, LIKE_ESCAPE | '%' | '_') {
            escaped.push(LIKE_ESCAPE);
        }
        escaped.push(letter);
    }
    let pattern = dialect.text_literal(&format!("{before}{escaped}{after}"));
    format!("{term} {like} {pattern} ESCAPE '{LIKE_ESCAPE}'")
}

// *** THE DAYS

/// "2026-12-01" for "2026-11-30"; None for a text that is not a day alone
pub(crate) fn day_after(day: &str) -> Option<String> {
    let (year, month, date) = parse_day(day)?;
    if date < days_of_month(year, month) {
        return Some(day_text(year, month, date + 1));
    }
    if month < 12 {
        return Some(day_text(year, month + 1, 1));
    }
    (year < 9999).then(|| day_text(year + 1, 1, 1))
}

fn day_before(day: &str) -> Option<String> {
    let (year, month, date) = parse_day(day)?;
    if date > 1 {
        return Some(day_text(year, month, date - 1));
    }
    if month > 1 {
        return Some(day_text(year, month - 1, days_of_month(year, month - 1)));
    }
    (year > 1).then(|| day_text(year - 1, 12, 31))
}

fn parse_day(day: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = day.split('-').collect();
    let [year, month, date] = parts[..] else {
        return None;
    };
    let is_day = [(year, 4), (month, 2), (date, 2)]
        .iter()
        .all(|(part, size)| part.len() == *size && part.bytes().all(|byte| byte.is_ascii_digit()));
    if !is_day {
        return None;
    }
    let (year, month, date) = (year.parse().ok()?, month.parse().ok()?, date.parse().ok()?);
    let is_real =
        year > 0 && (1..=12).contains(&month) && (1..=days_of_month(year, month)).contains(&date);
    is_real.then_some((year, month, date))
}

fn days_of_month(year: u32, month: u32) -> u32 {
    let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn day_text(year: u32, month: u32, date: u32) -> String {
    format!("{year:04}-{month:02}-{date:02}")
}

// *** A CONDITION READ BACK INTO ITS ROWS

/// The rows of a condition: the ones this file writes (also when the person wrote the same by hand: city = 'Roma'),
/// anything else in rows of SQL as it was written
pub(crate) fn read_filter(
    dialect: &dyn Dialect,
    columns: &[FilterColumn],
    filter: &str,
) -> Vec<FilterRow> {
    let columns = &by_base_type(columns);
    let filter = filter.trim();
    if filter.is_empty() {
        return Vec::new();
    }
    let Some(groups) = split_filter(filter) else {
        return vec![sql_row(filter)];
    };
    let mut rows = Vec::new();
    for group in groups {
        let first = rows.len();
        for part in group {
            read_part(dialect, columns, part, &mut rows);
        }
        join_ranges(dialect, columns, &mut rows, first);
        if first > 0 {
            rows[first].is_or = true;
        }
    }
    rows
}

fn sql_row(sql: &str) -> FilterRow {
    FilterRow {
        ask: FilterAsk::Sql,
        values: vec![sql.to_string()],
        ..FilterRow::default()
    }
}

/// The rows of a part of a list joined with AND: one, or the ones in its parentheses
fn read_part(
    dialect: &dyn Dialect,
    columns: &[FilterColumn],
    part: &str,
    rows: &mut Vec<FilterRow>,
) {
    if let Some(row) = read_row(dialect, columns, part) {
        rows.push(row);
        return;
    }
    let Some(inner) = strip_parentheses(part) else {
        rows.push(sql_row(part));
        return;
    };
    match split_filter(inner) {
        Some(groups) if groups.len() == 1 => {
            for part in &groups[0] {
                read_part(dialect, columns, part, rows);
            }
        }
        // WHY in one row: the window has no OR in a group of ANDs
        _ => rows.push(sql_row(inner)),
    }
}

/// ">= a day" and "< a day" of one column, one after the other: a range of days (write_between)
fn join_ranges(
    dialect: &dyn Dialect,
    columns: &[FilterColumn],
    rows: &mut Vec<FilterRow>,
    first: usize,
) {
    let mut place = first;
    while place + 1 < rows.len() {
        if let Some(range) = range_of(dialect, columns, &rows[place], &rows[place + 1]) {
            rows[place] = range;
            rows.remove(place + 1);
        }
        place += 1;
    }
}

fn range_of(
    dialect: &dyn Dialect,
    columns: &[FilterColumn],
    from: &FilterRow,
    to: &FilterRow,
) -> Option<FilterRow> {
    // (a range has no "or NULL" of its own: the two limits that take a NULL stay two rows)
    let is_range = from.ask == FilterAsk::GreaterOrEqual
        && to.ask == FilterAsk::Less
        && from.column == to.column
        && !from.with_null
        && !to.with_null;
    if !is_range {
        return None;
    }
    let column = columns.iter().find(|column| column.name == from.column)?;
    let has_hours = column.kind == "date" && dialect.has_hours(&column.type_name);
    let (first, last) = (from.values.first()?, day_before(to.values.first()?)?);
    let is_days = parse_day(first).is_some() && *first <= last;
    (has_hours && is_days).then(|| FilterRow {
        column: from.column.clone(),
        ask: FilterAsk::Between,
        values: vec![first.clone(), last],
        ..FilterRow::default()
    })
}

/// The row of a condition; None when no row writes it. WHY tried and written again: the one that gives the same words
/// back is right, whatever the kind of database writes around its values
fn read_row(dialect: &dyn Dialect, columns: &[FilterColumn], part: &str) -> Option<FilterRow> {
    let tokens = tokens_of(part, dialect.name_mark())?;
    let column = tokens.iter().find_map(|token| {
        columns.iter().find(|column| match token {
            Token::Name(name) => *name == column.name,
            Token::Word(word) => dialect.is_same_name(word, &column.name),
            _ => false,
        })
    })?;
    let literals = tokens.iter().filter_map(Token::value).collect();
    let values = dialect.values_of(&column.type_name, literals);
    let asks = asks_of(&column.kind);
    for ask in asks {
        for with_null in [false, true] {
            let row = FilterRow {
                is_or: false,
                column: column.name.clone(),
                ask,
                values: values_for(ask, &values),
                with_null,
            };
            let Ok(written) = write_row(dialect, columns, &row, false) else {
                continue;
            };
            let again = tokens_of(&written.sql, dialect.name_mark());
            if again.is_some_and(|again| are_same(dialect, column, &tokens, &again)) {
                return Some(row);
            }
        }
    }
    None
}

/// The values of a condition as a row of an ask has them
fn values_for(ask: FilterAsk, values: &[String]) -> Vec<String> {
    let taken = match ask {
        FilterAsk::IsNull | FilterAsk::IsNotNull => 0,
        FilterAsk::Between => 2,
        FilterAsk::InList | FilterAsk::NotInList => values.len(),
        _ => 1,
    };
    let mut taken: Vec<String> = values.iter().take(taken).cloned().collect();
    match ask {
        FilterAsk::Contains => return vec![like_text(taken.first(), "%", "%")],
        FilterAsk::StartsWith => return vec![like_text(taken.first(), "", "%")],
        FilterAsk::EndsWith => return vec![like_text(taken.first(), "%", "")],
        // WHY once: SQLite writes 5 and '5' for one value
        FilterAsk::InList | FilterAsk::NotInList => {
            let mut seen = std::collections::HashSet::new();
            taken.retain(|value| seen.insert(value.clone()));
        }
        _ => {}
    }
    taken
}

/// The text of a pattern of write_like (with or without its escapes: the one that is written back the same is taken)
fn like_text(pattern: Option<&String>, before: &str, after: &str) -> String {
    let Some(text) = pattern
        .and_then(|pattern| pattern.strip_prefix(before))
        .and_then(|rest| rest.strip_suffix(after))
    else {
        return String::new();
    };
    let has_escapes = ["!%", "!_", "!!"].iter().any(|pair| text.contains(pair));
    if !has_escapes {
        return text.to_string();
    }
    let mut out = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            LIKE_ESCAPE => out.extend(letters.next()),
            _ => out.push(letter),
        }
    }
    out
}

// *** THE WORDS OF A CONDITION

#[derive(Clone, Debug, PartialEq)]
enum Token {
    /// A name in its quotes
    Name(String),
    Word(String),
    Text(String),
    Number(String),
    /// X'...': bytes, or a text written by its bytes
    Hex(String),
    /// E'...' of PostgreSQL, read. WHY not a Text: '\\' is one backslash in it and two in another
    Escaped(String),
    Sign(String),
}

impl Token {
    fn value(&self) -> Option<String> {
        match self {
            Token::Text(text) | Token::Number(text) | Token::Escaped(text) => Some(text.clone()),
            Token::Hex(hex) => text_of_hex(hex),
            _ => None,
        }
    }
}

fn text_of_hex(hex: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

fn are_same(dialect: &dyn Dialect, column: &FilterColumn, one: &[Token], other: &[Token]) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .all(|(one, other)| is_same(dialect, column, one, other))
}

/// one: of the person; other: of write_row
fn is_same(dialect: &dyn Dialect, column: &FilterColumn, one: &Token, other: &Token) -> bool {
    match (one, other) {
        (Token::Word(word), Token::Name(name)) | (Token::Name(name), Token::Word(word)) => {
            dialect.is_same_name(word, name)
        }
        (Token::Word(one), Token::Word(other)) => one.eq_ignore_ascii_case(other),
        // (a number in quotes is the same number to a column of numbers: balance > '100'. Not to one of texts: code = 12
        // finds '0012' too in MySQL, code = '12' does not)
        (Token::Text(one), Token::Number(other)) => column.kind == "number" && one == other,
        (Token::Number(one), Token::Text(other)) => {
            column.kind == "number" && dialect.is_quoted_number_same() && one == other
        }
        _ => one == other,
    }
}

const PAIRED_SIGNS: &[&str] = &["<>", "!=", "<=", ">=", "::"];

/// None: a text with a quote that is not closed
fn tokens_of(sql: &str, name_mark: char) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = sql.trim_start();
    while let Some(first) = rest.chars().next() {
        let size = if matches!(first, '\'' | '"' | '`') {
            let (text, size) = quoted_text(rest, first)?;
            let token = quoted_token(&mut tokens, text, first, name_mark)?;
            tokens.push(token);
            size
        } else if first.is_ascii_digit() || starts_negative(rest, tokens.last()) {
            let size = number_size(rest);
            tokens.push(Token::Number(rest[..size].to_string()));
            size
        } else if first.is_alphanumeric() || first == '_' {
            let size = word_size(rest);
            tokens.push(Token::Word(rest[..size].to_string()));
            size
        } else {
            let pair = PAIRED_SIGNS.iter().find(|pair| rest.starts_with(**pair));
            let sign = pair.map_or_else(|| first.to_string(), |pair| pair.to_string());
            let size = sign.len();
            let is_other_unequal = sign == "!=";
            tokens.push(Token::Sign(match is_other_unequal {
                true => "<>".to_string(),
                false => sign,
            }));
            size
        };
        rest = rest[size..].trim_start();
    }
    Some(tokens)
}

/// X'0A' and E'\x0a' take their letter with them; None: an escape literal_of() does not write
fn quoted_token(
    tokens: &mut Vec<Token>,
    text: String,
    quote: char,
    name_mark: char,
) -> Option<Token> {
    if quote == name_mark {
        return Some(Token::Name(text));
    }
    let mark = match tokens.last() {
        Some(Token::Word(word)) if quote == '\'' => word.to_lowercase(),
        _ => String::new(),
    };
    if mark == "x" {
        tokens.pop();
        return Some(Token::Hex(text));
    }
    if mark == "e" {
        tokens.pop();
        return unescaped(&text).map(Token::Escaped);
    }
    Some(Token::Text(text))
}

/// The text of the letters of E'...' (pg_schema::literal_of): \\, \x0a, \u0085
fn unescaped(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let size = match rest.chars().next()? {
            '\\' => {
                out.push('\\');
                rest = &rest[1..];
                continue;
            }
            'x' => 2,
            'u' => 4,
            _ => return None,
        };
        let code = u32::from_str_radix(rest.get(1..1 + size)?, 16).ok()?;
        out.push(char::from_u32(code)?);
        rest = &rest[1 + size..];
    }
    Some(out + rest)
}

/// The text in the quotes at the start of rest, and the size of the whole ('it''s': it's, 7)
fn quoted_text(rest: &str, quote: char) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut letters = rest.char_indices().skip(1).peekable();
    while let Some((at, letter)) = letters.next() {
        if letter != quote {
            text.push(letter);
            continue;
        }
        if letters.peek().is_some_and(|(_, next)| *next == quote) {
            letters.next();
            text.push(quote);
            continue;
        }
        return Some((text, at + quote.len_utf8()));
    }
    None
}

/// -5 after a sign is a number; "a -5" is a and its minus
fn starts_negative(rest: &str, before: Option<&Token>) -> bool {
    let is_number = rest
        .strip_prefix('-')
        .is_some_and(|digits| digits.starts_with(|letter: char| letter.is_ascii_digit()));
    let is_after_value = match before {
        Some(Token::Sign(sign)) => sign == ")",
        Some(Token::Word(word)) => !["and", "between"].contains(&word.to_lowercase().as_str()),
        Some(_) => true,
        None => false,
    };
    is_number && !is_after_value
}

fn word_size(rest: &str) -> usize {
    rest.find(|letter: char| !letter.is_alphanumeric() && letter != '_')
        .unwrap_or(rest.len())
}

/// "-12.5e+3": the letters of a number
fn number_size(rest: &str) -> usize {
    let mut before = ' ';
    for (at, letter) in rest.char_indices() {
        let is_sign = matches!(letter, '-' | '+') && (at == 0 || matches!(before, 'e' | 'E'));
        if !(letter.is_alphanumeric() || letter == '.' || is_sign) {
            return at;
        }
        before = letter;
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use super::{day_after, day_before, is_plain_number, read_filter, write_filter, Dialect};
    use crate::mysql_links::MySqlDialect;
    use crate::pg_schema::PostgresDialect;
    use crate::sqlite_schema::SqliteDialect;
    use crate::{FilterAsk, FilterColumn, FilterRow};

    /// The columns of a table: the name, the kind, the type in each kind of database
    const COLUMNS: [(&str, &str, [&str; 3]); 8] = [
        ("id", "number", ["int", "integer", "INTEGER"]),
        (
            "city",
            "text",
            ["varchar(60)", "character varying(60)", "TEXT"],
        ),
        (
            "balance",
            "number",
            ["decimal(12,2)", "numeric(12,2)", "NUMERIC"],
        ),
        ("score", "number", ["float", "real", "REAL"]),
        (
            "created_at",
            "date",
            ["datetime", "timestamp without time zone", "DATETIME"],
        ),
        ("born", "date", ["date", "date", "DATE"]),
        ("prefs", "json", ["json", "jsonb", "JSON"]),
        ("odd `\"name", "text", ["text", "text", ""]),
    ];

    fn dialects() -> [(&'static dyn Dialect, Vec<FilterColumn>); 3] {
        let columns_of = |kind: usize| {
            COLUMNS
                .iter()
                .map(|(name, column_kind, types)| FilterColumn {
                    name: name.to_string(),
                    kind: column_kind.to_string(),
                    type_name: types[kind].to_string(),
                    base_type: None,
                })
                .collect()
        };
        [
            (&MySqlDialect, columns_of(0)),
            (&PostgresDialect, columns_of(1)),
            (&SqliteDialect, columns_of(2)),
        ]
    }

    fn row(column: &str, ask: FilterAsk, values: &[&str]) -> FilterRow {
        FilterRow {
            column: column.to_string(),
            ask,
            values: values.iter().map(|value| value.to_string()).collect(),
            ..FilterRow::default()
        }
    }

    fn or(row: FilterRow) -> FilterRow {
        FilterRow { is_or: true, ..row }
    }

    fn with_null(row: FilterRow) -> FilterRow {
        FilterRow {
            with_null: true,
            ..row
        }
    }

    /// The text of the rows in the three kinds; each is read back into the same rows
    fn written(rows: &[FilterRow]) -> [String; 3] {
        dialects().map(|(dialect, columns)| {
            let text = write_filter(dialect, &columns, rows);
            assert!(
                text.errors.iter().all(String::is_empty),
                "{:?}",
                text.errors
            );
            let read = read_filter(dialect, &columns, &text.filter);
            assert_eq!(read, rows, "{}", text.filter);
            text.filter
        })
    }

    #[test]
    fn a_row_is_written_as_its_kind_of_database_reads_it() {
        use FilterAsk::*;
        let cases = [
            (
                row("city", Equals, &["Roma"]),
                ["`city` = 'Roma'", "\"city\" = 'Roma'", "\"city\" = 'Roma'"],
            ),
            (
                row("city", Equals, &[""]),
                ["`city` = ''", "\"city\" = ''", "\"city\" = ''"],
            ),
            (
                row("id", NotEquals, &["-5"]),
                ["`id` <> -5", "\"id\" <> -5", "\"id\" <> -5"],
            ),
            (
                row("balance", Greater, &["100.50"]),
                [
                    "`balance` > 100.50",
                    "\"balance\" > 100.50",
                    "\"balance\" > 100.50",
                ],
            ),
            (
                row("score", Less, &["0.1"]),
                [
                    "(`score` * 1E0) < 1.0000000149011612e-1",
                    "\"score\" < '0.1'",
                    "\"score\" < 0.1",
                ],
            ),
            (
                row("id", Between, &["1", "5"]),
                [
                    "`id` BETWEEN 1 AND 5",
                    "\"id\" BETWEEN 1 AND 5",
                    "\"id\" BETWEEN 1 AND 5",
                ],
            ),
            (
                row("city", InList, &["Roma", "it's"]),
                [
                    "`city` IN ('Roma', 'it''s')",
                    "\"city\" IN ('Roma', 'it''s')",
                    "\"city\" IN ('Roma', 'it''s')",
                ],
            ),
            (
                with_null(row("city", NotInList, &["Roma"])),
                [
                    "(`city` NOT IN ('Roma') OR `city` IS NULL)",
                    "(\"city\" NOT IN ('Roma') OR \"city\" IS NULL)",
                    "(\"city\" NOT IN ('Roma') OR \"city\" IS NULL)",
                ],
            ),
            (
                with_null(row("city", NotEquals, &["Roma"])),
                [
                    "(`city` <> 'Roma' OR `city` IS NULL)",
                    "(\"city\" <> 'Roma' OR \"city\" IS NULL)",
                    "(\"city\" <> 'Roma' OR \"city\" IS NULL)",
                ],
            ),
            (
                row("city", Contains, &["smith"]),
                [
                    "`city` LIKE '%smith%'",
                    "\"city\" ILIKE '%smith%'",
                    "\"city\" LIKE '%smith%'",
                ],
            ),
            (
                row("city", StartsWith, &["50%_!"]),
                [
                    "`city` LIKE '50!%!_!!%' ESCAPE '!'",
                    "\"city\" ILIKE '50!%!_!!%' ESCAPE '!'",
                    "\"city\" LIKE '50!%!_!!%' ESCAPE '!'",
                ],
            ),
            (
                row("city", EndsWith, &["!"]),
                [
                    "`city` LIKE '%!'",
                    "\"city\" ILIKE '%!'",
                    "\"city\" LIKE '%!'",
                ],
            ),
            (
                row("prefs", IsNull, &[]),
                ["`prefs` IS NULL", "\"prefs\" IS NULL", "\"prefs\" IS NULL"],
            ),
            (
                row("city", IsNotNull, &[]),
                [
                    "`city` IS NOT NULL",
                    "\"city\" IS NOT NULL",
                    "\"city\" IS NOT NULL",
                ],
            ),
            (
                row("odd `\"name", NotEquals, &["5"]),
                [
                    "`odd ``\"name` <> '5'",
                    "\"odd `\"\"name\" <> '5'",
                    "\"odd `\"\"name\" NOT IN (5, '5')",
                ],
            ),
        ];
        for (row, texts) in cases {
            assert_eq!(written(&[row]), texts);
        }
    }

    #[test]
    fn the_last_day_of_a_range_is_whole() {
        let days = row(
            "created_at",
            FilterAsk::Between,
            &["2026-11-01", "2026-11-30"],
        );
        assert_eq!(
            written(std::slice::from_ref(&days))[0],
            "`created_at` >= '2026-11-01' AND `created_at` < '2026-12-01'"
        );
        // a column of days has no hours
        let born = row("born", FilterAsk::Between, &["2026-11-01", "2026-11-30"]);
        assert_eq!(
            written(&[born])[0],
            "`born` BETWEEN '2026-11-01' AND '2026-11-30'"
        );
        // an end with its hour is that moment
        let hours = row(
            "created_at",
            FilterAsk::Between,
            &["2026-11-01", "2026-11-30 12:00"],
        );
        assert_eq!(
            written(&[hours])[1],
            "\"created_at\" BETWEEN '2026-11-01' AND '2026-11-30 12:00'"
        );
        // beside an OR it stands in parentheses, and it stays one row among others
        let rows = [
            row("id", FilterAsk::Greater, &["5"]),
            or(days.clone()),
            or(days),
            row("city", FilterAsk::IsNull, &[]),
        ];
        assert_eq!(
            written(&rows)[0],
            "`id` > 5 OR (`created_at` >= '2026-11-01' AND `created_at` < '2026-12-01') OR \
             (`created_at` >= '2026-11-01' AND `created_at` < '2026-12-01' AND `city` IS NULL)"
        );
    }

    #[test]
    fn and_goes_together_before_or() {
        let rows = [
            row("city", FilterAsk::Equals, &["Roma"]),
            row("id", FilterAsk::Greater, &["5"]),
            or(row("id", FilterAsk::Equals, &["0"])),
            or(row("city", FilterAsk::IsNull, &[])),
            row("id", FilterAsk::Equals, &["7"]),
        ];
        assert_eq!(
            written(&rows)[0],
            "(`city` = 'Roma' AND `id` > 5) OR `id` = 0 OR (`city` IS NULL AND `id` = 7)"
        );
        assert_eq!(written(&rows[..2])[0], "`city` = 'Roma' AND `id` > 5");
        assert_eq!(written(&[])[0], "");
    }

    #[test]
    fn a_wrong_row_says_why() {
        use FilterAsk::*;
        let (dialect, columns) = &dialects()[0];
        let rows = [
            row("city", Equals, &["Roma"]),
            row("balance", Greater, &["1oo"]),
            row("gone", Equals, &["1"]),
            row("prefs", Equals, &["1"]),
            row("city", Less, &["a"]),
            row("id", Between, &["1"]),
            row("city", InList, &[]),
            row("city", Contains, &[""]),
            row("", Sql, &[" "]),
        ];
        let text = write_filter(*dialect, columns, &rows);
        assert_eq!(text.filter, "");
        assert_eq!(text.errors[0], "");
        assert_eq!(text.errors[1], "balance is a number: \"1oo\" is not one.");
        assert!(text.errors[2..].iter().all(|error| !error.is_empty()));
    }

    #[test]
    fn what_the_person_wrote_by_hand_is_read_when_it_is_plain() {
        let (dialect, columns) = &dialects()[0];
        let read = |filter: &str| read_filter(*dialect, columns, filter);
        assert_eq!(
            read("city = 'Roma' and (balance > '100' AND Id in (1, 2)) and city is not null"),
            vec![
                row("city", FilterAsk::Equals, &["Roma"]),
                row("balance", FilterAsk::Greater, &["100"]),
                row("id", FilterAsk::InList, &["1", "2"]),
                row("city", FilterAsk::IsNotNull, &[]),
            ]
        );
        assert_eq!(
            read("id between 1 and -5 or id != 3"),
            vec![
                row("id", FilterAsk::Between, &["1", "-5"]),
                or(row("id", FilterAsk::NotEquals, &["3"])),
            ]
        );
        let (postgres, columns) = &dialects()[1];
        // a name with no quotes is read in small letters, and "Id" in quotes is another column
        assert_eq!(
            read_filter(*postgres, columns, "ID = 5"),
            vec![row("id", FilterAsk::Equals, &["5"])]
        );
        assert_eq!(
            read_filter(*postgres, columns, "\"ID\" = 5")[0].ask,
            FilterAsk::Sql
        );
        // LIKE counts the case there: it is not the "contains" of the window
        assert_eq!(
            read_filter(*postgres, columns, "city LIKE '%a%'")[0].ask,
            FilterAsk::Sql
        );
    }

    #[test]
    fn what_is_no_row_stays_as_it_was_written() {
        let (dialect, columns) = &dialects()[0];
        let sql = |text: &str| row("", FilterAsk::Sql, &[text]);
        for filter in [
            "id IN (SELECT customer_id FROM orders)",
            "id = city",
            "id + 1 = 5",
            "lower(city) = 'roma'",
            "city LIKE 'a%b'",
            "city = 'it\\'s'",
            "a = 1 || b = 2",
            "NOT city = 'Roma'",
            "city = \"Roma",
        ] {
            let rows = read_filter(*dialect, columns, filter);
            assert_eq!(rows, vec![sql(filter)]);
            assert_eq!(write_filter(*dialect, columns, &rows).filter, filter);
        }
        let rows = read_filter(*dialect, columns, "(id = 1 OR id = 2) AND city = 'Roma'");
        assert_eq!(
            rows,
            vec![
                sql("id = 1 OR id = 2"),
                row("city", FilterAsk::Equals, &["Roma"])
            ]
        );
        assert_eq!(
            write_filter(*dialect, columns, &rows).filter,
            "(id = 1 OR id = 2) AND `city` = 'Roma'"
        );
    }

    #[test]
    fn the_day_after_and_the_day_before() {
        for (day, next) in [
            ("2026-11-30", "2026-12-01"),
            ("2026-12-31", "2027-01-01"),
            ("2024-02-28", "2024-02-29"),
            ("2026-02-28", "2026-03-01"),
            ("1900-02-28", "1900-03-01"),
        ] {
            assert_eq!(day_after(day).as_deref(), Some(next));
            assert_eq!(day_before(next).as_deref(), Some(day));
        }
        for text in [
            "2026-02-30",
            "2026-11-30 10:00",
            "30.11.2026",
            "0000-00-00",
            "",
            "9999-12-31",
        ] {
            assert_eq!(day_after(text), None, "{text}");
        }
    }

    #[test]
    fn a_plain_number() {
        for text in ["5", "-3", "12.50", "007"] {
            assert!(is_plain_number(text), "{text}");
        }
        for text in ["", "-", "1.", ".5", "1e3", "1oo", "1.2.3", "+5", "١"] {
            assert!(!is_plain_number(text), "{text}");
        }
    }
}
