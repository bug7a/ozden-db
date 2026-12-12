// Bismillah
//
// mysql_schema.rs - Ozden DB v0.3
// A CHANGE OF THE STRUCTURE OF A MYSQL TABLE: the statement of a SchemaChange (ALTER TABLE, CREATE, RENAME, DROP),
// and the definition of a column read back from information_schema. The type of a column is read word by word against
// the types MySQL and MariaDB know, and written again: what the person writes never goes into the statement as it is.
// A column this file can not write again exactly (a generated one, a default of another expression, a spatial type)
// is locked: the page says why, and it is changed in the SQL tab. WHY so strict: a CHANGE COLUMN writes the whole
// column again, and a part left out (a collation, a default) would change it without a word.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::grid::check_new_columns;
use crate::import::hex_bytes;
use crate::mysql::quote;
use crate::written::{check_default, Keeper};
use crate::{ColumnDefault, ColumnDefinition, DbResult, SchemaChange};
use serde::de::IgnoredAny;

/// The longest name of a table, a column or an index
const NAME_MAX_CHARS: usize = 64;
/// The types a column can take here (the others are written in the SQL tab)
const KNOWN_TYPES: &[&str] = &[
    "tinyint",
    "smallint",
    "mediumint",
    "int",
    "integer",
    "bigint",
    "decimal",
    "dec",
    "numeric",
    "fixed",
    "float",
    "double",
    "real",
    "bool",
    "boolean",
    "bit",
    "date",
    "datetime",
    "timestamp",
    "time",
    "year",
    "char",
    "varchar",
    "binary",
    "varbinary",
    "tinyblob",
    "blob",
    "mediumblob",
    "longblob",
    "tinytext",
    "text",
    "mediumtext",
    "longtext",
    "enum",
    "set",
    "json",
    "uuid",
    "inet4",
    "inet6",
];
/// The types whose values are texts of a character set (they keep their CHARACTER SET and COLLATE)
pub(crate) const TEXT_TYPES: &[&str] = &[
    "char",
    "varchar",
    "tinytext",
    "text",
    "mediumtext",
    "longtext",
    "enum",
    "set",
];
/// A default of these types is written by the server in a form of its own (b'1', 0x61): it is changed in the SQL tab
const RAW_DEFAULT_TYPES: &[&str] = &[
    "bit",
    "binary",
    "varbinary",
    "tinyblob",
    "blob",
    "mediumblob",
    "longblob",
];
/// The digits the server writes of a default of a FLOAT
pub(crate) const FLOAT_SHOWN_DIGITS: usize = 6;
/// The collation MariaDB gives a JSON column (another one would change if it were written as JSON again)
const MARIADB_JSON_COLLATION: &str = "utf8mb4_bin";
const TYPE_WORDS: &[&str] = &["unsigned", "signed", "zerofill"];
/// The names of the time of now a default or an ON UPDATE may have (written as CURRENT_TIMESTAMP)
const NOW_NAMES: &[&str] = &["CURRENT_TIMESTAMP", "NOW", "LOCALTIME", "LOCALTIMESTAMP"];
const FRACTION_MAX: u32 = 6;
/// The words of EXTRA this file writes again (another word locks the column)
const KNOWN_EXTRA: &[&str] = &["auto_increment", "default_generated"];
const ON_UPDATE: &str = "on update ";
const NEW_TABLE_KEY: &str = "id";

const EXPRESSION_TEXT: &str =
    "The default can be a value, NULL or CURRENT_TIMESTAMP: another expression is written in the SQL tab.";

/// A column as information_schema.COLUMNS gives it
pub(crate) struct ColumnRow {
    pub name: String,
    pub column_type: String,
    pub is_nullable: bool,
    pub default_value: Option<String>,
    pub extra: String,
    pub comment: String,
    pub charset: Option<String>,
    pub collation: Option<String>,
}

/// What the statement of a change needs to know of the server and of the table
pub(crate) struct SchemaContext<'a> {
    /// false: the session has NO_BACKSLASH_ESCAPES (a backslash in a text is a backslash)
    pub backslashes: bool,
    /// The columns of the table (an index is checked against them)
    pub columns: &'a [String],
}

#[derive(Debug, PartialEq)]
pub(crate) enum TypeArgs {
    None,
    /// "80", "12,2"
    Numbers(String),
    /// The values of an ENUM or a SET
    Values(Vec<String>),
}

#[derive(Debug, PartialEq)]
pub(crate) struct ParsedType {
    pub base: String,
    pub args: TypeArgs,
    pub words: Vec<String>,
}

/// The statement of a change. table is the table it changes (createTable: the name of the new one).
pub(crate) fn statement_of(
    database: &str,
    table: &str,
    change: &SchemaChange,
    context: &SchemaContext,
) -> DbResult<String> {
    check_name(table, "table")?;
    let target = format!("{}.{}", quote(database), quote(table));
    match change {
        SchemaChange::AddColumn { column, after } => {
            let position = match after.as_deref() {
                None => String::new(),
                Some("") => " FIRST".to_string(),
                Some(name) => format!(" AFTER {}", quote(name)),
            };
            Ok(format!(
                "ALTER TABLE {target} ADD COLUMN {}{position}",
                column_sql(column, context.backslashes)?
            ))
        }
        SchemaChange::ChangeColumn { name, column } => Ok(format!(
            "ALTER TABLE {target} CHANGE COLUMN {} {}",
            quote(name),
            column_sql(column, context.backslashes)?
        )),
        SchemaChange::DropColumn { name } => {
            Ok(format!("ALTER TABLE {target} DROP COLUMN {}", quote(name)))
        }
        SchemaChange::AddIndex {
            name,
            columns,
            is_unique,
        } => add_index_sql(&target, name, columns, *is_unique, context.columns),
        SchemaChange::DropIndex { name } => {
            if name.eq_ignore_ascii_case("PRIMARY") {
                return Err(
                    "The primary key is changed in the SQL tab: the rows are found by it."
                        .to_string(),
                );
            }
            Ok(format!("ALTER TABLE {target} DROP INDEX {}", quote(name)))
        }
        SchemaChange::RenameTable { new_name } => {
            check_name(new_name, "table")?;
            Ok(format!(
                "RENAME TABLE {target} TO {}.{}",
                quote(database),
                quote(new_name)
            ))
        }
        SchemaChange::DropTable => Ok(format!("DROP TABLE {target}")),
        SchemaChange::CreateTable { columns } => {
            check_new_columns(columns, NEW_TABLE_KEY)?;
            let key = quote(NEW_TABLE_KEY);
            let mut parts = vec![format!("{key} INT UNSIGNED NOT NULL AUTO_INCREMENT")];
            for column in columns {
                parts.push(column_sql(column, context.backslashes)?);
            }
            parts.push(format!("PRIMARY KEY ({key})"));
            Ok(format!("CREATE TABLE {target} ({})", parts.join(", ")))
        }
    }
}

fn add_index_sql(
    target: &str,
    name: &str,
    columns: &[String],
    is_unique: bool,
    table_columns: &[String],
) -> DbResult<String> {
    if !name.is_empty() {
        check_name(name, "index")?;
        if name.eq_ignore_ascii_case("PRIMARY") {
            return Err(
                "The primary key is changed in the SQL tab: the rows are found by it.".to_string(),
            );
        }
    }
    if columns.is_empty() {
        return Err("An index needs at least one column.".to_string());
    }
    let parts = columns
        .iter()
        .map(|column| index_part(column, table_columns))
        .collect::<DbResult<Vec<String>>>()?;
    let kind = if is_unique { "UNIQUE INDEX" } else { "INDEX" };
    let named = if name.is_empty() {
        String::new()
    } else {
        format!(" {}", quote(name))
    };
    Ok(format!(
        "ALTER TABLE {target} ADD {kind}{named} ({})",
        parts.join(", ")
    ))
}

/// A column of an index: its name, or "name(10)" for the first 10 characters of a long text
fn index_part(text: &str, table_columns: &[String]) -> DbResult<String> {
    let text = text.trim();
    if table_columns.iter().any(|column| column == text) {
        return Ok(quote(text));
    }
    if let Some((name, length)) = split_prefix(text) {
        if table_columns.iter().any(|column| column == name) {
            return Ok(format!("{}({length})", quote(name)));
        }
    }
    Err(format!("There is no column \"{text}\" in the table."))
}

fn split_prefix(text: &str) -> Option<(&str, u32)> {
    let inner = text.strip_suffix(')')?;
    let open = inner.rfind('(')?;
    let length: u32 = inner[open + 1..].trim().parse().ok()?;
    if length == 0 {
        return None;
    }
    Some((inner[..open].trim_end(), length))
}

/// The default of a column is checked by the rules both servers have (a JSON of MySQL takes no default)
const DEFAULT_KEEPER: Keeper = Keeper::MySql { is_mariadb: true };

/// The definition of a column in a statement: `name` type ... NULL DEFAULT ... COMMENT '...'
pub(crate) fn column_sql(column: &ColumnDefinition, backslashes: bool) -> DbResult<String> {
    check_name(&column.name, "column")?;
    let parsed = parse_type(&column.type_name)?;
    let mut sql = format!("{} {}", quote(&column.name), type_sql(&parsed, backslashes));
    if TEXT_TYPES.contains(&parsed.base.as_str()) {
        if !column.charset.is_empty() {
            sql.push_str(&format!(
                " CHARACTER SET {}",
                checked_word(&column.charset, "character set")?
            ));
        }
        if !column.collation.is_empty() {
            sql.push_str(&format!(
                " COLLATE {}",
                checked_word(&column.collation, "collation")?
            ));
        }
    }
    sql.push_str(if column.is_nullable {
        " NULL"
    } else {
        " NOT NULL"
    });
    match &column.default {
        ColumnDefault::None => {}
        ColumnDefault::Null if !column.is_nullable => {
            return Err(
                "A column that can not be NULL can not have NULL as its default.".to_string(),
            )
        }
        ColumnDefault::Null => sql.push_str(" DEFAULT NULL"),
        ColumnDefault::Text(value) => {
            check_default(column, DEFAULT_KEEPER)?;
            if parsed.base == "json" {
                check_json_default(column, value)?;
            }
            let is_bytes = RAW_DEFAULT_TYPES.contains(&parsed.base.as_str());
            // WHY: 0x41 is how the page writes bytes; in quotes it would be the four letters
            let literal = match is_bytes && hex_bytes(value).is_some() {
                true => value.clone(),
                false => text_literal(value, backslashes),
            };
            sql.push_str(&format!(" DEFAULT {literal}"))
        }
        ColumnDefault::Expression(expression) => {
            sql.push_str(&format!(" DEFAULT {}", now_expression(expression)?))
        }
    }
    if column.is_auto {
        sql.push_str(" AUTO_INCREMENT");
    }
    if !column.on_update.is_empty() {
        sql.push_str(&format!(
            " ON UPDATE {}",
            now_expression(&column.on_update)?
        ));
    }
    if !column.comment.is_empty() {
        check_comment(&column.comment)?;
        sql.push_str(&format!(
            " COMMENT {}",
            text_literal(&column.comment, backslashes)
        ));
    }
    Ok(sql)
}

// WHY: a JSON of MariaDB is a text with a CHECK: it takes any default, and then every new row without a value of the
// column fails (a JSON of MySQL takes no default)
fn check_json_default(column: &ColumnDefinition, text: &str) -> DbResult<()> {
    serde_json::from_str::<IgnoredAny>(text)
        .map(|_| ())
        .map_err(|error| {
            format!(
                "The default can not be used. \"{}\" takes a JSON: {error}.",
                column.name
            )
        })
}

// WHY: the server keeps a comment in letters of 3 bytes at most and writes a "?" for the others with no error
fn check_comment(comment: &str) -> DbResult<()> {
    match comment.chars().find(|letter| letter.len_utf8() > 3) {
        Some(letter) => Err(format!(
            "The comment can not be used: the server would keep {letter} as \"?\"."
        )),
        None => Ok(()),
    }
}

/// true: the server may show another value than the one it keeps, so written back it would be a new one
fn is_shown_as_another(parsed: &ParsedType, row: &ColumnRow) -> bool {
    let value = row.default_value.as_deref().unwrap_or_default();
    // WHY "?": it stands for every letter of 4 bytes (an emoji) in the names of an ENUM and in a default
    let is_text = TEXT_TYPES.contains(&parsed.base.as_str()) || parsed.base == "json";
    if is_text && (value.contains('?') || row.column_type.contains('?')) {
        return true;
    }
    // WHY: a FLOAT is shown with 6 digits (16777216 as 16777200)
    let is_float = parsed.base == "float" && matches!(parsed.args, TypeArgs::None);
    is_float && significant_digits(value) >= FLOAT_SHOWN_DIGITS
}

/// The digits of a number without the zeros at both ends ("0.0150": 2)
pub(crate) fn significant_digits(number: &str) -> usize {
    let mantissa = number.split(['e', 'E']).next().unwrap_or_default();
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    digits.trim_matches('0').len()
}

/// MariaDB keeps a JSON column as a LONGTEXT with CHECK (json_valid(`name`)), the CHECK named after its column
pub(crate) fn is_mariadb_json(name: &str, clause: &str) -> bool {
    clause.trim() == format!("json_valid({})", quote(name))
}

/// A column of MariaDB with a CHECK of its own, made ready for definition_of. A JSON column (LONGTEXT of utf8mb4_bin)
/// is read as json: written as JSON again, MariaDB gives it the same CHECK. Err for another CHECK: MODIFY COLUMN
/// without it would drop it.
pub(crate) fn read_mariadb_check(row: &mut ColumnRow, clause: &str) -> Result<(), String> {
    let is_json = is_mariadb_json(&row.name, clause)
        && row.column_type.eq_ignore_ascii_case("longtext")
        && row.collation.as_deref() == Some(MARIADB_JSON_COLLATION);
    if !is_json {
        return Err("It has a CHECK of its own: it is changed in the SQL tab.".to_string());
    }
    row.column_type = "json".to_string();
    row.charset = None;
    row.collation = None;
    Ok(())
}

/// The definition of a column of the server, as the page edits it; Err: why it is changed in the SQL tab.
/// table_collation: the default collation of its table (a column with the same one gets "": the one of the table).
pub(crate) fn definition_of(
    row: &ColumnRow,
    is_mariadb: bool,
    table_collation: &str,
) -> Result<ColumnDefinition, String> {
    let locked = |why: &str| format!("{why}: it is changed in the SQL tab.");
    let parsed = parse_type(&row.column_type).map_err(|_| {
        locked(&format!(
            "Its type, {}, is not one this editor writes",
            row.column_type
        ))
    })?;
    // WHY "NULL" on MariaDB: it writes the default of a column without one as NULL (MySQL gives no value)
    let has_default = match &row.default_value {
        Some(value) => !(is_mariadb && value == "NULL"),
        None => false,
    };
    if RAW_DEFAULT_TYPES.contains(&parsed.base.as_str()) && has_default {
        return Err(locked(&format!("A default of a {} column", parsed.base)));
    }
    if is_shown_as_another(&parsed, row) {
        return Err(locked(
            "The server may show its default or its values with other letters or digits than it keeps",
        ));
    }
    let extra = row.extra.trim().to_ascii_lowercase();
    let (words, on_update) = match extra.find(ON_UPDATE) {
        Some(at) => (
            extra[..at].to_string(),
            row.extra.trim()[at + ON_UPDATE.len()..].trim().to_string(),
        ),
        None => (extra.clone(), String::new()),
    };
    let unknown: Vec<&str> = words
        .split_whitespace()
        .filter(|word| !KNOWN_EXTRA.contains(word))
        .collect();
    if !unknown.is_empty() {
        return Err(locked(&format!(
            "It is a special column ({})",
            row.extra.trim()
        )));
    }
    let on_update = if on_update.is_empty() {
        String::new()
    } else {
        now_expression(&on_update).map_err(|_| locked("Its ON UPDATE is an expression"))?
    };
    let is_expression = words
        .split_whitespace()
        .any(|word| word == "default_generated");
    let default = default_of(row, is_mariadb, is_expression)
        .map_err(|_| locked("Its default is an expression"))?;
    // WHY "" for the collation of the table: written out, the server keeps it as a choice of the column (SHOW CREATE
    // TABLE names it from then on), though nothing else changes
    let collation = row.collation.clone().unwrap_or_default();
    let is_own = !collation.is_empty() && collation != table_collation;
    Ok(ColumnDefinition {
        name: row.name.clone(),
        type_name: row.column_type.clone(),
        is_nullable: row.is_nullable,
        default,
        is_auto: words
            .split_whitespace()
            .any(|word| word == "auto_increment"),
        on_update,
        comment: row.comment.clone(),
        charset: if is_own {
            row.charset.clone().unwrap_or_default()
        } else {
            String::new()
        },
        collation: if is_own { collation } else { String::new() },
    })
}

// WHY two ways: MySQL gives the default as its value (an expression is marked DEFAULT_GENERATED in EXTRA); MariaDB
// quotes a text ('abc'), writes NULL as NULL and a number or an expression as it is
fn default_of(row: &ColumnRow, is_mariadb: bool, is_expression: bool) -> DbResult<ColumnDefault> {
    let Some(value) = &row.default_value else {
        return Ok(if row.is_nullable {
            ColumnDefault::Null
        } else {
            ColumnDefault::None
        });
    };
    if is_expression {
        return Ok(ColumnDefault::Expression(now_expression(value)?));
    }
    if !is_mariadb {
        return Ok(ColumnDefault::Text(value.clone()));
    }
    if value == "NULL" {
        return Ok(ColumnDefault::Null);
    }
    if let Some(inner) = value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        // WHY a backslash locks it: how MariaDB writes one in this place is not certain, and a wrong guess changes it
        if inner.contains('\\') {
            return Err(EXPRESSION_TEXT.to_string());
        }
        return Ok(ColumnDefault::Text(inner.replace("''", "'")));
    }
    if is_number(value) {
        return Ok(ColumnDefault::Text(value.clone()));
    }
    Ok(ColumnDefault::Expression(now_expression(value)?))
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.chars().any(|c| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-')
}

/// CURRENT_TIMESTAMP, NOW(), CURRENT_TIMESTAMP(3)... as "CURRENT_TIMESTAMP" or "CURRENT_TIMESTAMP(3)"
fn now_expression(text: &str) -> DbResult<String> {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let (name, fraction) = match compact.split_once('(') {
        Some((name, rest)) => (name, rest.strip_suffix(')').unwrap_or("x")),
        None => (compact.as_str(), ""),
    };
    if !NOW_NAMES.contains(&name) {
        return Err(EXPRESSION_TEXT.to_string());
    }
    if fraction.is_empty() {
        return Ok("CURRENT_TIMESTAMP".to_string());
    }
    match fraction.parse::<u32>() {
        Ok(digits) if digits <= FRACTION_MAX => Ok(format!("CURRENT_TIMESTAMP({digits})")),
        _ => Err(EXPRESSION_TEXT.to_string()),
    }
}

/// A type as the person or the server writes it, read word by word: "varchar(80)", "decimal(12, 2) unsigned",
/// "enum('a','b')"
pub(crate) fn parse_type(text: &str) -> DbResult<ParsedType> {
    let text = text.trim();
    let unknown =
        || format!("\"{text}\" is not a type this editor writes: write it in the SQL tab.");
    let base_end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    let base = text[..base_end].to_ascii_lowercase();
    if !KNOWN_TYPES.contains(&base.as_str()) {
        return Err(unknown());
    }
    let mut rest = text[base_end..].trim_start();
    let mut args = TypeArgs::None;
    if rest.starts_with('(') {
        let (parsed, after) = if base == "enum" || base == "set" {
            parse_values(rest).ok_or_else(unknown)?
        } else {
            parse_numbers(rest).ok_or_else(unknown)?
        };
        args = parsed;
        rest = after;
    }
    let words: Vec<String> = rest
        .split_whitespace()
        .map(|word| word.to_ascii_lowercase())
        .collect();
    if words
        .iter()
        .any(|word| !TYPE_WORDS.contains(&word.as_str()))
    {
        return Err(unknown());
    }
    if (base == "enum" || base == "set") && !matches!(args, TypeArgs::Values(_)) {
        return Err(format!(
            "An {} needs its values: {base}('a','b').",
            base.to_uppercase()
        ));
    }
    Ok(ParsedType { base, args, words })
}

/// "(12, 2)..." → ("12,2", the text after it)
fn parse_numbers(text: &str) -> Option<(TypeArgs, &str)> {
    let close = text.find(')')?;
    let numbers: Vec<&str> = text[1..close].split(',').map(str::trim).collect();
    let is_valid = numbers.len() <= 2
        && numbers
            .iter()
            .all(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()));
    if !is_valid {
        return None;
    }
    Some((TypeArgs::Numbers(numbers.join(",")), &text[close + 1..]))
}

/// "('a','b''c')..." → the values a, b'c and the text after it. A value with a backslash is not taken (its meaning
/// depends on the sql_mode of the server).
fn parse_values(text: &str) -> Option<(TypeArgs, &str)> {
    let mut values = Vec::new();
    let mut chars = text[1..].char_indices().peekable();
    loop {
        while matches!(chars.peek(), Some((_, c)) if c.is_whitespace()) {
            chars.next();
        }
        let (_, quote_char) = chars.next()?;
        if quote_char != '\'' {
            return None;
        }
        let mut value = String::new();
        loop {
            let (_, c) = chars.next()?;
            if c == '\\' {
                return None;
            }
            if c != '\'' {
                value.push(c);
                continue;
            }
            if matches!(chars.peek(), Some((_, '\''))) {
                chars.next();
                value.push('\'');
                continue;
            }
            break;
        }
        values.push(value);
        while matches!(chars.peek(), Some((_, c)) if c.is_whitespace()) {
            chars.next();
        }
        match chars.next()? {
            (_, ',') => continue,
            (at, ')') => return Some((TypeArgs::Values(values), &text[1 + at + 1..])),
            _ => return None,
        }
    }
}

fn type_sql(parsed: &ParsedType, backslashes: bool) -> String {
    let mut sql = parsed.base.clone();
    match &parsed.args {
        TypeArgs::None => {}
        TypeArgs::Numbers(numbers) => sql.push_str(&format!("({numbers})")),
        TypeArgs::Values(values) => {
            let quoted: Vec<String> = values
                .iter()
                .map(|value| text_literal(value, backslashes))
                .collect();
            sql.push_str(&format!("({})", quoted.join(",")));
        }
    }
    for word in &parsed.words {
        sql.push(' ');
        sql.push_str(word);
    }
    sql
}

/// A text in quotes, as the server reads it back exactly: a quote written twice, and a backslash written twice when
/// the session reads backslashes (the default of MySQL)
pub(crate) fn text_literal(text: &str, backslashes: bool) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('\'');
    for c in text.chars() {
        match c {
            '\'' => literal.push_str("''"),
            '\\' if backslashes => literal.push_str("\\\\"),
            '\0' if backslashes => literal.push_str("\\0"),
            _ => literal.push(c),
        }
    }
    literal.push('\'');
    literal
}

/// The name of a character set or a collation (letters, digits and _ only)
fn checked_word<'a>(word: &'a str, what: &str) -> DbResult<&'a str> {
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("\"{word}\" is not a name of a {what}."));
    }
    Ok(word)
}

pub(crate) fn check_name(name: &str, what: &str) -> DbResult<()> {
    if name.is_empty() {
        return Err(format!("A {what} needs a name."));
    }
    if name.trim() != name {
        return Err(format!(
            "The name of a {what} can not begin or end with a space."
        ));
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(format!(
            "The name of a {what} is at most {NAME_MAX_CHARS} characters."
        ));
    }
    if name.contains('\0') {
        return Err(format!(
            "The name of a {what} can not hold a NUL character."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, type_name: &str) -> ColumnDefinition {
        ColumnDefinition {
            name: name.to_string(),
            type_name: type_name.to_string(),
            is_nullable: false,
            default: ColumnDefault::None,
            is_auto: false,
            on_update: String::new(),
            comment: String::new(),
            charset: String::new(),
            collation: String::new(),
        }
    }

    fn row(column_type: &str, default_value: Option<&str>, extra: &str) -> ColumnRow {
        ColumnRow {
            name: "c".to_string(),
            column_type: column_type.to_string(),
            is_nullable: true,
            default_value: default_value.map(str::to_string),
            extra: extra.to_string(),
            comment: String::new(),
            charset: None,
            collation: None,
        }
    }

    fn definition_of_row(row: &ColumnRow, is_mariadb: bool) -> Result<ColumnDefinition, String> {
        definition_of(row, is_mariadb, "utf8mb4_0900_ai_ci")
    }

    #[test]
    fn a_collation_is_kept_only_when_it_is_not_the_one_of_the_table() {
        let mut text = row("varchar(9)", None, "");
        text.charset = Some("utf8mb4".to_string());
        text.collation = Some("utf8mb4_0900_ai_ci".to_string());
        let same = definition_of_row(&text, false).unwrap();
        assert_eq!((same.charset.as_str(), same.collation.as_str()), ("", ""));
        text.collation = Some("utf8mb4_bin".to_string());
        let own = definition_of_row(&text, false).unwrap();
        assert_eq!(
            (own.charset.as_str(), own.collation.as_str()),
            ("utf8mb4", "utf8mb4_bin")
        );
    }

    #[test]
    fn a_json_column_of_mariadb_is_written_as_json_and_another_check_locks_its_column() {
        let mut json = row("longtext", Some("NULL"), "");
        json.charset = Some("utf8mb4".to_string());
        json.collation = Some("utf8mb4_bin".to_string());
        read_mariadb_check(&mut json, "json_valid(`c`)").unwrap();
        let written = column_sql(&definition_of_row(&json, true).unwrap(), true).unwrap();
        assert_eq!(written, "`c` json NULL DEFAULT NULL");
        let mut other = row("int", None, "");
        assert!(read_mariadb_check(&mut other, "`c` > 0").is_err());
        let mut text = row("longtext", None, "");
        text.collation = Some("utf8mb4_unicode_ci".to_string());
        assert!(read_mariadb_check(&mut text, "json_valid(`c`)").is_err());
        assert!(!is_mariadb_json("c", "json_valid(`d`)"));
    }

    #[test]
    fn a_binary_column_without_a_default_is_not_locked_on_mariadb() {
        let avatar = row("varbinary(64)", Some("NULL"), "");
        assert!(definition_of_row(&avatar, true).is_ok());
        let with_default = row("varbinary(64)", Some("'a'"), "");
        assert!(definition_of_row(&with_default, true).is_err());
    }

    const CONTEXT: SchemaContext = SchemaContext {
        backslashes: true,
        columns: &[],
    };

    #[test]
    fn a_type_is_read_word_by_word_and_written_again() {
        let cases = [
            ("varchar(80)", "varchar(80)"),
            ("DECIMAL(12, 2) UNSIGNED", "decimal(12,2) unsigned"),
            ("int unsigned zerofill", "int unsigned zerofill"),
            ("datetime(3)", "datetime(3)"),
            ("enum('a','b''c', 'd e')", "enum('a','b''c','d e')"),
            ("json", "json"),
        ];
        for (text, written) in cases {
            let parsed = parse_type(text).unwrap();
            assert_eq!(type_sql(&parsed, true), written, "{text}");
        }
        for wrong in [
            "varchar(80); DROP TABLE x",
            "int default 1",
            "decimal(1,2,3)",
            "varchar(a)",
            "enum('a\\'b')",
            "enum('a')x(",
            "enum",
            "geometry",
            "int /* a */",
            "",
        ] {
            assert!(parse_type(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_text_is_quoted_for_the_mode_of_the_session() {
        assert_eq!(text_literal("it's a \\ b", true), "'it''s a \\\\ b'");
        assert_eq!(text_literal("it's a \\ b", false), "'it''s a \\ b'");
    }

    #[test]
    fn a_column_is_written_with_every_part() {
        let mut name = column("name", "varchar(80)");
        name.charset = "utf8mb4".to_string();
        name.collation = "utf8mb4_bin".to_string();
        name.default = ColumnDefault::Text("O'Neil".to_string());
        name.comment = "The name".to_string();
        assert_eq!(
            column_sql(&name, true).unwrap(),
            "`name` varchar(80) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT 'O''Neil' COMMENT 'The name'"
        );
        let mut changed = column("changed_at", "datetime(3)");
        changed.is_nullable = true;
        changed.default = ColumnDefault::Expression("now(3)".to_string());
        changed.on_update = "current_timestamp(3)".to_string();
        changed.charset = "utf8mb4".to_string();
        assert_eq!(
            column_sql(&changed, true).unwrap(),
            "`changed_at` datetime(3) NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3)"
        );
        let mut wrong = column("n", "int");
        wrong.default = ColumnDefault::Null;
        assert!(column_sql(&wrong, true).is_err());
        wrong.default = ColumnDefault::Expression("(1); DROP TABLE x".to_string());
        assert!(column_sql(&wrong, true).is_err());
        wrong.default = ColumnDefault::None;
        wrong.collation = "utf8mb4_bin; x".to_string();
        assert!(
            column_sql(&wrong, true).is_ok(),
            "a collation of a number is not written"
        );
        let mut text = column("t", "text");
        text.collation = "utf8mb4_bin; x".to_string();
        assert!(column_sql(&text, true).is_err());
    }

    #[test]
    fn the_statements_of_the_changes() {
        let columns = ["id".to_string(), "body".to_string()];
        let context = SchemaContext {
            backslashes: true,
            columns: &columns,
        };
        let statement = |change: SchemaChange| statement_of("shop", "a`b", &change, &context);
        assert_eq!(
            statement(SchemaChange::AddColumn {
                column: column("n", "int"),
                after: Some("id".to_string())
            })
            .unwrap(),
            "ALTER TABLE `shop`.`a``b` ADD COLUMN `n` int NOT NULL AFTER `id`"
        );
        assert_eq!(
            statement(SchemaChange::AddColumn {
                column: column("n", "int"),
                after: Some(String::new())
            })
            .unwrap(),
            "ALTER TABLE `shop`.`a``b` ADD COLUMN `n` int NOT NULL FIRST"
        );
        assert_eq!(
            statement(SchemaChange::ChangeColumn {
                name: "old".to_string(),
                column: column("new", "bigint")
            })
            .unwrap(),
            "ALTER TABLE `shop`.`a``b` CHANGE COLUMN `old` `new` bigint NOT NULL"
        );
        assert_eq!(
            statement(SchemaChange::AddIndex {
                name: "by_body".to_string(),
                columns: vec!["body(20)".to_string(), "id".to_string()],
                is_unique: true
            })
            .unwrap(),
            "ALTER TABLE `shop`.`a``b` ADD UNIQUE INDEX `by_body` (`body`(20), `id`)"
        );
        assert!(statement(SchemaChange::AddIndex {
            name: String::new(),
            columns: vec!["nope".to_string()],
            is_unique: false
        })
        .is_err());
        assert!(statement(SchemaChange::DropIndex {
            name: "primary".to_string()
        })
        .is_err());
        assert_eq!(
            statement(SchemaChange::RenameTable {
                new_name: "c".to_string()
            })
            .unwrap(),
            "RENAME TABLE `shop`.`a``b` TO `shop`.`c`"
        );
        assert!(statement(SchemaChange::RenameTable {
            new_name: " c".to_string()
        })
        .is_err());
        let create = |columns: Vec<ColumnDefinition>| {
            statement_of(
                "shop",
                "new",
                &SchemaChange::CreateTable { columns },
                &CONTEXT,
            )
        };
        assert_eq!(
            create(Vec::new()).unwrap(),
            "CREATE TABLE `shop`.`new` (`id` INT UNSIGNED NOT NULL AUTO_INCREMENT, PRIMARY KEY (`id`))"
        );
        assert_eq!(
            create(vec![column("title", "varchar(40)"), column("price", "int")]).unwrap(),
            "CREATE TABLE `shop`.`new` (`id` INT UNSIGNED NOT NULL AUTO_INCREMENT, `title` varchar(40) NOT NULL, \
             `price` int NOT NULL, PRIMARY KEY (`id`))"
        );
        assert!(create(vec![column("ID", "int")]).is_err());
        assert!(create(vec![column("n", "int"), column("N", "text")]).is_err());
        assert!(create(vec![column("n", "int); DROP TABLE a; --")]).is_err());
    }

    #[test]
    fn a_default_of_bytes_is_written_as_bytes_and_a_comment_keeps_its_letters() {
        for (type_name, value, literal) in [
            ("varbinary(4)", "0x41", "0x41"),
            ("varbinary(4)", "0x4", "'0x4'"),
            ("bit(8)", "0x05", "0x05"),
            ("varchar(9)", "0x41", "'0x41'"),
        ] {
            let mut bytes = column("b", type_name);
            bytes.default = ColumnDefault::Text(value.to_string());
            assert_eq!(
                column_sql(&bytes, true).unwrap(),
                format!("`b` {type_name} NOT NULL DEFAULT {literal}")
            );
        }
        let mut noted = column("n", "int");
        noted.comment = "Fiyat: ₺, ş".to_string();
        assert!(column_sql(&noted, true).is_ok());
        noted.comment = "Boat 😀".to_string();
        assert!(column_sql(&noted, true).unwrap_err().contains('😀'));
        for shown in ["0", "1.5", "0.0150", "1e-7"] {
            assert!(definition_of_row(&row("float", Some(shown), ""), false).is_ok());
        }
    }

    #[test]
    fn a_column_of_the_server_is_read_back_or_locked() {
        let mysql = definition_of_row(&row("int unsigned", Some("7"), ""), false).unwrap();
        assert_eq!(mysql.default, ColumnDefault::Text("7".to_string()));
        let stamp = definition_of_row(
            &row(
                "timestamp(3)",
                Some("CURRENT_TIMESTAMP(3)"),
                "DEFAULT_GENERATED on update CURRENT_TIMESTAMP(3)",
            ),
            false,
        )
        .unwrap();
        assert_eq!(
            stamp.default,
            ColumnDefault::Expression("CURRENT_TIMESTAMP(3)".to_string())
        );
        assert_eq!(stamp.on_update, "CURRENT_TIMESTAMP(3)");
        let auto = definition_of_row(&row("int", None, "auto_increment"), false).unwrap();
        assert!(auto.is_auto);
        assert_eq!(auto.default, ColumnDefault::Null);
        let maria = definition_of_row(&row("varchar(9)", Some("'it''s'"), ""), true).unwrap();
        assert_eq!(maria.default, ColumnDefault::Text("it's".to_string()));
        let maria_null = definition_of_row(&row("varchar(9)", Some("NULL"), ""), true).unwrap();
        assert_eq!(maria_null.default, ColumnDefault::Null);
        let maria_number = definition_of_row(&row("decimal(5,2)", Some("1.50"), ""), true).unwrap();
        assert_eq!(
            maria_number.default,
            ColumnDefault::Text("1.50".to_string())
        );
        let maria_now =
            definition_of_row(&row("datetime", Some("current_timestamp()"), ""), true).unwrap();
        assert_eq!(
            maria_now.default,
            ColumnDefault::Expression("CURRENT_TIMESTAMP".to_string())
        );
        for locked in [
            row("int", None, "VIRTUAL GENERATED"),
            row("int", None, "INVISIBLE"),
            row("point", None, ""),
            row("bit(1)", Some("b'1'"), ""),
            row("varbinary(4)", Some("0x61"), ""),
            // The server shows an emoji as "?", and a FLOAT with 6 digits (16777216)
            row("varchar(9)", Some("a?b"), ""),
            row("enum('?','b')", None, ""),
            row("float", Some("16777200"), ""),
            row(
                "date",
                Some("(curdate() + interval 1 day)"),
                "DEFAULT_GENERATED",
            ),
        ] {
            assert!(
                definition_of(&locked, false, "").is_err(),
                "{}",
                locked.column_type
            );
        }
    }
}
