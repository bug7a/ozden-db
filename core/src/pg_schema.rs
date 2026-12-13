// Bismillah
//
// pg_schema.rs - Ozden DB v0.4
// THE STRUCTURE OF A TABLE OF POSTGRESQL, read from its catalog (the columns, the indexes, the foreign keys, the
// statement that makes it), and the changes of the structure: Rust writes every statement, and runs them in one
// transaction (PostgreSQL takes a change of the structure back too). A new type of a column is checked first: a
// value it would change (a text cut, a number rounded) stops the change.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::filter::{is_plain_number, Dialect};
use crate::grid::{changed_values_text, check_new_columns};
use crate::pg_save::{bytea_text, finish, written_bytes};
use crate::postgres::{
    base_type_sql, describe, find_relation, quote, read_columns, read_primary_key, PgColumn,
    Relation,
};
use crate::uses::check_postgres;
use crate::written::{check_default, ColumnRule, Keeper};
use crate::{
    CellValue, ColumnDefault, ColumnDefinition, ColumnDetail, DbResult, FilterColumn, ForeignKey,
    IndexInfo, SchemaChange, TableStructure,
};
use tokio_postgres::error::SqlState;
use tokio_postgres::{Client, Transaction};

// The name the structure shows for the index of the primary key (as MySQL names it)
const PRIMARY: &str = "PRIMARY";
// WHY 63: PostgreSQL cuts a longer name without an error, so two long names could become the same one
const NAME_MAX_BYTES: usize = 63;
// The defaults that are the time of now (pg_get_expr writes CURRENT_TIMESTAMP as now() before PostgreSQL 16)
const NOW_WORDS: &[&str] = &[
    "CURRENT_TIMESTAMP",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "LOCALTIMESTAMP",
    "LOCALTIME",
];
const NOW_CALL: &str = "now()";
// The letters of the name of a type after "::" in a default (Ex: 'new'::character varying, '{}'::text[])
const TYPE_LETTERS: &str = " _(),[].\"";
// How long a change of the structure waits for a table another session uses
pub(crate) const LOCK_WAIT: &str = "5s";
/// The types of an exact number with digits after its point, and the types of a text (type_base)
const DECIMAL_TYPES: &[&str] = &["numeric", "decimal", "dec"];
const TEXT_TYPES: &[&str] = &[
    "text",
    "character varying",
    "varchar",
    "character",
    "char",
    "bpchar",
];
/// The condition that a cell is not NULL. WHY not IS NOT NULL: a value of a composite type with a NULL in it is not "NOT
/// NULL", so its row would not be read
const HAS_VALUE: &str = "IS DISTINCT FROM NULL";
/// The types of PostgreSQL that make another number of a value with no error (the integer -1 as an oid is 4294967295)
const CODE_TYPES: &[&str] = &["oid", "\"char\""];
const NEW_TABLE_KEY: &str = "id";

const VIEW_TEXT: &str = "A view is changed in the SQL tab.";
const GENERATED_TEXT: &str = "A generated column is changed in the SQL tab.";
const EXPRESSION_TEXT: &str =
    "The default can be a value, NULL or CURRENT_TIMESTAMP: another expression is written in the SQL tab.";
const AUTO_NULL_TEXT: &str = "An auto increment column is never NULL: clear \"Can be NULL\".";
const AUTO_DEFAULT_TEXT: &str =
    "An auto increment column takes the next number: it has no other default.";
const PRIMARY_TEXT: &str = "The primary key is changed in the SQL tab (the rows are found by it).";
const LOCKED_TEXT: &str =
    "Another session uses it (a transaction it has not ended): Ozden DB waited 5 s, \
     and nothing is changed. End that transaction, then try again.";

pub(crate) async fn read_structure(
    client: &Client,
    schema: &str,
    table: &str,
) -> DbResult<TableStructure> {
    let relation = find_relation(client, schema, table).await?;
    let columns = read_columns(client, relation.oid).await?;
    let key = read_primary_key(client, relation.oid).await?;
    let (foreign_keys, referenced_by) = read_foreign_keys(client, relation.oid).await?;
    let indexes = read_indexes(client, relation.oid).await?;
    let create_sql = read_create_sql(client, &relation, schema, table, &columns).await?;
    let is_table = relation.kind == "table";
    Ok(TableStructure {
        database: schema.to_string(),
        table: table.to_string(),
        kind: relation.kind,
        columns: columns
            .iter()
            .map(|column| detail_of(column, key.contains(&column.name), is_table))
            .collect(),
        indexes,
        foreign_keys,
        referenced_by,
        create_sql,
        engine: String::new(),
    })
}

fn detail_of(column: &PgColumn, is_key: bool, is_table: bool) -> ColumnDetail {
    let definition = if is_table {
        definition_of(column)
    } else {
        Err(VIEW_TEXT.to_string())
    };
    let (definition, locked_reason) = match definition {
        Ok(definition) => (Some(definition), String::new()),
        Err(reason) => (None, reason),
    };
    ColumnDetail {
        name: column.name.clone(),
        type_name: column.type_name.clone(),
        is_nullable: column.is_nullable,
        is_key,
        default_value: shown_default(column),
        extra: extra_of(column).to_string(),
        comment: column.comment.clone(),
        definition,
        locked_reason,
    }
}

/// The default as the structure shows it: a value as its text, an expression as PostgreSQL writes it
fn shown_default(column: &PgColumn) -> Option<String> {
    if !column.generated.is_empty() {
        return None;
    }
    let expression = column.default_expr.as_deref()?;
    match default_of(Some(expression)) {
        Ok(ColumnDefault::Text(text)) => Some(text),
        Ok(ColumnDefault::Null) => Some("NULL".to_string()),
        _ => Some(expression.to_string()),
    }
}

fn extra_of(column: &PgColumn) -> &'static str {
    match (column.identity.as_str(), column.generated.as_str()) {
        ("a", _) => "identity (always): a new row gets the next number",
        ("d", _) => "identity: a new row gets the next number",
        (_, "s") => "generated (stored)",
        (_, "v") => "generated (virtual)",
        _ if column.is_serial() => "serial: a new row gets the next number",
        _ => "",
    }
}

/// The column as the dialog edits it (an error: why it is changed only in the SQL tab)
fn definition_of(column: &PgColumn) -> DbResult<ColumnDefinition> {
    if !column.generated.is_empty() {
        return Err(GENERATED_TEXT.to_string());
    }
    // WHY no default for an auto column: its default is the next number (the nextval of a serial)
    let default = if column.is_auto() {
        ColumnDefault::None
    } else {
        default_of(column.default_expr.as_deref())?
    };
    Ok(ColumnDefinition {
        name: column.name.clone(),
        type_name: column.type_name.clone(),
        is_nullable: column.is_nullable,
        default,
        is_auto: column.is_auto(),
        on_update: String::new(),
        comment: column.comment.clone(),
        charset: String::new(),
        collation: column.collation.clone(),
    })
}

/// The default of a column from the expression pg_get_expr writes (None: no DEFAULT)
fn default_of(expression: Option<&str>) -> DbResult<ColumnDefault> {
    let Some(expression) = expression.map(str::trim) else {
        return Ok(ColumnDefault::None);
    };
    if expression == "NULL" || expression.starts_with("NULL::") {
        return Ok(ColumnDefault::Null);
    }
    if let Some(text) = literal_text(expression) {
        return Ok(ColumnDefault::Text(text));
    }
    let bare = strip_parentheses(expression);
    if is_number(bare) || bare == "true" || bare == "false" {
        return Ok(ColumnDefault::Text(bare.to_string()));
    }
    if is_now(expression) {
        return Ok(ColumnDefault::Expression(expression.to_string()));
    }
    Err(EXPRESSION_TEXT.to_string())
}

/// The text of 'it''s'::text (or E'a\\b'::text); None when the expression is more than a literal and its type
fn literal_text(expression: &str) -> Option<String> {
    let (is_escaped, rest) = match expression.strip_prefix("E'") {
        Some(rest) => (true, rest),
        None => (false, expression.strip_prefix('\'')?),
    };
    let mut text = String::new();
    let mut letters = rest.char_indices();
    let end = loop {
        let (at, letter) = letters.next()?;
        match letter {
            '\'' if rest[at + 1..].starts_with('\'') => {
                text.push('\'');
                letters.next();
            }
            '\'' => break at + 1,
            '\\' if is_escaped => {
                let (_, next) = letters.next()?;
                text.push(match next {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    '\\' | '\'' => next,
                    _ => return None,
                });
            }
            _ => text.push(letter),
        }
    };
    let after = &rest[end..];
    if after.is_empty() {
        return Some(text);
    }
    let type_name = after.strip_prefix("::")?;
    let is_type = type_name
        .chars()
        .all(|letter| letter.is_ascii_alphanumeric() || TYPE_LETTERS.contains(letter));
    is_type.then_some(text)
}

/// "-1" of "(-1)"
fn strip_parentheses(expression: &str) -> &str {
    expression
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(expression)
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = match digits.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (digits, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, "0"));
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let exponent_is_right = exponent
        .is_none_or(|exponent| is_digits(exponent.strip_prefix(['-', '+']).unwrap_or(exponent)));
    is_digits(whole) && is_digits(fraction) && exponent_is_right
}

/// CURRENT_TIMESTAMP, CURRENT_TIMESTAMP(3), LOCALTIMESTAMP, now()...
fn is_now(expression: &str) -> bool {
    if expression.eq_ignore_ascii_case(NOW_CALL) {
        return true;
    }
    let (word, places) = match expression.split_once('(') {
        Some((word, rest)) => (word, rest.strip_suffix(')')),
        None => (expression, Some("6")),
    };
    let is_place_count = places.is_some_and(|places| {
        places.len() == 1 && places.bytes().all(|byte| byte.is_ascii_digit())
    });
    is_place_count && NOW_WORDS.iter().any(|now| word.eq_ignore_ascii_case(now))
}

/// A text as a literal of PostgreSQL: 'it''s', or E'...' when it has a backslash or a control character (so it reads
/// the same whatever standard_conforming_strings is, and the field of a condition stays one line)
pub(crate) fn literal_of(text: &str) -> String {
    let is_plain = !text
        .chars()
        .any(|letter| letter == '\\' || letter.is_control());
    if is_plain {
        return format!("'{}'", text.replace('\'', "''"));
    }
    let mut out = String::from("E'");
    for letter in text.chars() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("''"),
            _ if letter.is_control() && (letter as u32) < 0x80 => {
                out.push_str(&format!("\\x{:02x}", letter as u32))
            }
            _ if letter.is_control() => out.push_str(&format!("\\u{:04x}", letter as u32)),
            _ => out.push(letter),
        }
    }
    out.push('\'');
    out
}

/// The indexes of a table, the primary key first (named PRIMARY); a column of an expression is "(expression)"
async fn read_indexes(client: &Client, oid: u32) -> DbResult<Vec<IndexInfo>> {
    let rows = client
        .query(
            "SELECT ic.relname::text, i.indisprimary, i.indisunique, upper(am.amname::text), \
                    ARRAY(SELECT CASE WHEN k.attnum = 0 \
                                      THEN '(' || pg_get_indexdef(i.indexrelid, k.place::int, true) || ')' \
                                      ELSE a.attname::text END \
                          FROM unnest(i.indkey::int2[]) WITH ORDINALITY AS k(attnum, place) \
                          LEFT JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.attnum \
                          WHERE k.place <= i.indnkeyatts ORDER BY k.place) \
             FROM pg_index i JOIN pg_class ic ON ic.oid = i.indexrelid JOIN pg_am am ON am.oid = ic.relam \
             WHERE i.indrelid = $1 ORDER BY NOT i.indisprimary, ic.relname",
            &[&oid],
        )
        .await
        .map_err(describe)?;
    Ok(rows
        .iter()
        .map(|row| {
            let is_primary: bool = row.get(1);
            IndexInfo {
                name: if is_primary {
                    PRIMARY.to_string()
                } else {
                    row.get(0)
                },
                columns: row.get(4),
                is_unique: row.get(2),
                index_type: row.get(3),
            }
        })
        .collect())
}

/// The word of a relation in CREATE, ALTER and DROP
fn relation_word(relation: &Relation) -> &'static str {
    match relation.relkind.as_str() {
        "v" => "VIEW",
        "m" => "MATERIALIZED VIEW",
        "f" => "FOREIGN TABLE",
        _ => "TABLE",
    }
}

/// A sequence that lives with a column of a table: the numbers of an identity or of a serial
pub(crate) struct OwnSequence {
    pub(crate) oid: u32,
    /// The table it belongs to, and the column (None, "": it belongs to none)
    pub(crate) table_oid: Option<u32>,
    pub(crate) column: String,
    /// "a" always, "d" by default, "": a serial
    identity: String,
    pub(crate) schema: String,
    pub(crate) name: String,
    /// "smallint", "integer" or "bigint"
    type_name: String,
    start: i64,
    increment: i64,
    min: i64,
    max: i64,
    cache: i64,
    is_cycle: bool,
    /// The user of the connection may read its number
    can_read: bool,
}

impl OwnSequence {
    pub(crate) fn is_always(&self) -> bool {
        self.identity == "a"
    }

    /// true: the numbers of a serial column (the ones of an identity are made with their column)
    pub(crate) fn is_serial(&self) -> bool {
        self.identity.is_empty() && !self.column.is_empty()
    }

    /// name: as the statement writes it. Ex: "CREATE SEQUENCE "orders_id_seq" AS integer START WITH 100"
    pub(crate) fn create_sql(&self, name: &str) -> String {
        let made = format!("CREATE SEQUENCE {name} AS {}", self.type_name);
        match self.options() {
            options if options.is_empty() => made,
            options => format!("{made} {options}"),
        }
    }

    /// The statement that sets its next number (None: the user of the connection may not read it)
    pub(crate) async fn read_number(&self, client: &Client) -> DbResult<Option<String>> {
        if !self.can_read {
            return Ok(None);
        }
        let (last_value, is_called) = self.read_last(client).await?;
        let name = literal_of(&quote(&self.name));
        Ok(Some(format!(
            "SELECT setval({name}, {last_value}, {is_called})"
        )))
    }

    async fn read_last(&self, client: &Client) -> DbResult<(i64, bool)> {
        let row = client
            .query_one(
                &format!("SELECT last_value, is_called FROM {}", self.target()),
                &[],
            )
            .await
            .map_err(describe)?;
        Ok((row.get(0), row.get(1)))
    }

    pub(crate) fn target(&self) -> String {
        format!("{}.{}", quote(&self.schema), quote(&self.name))
    }

    /// false: its numbers get smaller
    pub(crate) fn grows(&self) -> bool {
        self.increment > 0
    }

    /// The options that are not the ones PostgreSQL gives by itself ("": none). Ex: "INCREMENT BY 10 START WITH 100"
    fn options(&self) -> String {
        let (type_min, type_max) = match self.type_name.as_str() {
            "smallint" => (i64::from(i16::MIN), i64::from(i16::MAX)),
            "integer" => (i64::from(i32::MIN), i64::from(i32::MAX)),
            _ => (i64::MIN, i64::MAX),
        };
        let goes_down = self.increment < 0;
        let (min, max) = if goes_down {
            (type_min, -1)
        } else {
            (1, type_max)
        };
        let start = if goes_down { self.max } else { self.min };
        let numbers = [
            ("INCREMENT BY", self.increment, 1),
            ("MINVALUE", self.min, min),
            ("MAXVALUE", self.max, max),
            ("START WITH", self.start, start),
            ("CACHE", self.cache, 1),
        ];
        let mut options: Vec<String> = numbers
            .iter()
            .filter(|(_, value, usual)| value != usual)
            .map(|(word, value, _)| format!("{word} {value}"))
            .collect();
        if self.is_cycle {
            options.push("CYCLE".to_string());
        }
        options.join(" ")
    }
}

/// The sequences that live with the columns of a table (dropped with it), in the order of the columns
pub(crate) async fn read_own_sequences(client: &Client, oid: u32) -> DbResult<Vec<OwnSequence>> {
    read_sequences_where(client, "d.refobjid = $1", oid).await
}

/// The sequences the defaults of a table take their numbers from, and that do not belong to it: (the sequence, with the
/// column of the default; true: the default is the number itself, in a column of whole numbers)
pub(crate) async fn read_default_sequences(
    client: &Client,
    oid: u32,
) -> DbResult<Vec<(OwnSequence, bool)>> {
    let rows = client
        .query(
            "SELECT DISTINCT s.oid, a.attname::text, t.typname IN ('int2', 'int4', 'int8') \
                    AND pg_get_expr(x.adbin, x.adrelid) ~ '^nextval\\(.*::regclass\\)$' \
             FROM pg_attrdef x \
             JOIN pg_attribute a ON a.attrelid = x.adrelid AND a.attnum = x.adnum AND a.attgenerated = '' \
             JOIN pg_type t ON t.oid = a.atttypid \
             JOIN pg_depend d ON d.classid = 'pg_attrdef'::regclass AND d.objid = x.oid AND d.refclassid = 'pg_class'::regclass \
             JOIN pg_class s ON s.oid = d.refobjid AND s.relkind = 'S' \
             WHERE x.adrelid = $1 AND NOT EXISTS (SELECT 1 FROM pg_depend o WHERE o.classid = 'pg_class'::regclass \
                   AND o.objid = s.oid AND o.refobjid = $1 AND o.deptype IN ('a', 'i')) ORDER BY 2",
            &[&oid],
        )
        .await
        .map_err(describe)?;
    let mut found = Vec::new();
    for row in &rows {
        let read = read_sequences_where(client, "s.oid = $1", row.get(0)).await?;
        found.extend(read.into_iter().next().map(|sequence| {
            let column = row.get(1);
            (OwnSequence { column, ..sequence }, row.get(2))
        }));
    }
    Ok(found)
}

/// The sequences of a schema (its oid) but the ones of an identity, which are made with their column
pub(crate) async fn read_sequences(client: &Client, schema: u32) -> DbResult<Vec<OwnSequence>> {
    let condition = "s.relnamespace = $1 AND d.deptype IS DISTINCT FROM 'i' AND NOT EXISTS (SELECT 1 FROM pg_depend e \
        WHERE e.classid = 'pg_class'::regclass AND e.objid = s.oid AND e.deptype = 'e')";
    read_sequences_where(client, condition, schema).await
}

async fn read_sequences_where(
    client: &Client,
    condition: &str,
    oid: u32,
) -> DbResult<Vec<OwnSequence>> {
    let rows = client
        .query(
            &format!(
                "SELECT COALESCE(a.attname::text, ''), COALESCE(a.attidentity::text, ''), n.nspname::text, \
                        s.relname::text, format_type(q.seqtypid, NULL), q.seqstart, q.seqincrement, q.seqmin, q.seqmax, \
                        q.seqcache, q.seqcycle, has_sequence_privilege(s.oid, 'SELECT'), s.oid, d.refobjid \
                 FROM pg_class s \
                 JOIN pg_namespace n ON n.oid = s.relnamespace \
                 JOIN pg_sequence q ON q.seqrelid = s.oid \
                 LEFT JOIN pg_depend d ON d.classid = 'pg_class'::regclass AND d.objid = s.oid \
                      AND d.refclassid = 'pg_class'::regclass AND d.deptype IN ('a', 'i') \
                 LEFT JOIN pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid \
                 WHERE s.relkind = 'S' AND {condition} \
                 ORDER BY a.attnum, s.relname"
            ),
            &[&oid],
        )
        .await
        .map_err(describe)?;
    Ok(rows
        .iter()
        .map(|row| OwnSequence {
            column: row.get(0),
            identity: row.get(1),
            schema: row.get(2),
            name: row.get(3),
            type_name: row.get(4),
            start: row.get(5),
            increment: row.get(6),
            min: row.get(7),
            max: row.get(8),
            cache: row.get(9),
            is_cycle: row.get(10),
            can_read: row.get(11),
            oid: row.get(12),
            table_oid: row.get(13),
        })
        .collect())
}

/// The statements that set the next numbers of the columns of target ("": it has none), for the end of an export: a
/// new row of the copy then gets the number it would get here, not one of a row the file has
pub(crate) async fn read_numbers_sql(
    client: &Client,
    target: &str,
    sequences: &[OwnSequence],
) -> DbResult<String> {
    let statements = read_numbers(client, target, sequences).await?;
    Ok(statements
        .iter()
        .map(|statement| format!("{statement};\n"))
        .collect())
}

/// The statements of read_numbers_sql, one for each sequence
pub(crate) async fn read_numbers(
    client: &Client,
    target: &str,
    sequences: &[OwnSequence],
) -> DbResult<Vec<String>> {
    let mut statements = Vec::new();
    for sequence in sequences {
        if !sequence.can_read {
            statements.push(next_number_sql(target, &sequence.column));
            continue;
        }
        let (last_value, is_called) = sequence.read_last(client).await?;
        statements.push(format!(
            "SELECT setval(pg_get_serial_sequence({}, {}), {last_value}, {is_called})",
            literal_of(target),
            literal_of(&sequence.column)
        ));
    }
    Ok(statements)
}

/// "(INCREMENT BY 10 START WITH 100)" after the words of an identity ("": the options PostgreSQL gives by itself)
fn identity_options(column: &PgColumn, sequences: &[OwnSequence]) -> String {
    let options = sequences
        .iter()
        .find(|sequence| sequence.column == column.name && !sequence.identity.is_empty())
        .map(OwnSequence::options)
        .unwrap_or_default();
    if options.is_empty() {
        return options;
    }
    format!(" ({options})")
}

/// A column as CREATE TABLE writes it
pub(crate) fn column_line(column: &PgColumn, sequences: &[OwnSequence]) -> String {
    let mut line = format!("{} {}", quote(&column.name), column.type_name);
    if !column.collation.is_empty() {
        line.push_str(&format!(" COLLATE {}", column.collation));
    }
    let expression = column.default_expr.as_deref().unwrap_or_default();
    match (column.identity.as_str(), column.generated.as_str()) {
        ("a" | "d", _) => {
            let when = if column.identity == "a" {
                "ALWAYS"
            } else {
                "BY DEFAULT"
            };
            let options = identity_options(column, sequences);
            line.push_str(&format!(" GENERATED {when} AS IDENTITY{options}"));
        }
        (_, "s") => line.push_str(&format!(" GENERATED ALWAYS AS ({expression}) STORED")),
        (_, "v") => line.push_str(&format!(" GENERATED ALWAYS AS ({expression}) VIRTUAL")),
        _ => {}
    }
    if !column.is_nullable {
        line.push_str(" NOT NULL");
    }
    if column.generated.is_empty() && !expression.is_empty() {
        line.push_str(&format!(" DEFAULT {expression}"));
    }
    line
}

/// The expression of the statement of an index, without its ONLY: definition is the one of the server, c the table (pg_class).
/// WHY: the server writes the index of a partitioned table with ONLY (pg_dump attaches the ones of the partitions after it),
/// and after the partitions that makes an index none of them has
pub(crate) fn index_sql(definition: &str) -> String {
    format!(
        "CASE WHEN c.relkind = 'p' THEN regexp_replace({definition}, \
              '^(CREATE (?:UNIQUE )?INDEX (?:\"(?:[^\"]|\"\")*\"|[^ \"]+) ON) ONLY ', '\\1 ') ELSE {definition} END"
    )
}

/// The statements that make the table (its columns and constraints, its other indexes, its comments) or the view
async fn read_create_sql(
    client: &Client,
    relation: &Relation,
    schema: &str,
    table: &str,
    columns: &[PgColumn],
) -> DbResult<String> {
    let target = format!("{}.{}", quote(schema), quote(table));
    let word = relation_word(relation);
    if relation.kind == "view" {
        let definition: String = client
            .query_one("SELECT pg_get_viewdef($1::oid, true)", &[&relation.oid])
            .await
            .map_err(describe)?
            .get(0);
        let definition = definition.trim_end().trim_end_matches(';');
        return Ok(format!("CREATE {word} {target} AS\n{definition};"));
    }
    let sequences = read_own_sequences(client, relation.oid).await?;
    let mut lines: Vec<String> = columns
        .iter()
        .map(|column| column_line(column, &sequences))
        .collect();
    // WHY not contype 'n': PostgreSQL 18 keeps NOT NULL as a constraint too, and the column already says it
    let constraints = client
        .query(
            "SELECT conname::text, pg_get_constraintdef(oid, true) FROM pg_constraint \
             WHERE conrelid = $1 AND contype IN ('p', 'u', 'f', 'c', 'x') \
             ORDER BY contype <> 'p', contype, conname",
            &[&relation.oid],
        )
        .await
        .map_err(describe)?;
    for row in &constraints {
        let name: String = row.get(0);
        let definition: String = row.get(1);
        lines.push(format!("CONSTRAINT {} {definition}", quote(&name)));
    }
    let mut create = format!("CREATE {word} {target} (\n    {}\n)", lines.join(",\n    "));
    if relation.relkind == "p" {
        let key: String = client
            .query_one("SELECT pg_get_partkeydef($1::oid)", &[&relation.oid])
            .await
            .map_err(describe)?
            .get(0);
        create.push_str(&format!(" PARTITION BY {key}"));
    }
    create.push(';');
    // WHY the sequence of a serial before the table: its default names it (the one of an identity is made with it)
    let mut parts = Vec::new();
    let serials = sequences.iter().filter(|item| item.identity.is_empty());
    let mut owners = Vec::new();
    for sequence in serials {
        let name = sequence.target();
        parts.push(sequence.create_sql(&name) + ";");
        owners.push(format!(
            "ALTER SEQUENCE {name} OWNED BY {target}.{};",
            quote(&sequence.column)
        ));
    }
    parts.push(create);
    if !owners.is_empty() {
        parts.push(owners.join("\n"));
    }
    // WHY without the indexes of the constraints: the constraints above make them
    let indexes = client
        .query(
            "SELECT pg_get_indexdef(i.indexrelid) FROM pg_index i JOIN pg_class ic ON ic.oid = i.indexrelid \
             WHERE i.indrelid = $1 AND NOT EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conindid = i.indexrelid \
                   AND c.conrelid = i.indrelid AND c.contype IN ('p', 'u', 'x')) \
             ORDER BY ic.relname",
            &[&relation.oid],
        )
        .await
        .map_err(describe)?;
    let index_lines: Vec<String> = indexes
        .iter()
        .map(|row| format!("{};", row.get::<_, String>(0)))
        .collect();
    if !index_lines.is_empty() {
        parts.push(index_lines.join("\n"));
    }
    if relation.relkind == "p" {
        parts.extend(read_partitions_sql(client, relation.oid).await?);
    }
    let table_comment: Option<String> = client
        .query_one(
            "SELECT obj_description($1::oid, 'pg_class')",
            &[&relation.oid],
        )
        .await
        .map_err(describe)?
        .get(0);
    let mut comments = Vec::new();
    if let Some(comment) = table_comment {
        comments.push(format!(
            "COMMENT ON {word} {target} IS {};",
            literal_of(&comment)
        ));
    }
    for column in columns.iter().filter(|column| !column.comment.is_empty()) {
        comments.push(format!(
            "COMMENT ON COLUMN {target}.{} IS {};",
            quote(&column.name),
            literal_of(&column.comment)
        ));
    }
    if !comments.is_empty() {
        parts.push(comments.join("\n"));
    }
    Ok(parts.join("\n\n"))
}

/// The lines of CREATE TABLE for a partition with a column that has a rule of its own: another default, expression or NOT
/// NULL than the one of its table (None: it has none, and PARTITION OF makes it whole). Such a table is made alone and
/// attached: PARTITION OF takes another expression only on the newer servers. place: what goes from a collation
pub(crate) async fn read_own_lines(
    client: &Client,
    oid: u32,
    parent: u32,
    place: &str,
) -> DbResult<Option<Vec<String>>> {
    let columns = read_columns(client, oid).await?;
    let of_table = read_columns(client, parent).await?;
    let is_of_table = |column: &PgColumn| {
        of_table.iter().any(|other| {
            other.name == column.name
                && other.default_expr == column.default_expr
                && other.is_nullable == column.is_nullable
                && other.generated == column.generated
        })
    };
    if columns.iter().all(is_of_table) {
        return Ok(None);
    }
    let mut lines = Vec::new();
    for mut column in columns {
        // WHY no identity: the partition gets the one of its table when it is attached
        column.identity.clear();
        if let Some(collation) = column.collation.strip_prefix(place) {
            column.collation = collation.to_string();
        }
        lines.push(column_line(&column, &[]));
    }
    // (a table is attached only with every CHECK of its new parent; the keys are made when it is)
    let checks = client
        .query(
            "SELECT format('CONSTRAINT %I %s', conname, pg_get_constraintdef(oid, true)) FROM pg_constraint \
             WHERE conrelid = $1 AND contype = 'c' AND coninhcount > 0 AND convalidated ORDER BY conname",
            &[&oid],
        )
        .await
        .map_err(describe)?;
    lines.extend(checks.iter().map(|row| row.get::<_, String>(0)));
    Ok(Some(lines))
}

/// The partitions of a partitioned table, also the ones of its partitions: (oid, the statements that make it), a
/// parent before its own
async fn read_partitions(client: &Client, oid: u32) -> DbResult<Vec<(u32, String)>> {
    let rows = client
        .query(
            "WITH RECURSIVE parts AS ( \
                 SELECT inhrelid AS oid, inhparent AS parent, 1 AS depth FROM pg_inherits WHERE inhparent = $1 \
                 UNION ALL \
                 SELECT i.inhrelid, i.inhparent, parts.depth + 1 FROM pg_inherits i JOIN parts ON i.inhparent = parts.oid \
             ) \
             SELECT c.oid, c.relkind::text, n.nspname::text, c.relname::text, pn.nspname::text, p.relname::text, \
                    pg_get_expr(c.relpartbound, c.oid), pg_get_partkeydef(c.oid), parts.parent \
             FROM parts JOIN pg_class c ON c.oid = parts.oid JOIN pg_namespace n ON n.oid = c.relnamespace \
             JOIN pg_class p ON p.oid = parts.parent JOIN pg_namespace pn ON pn.oid = p.relnamespace \
             WHERE c.relispartition ORDER BY parts.depth, n.nspname, c.relname",
            &[&oid],
        )
        .await
        .map_err(describe)?;
    let mut partitions = Vec::new();
    for row in &rows {
        let oid: u32 = row.get(0);
        let relkind: String = row.get(1);
        let word = if relkind == "f" {
            "FOREIGN TABLE"
        } else {
            "TABLE"
        };
        let name = |place: usize| quote(&row.get::<_, String>(place));
        // "FOR VALUES FROM (...) TO (...)", "FOR VALUES IN (...)", "DEFAULT"
        let bound: Option<String> = row.get(6);
        let bound = bound.unwrap_or_default();
        let own = format!("{}.{}", name(2), name(3));
        let table = format!("{}.{}", name(4), name(5));
        let key = match row.get::<_, Option<String>>(7) {
            Some(key) => format!(" PARTITION BY {key}"),
            None => String::new(),
        };
        let lines = match relkind.as_str() {
            "f" => None,
            _ => read_own_lines(client, oid, row.get(8), "").await?,
        };
        let made = match lines {
                None => format!("CREATE {word} {own} PARTITION OF {table} {bound}{key};"),
                Some(lines) => format!(
                    "CREATE {word} {own} (\n    {}\n){key};\nALTER TABLE {table} ATTACH PARTITION {own} {bound};",
                    lines.join(",\n    ")
                ),
            };
        partitions.push((oid, made));
    }
    Ok(partitions)
}

/// The statements that make the partitions of a table, then the constraints and the indexes they have of their own
/// (the others come with the ones of the table)
async fn read_partitions_sql(client: &Client, oid: u32) -> DbResult<Vec<String>> {
    let partitions = read_partitions(client, oid).await?;
    if partitions.is_empty() {
        return Ok(Vec::new());
    }
    let oids: Vec<u32> = partitions.iter().map(|(oid, _)| *oid).collect();
    let own = client
        .query(
            &format!("SELECT 'ALTER TABLE ' || format('%I.%I', n.nspname, t.relname) || ' ADD CONSTRAINT ' \
                    || quote_ident(c.conname) || ' ' || pg_get_constraintdef(c.oid, true), \
                    1 AS part, n.nspname, t.relname, c.conname \
             FROM pg_constraint c JOIN pg_class t ON t.oid = c.conrelid JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE c.conrelid = ANY($1) AND c.contype IN ('p', 'u', 'f', 'c', 'x') AND c.conparentid = 0 \
                   AND c.coninhcount = 0 \
             UNION ALL \
             SELECT {}, 2, n.nspname, c.relname, ic.relname \
             FROM pg_index i JOIN pg_class ic ON ic.oid = i.indexrelid JOIN pg_class c ON c.oid = i.indrelid \
             JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE i.indrelid = ANY($1) AND NOT ic.relispartition \
                   AND NOT EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conindid = i.indexrelid \
                       AND c.conrelid = i.indrelid AND c.contype IN ('p', 'u', 'x')) \
             ORDER BY 2, 3, 4, 5", index_sql("pg_get_indexdef(i.indexrelid)")),
            &[&oids],
        )
        .await
        .map_err(describe)?;
    let made: Vec<String> = partitions.into_iter().map(|(_, made)| made).collect();
    let mut parts = vec![made.join("\n")];
    let own_lines: Vec<String> = own
        .iter()
        .map(|row| format!("{};", row.get::<_, String>(0)))
        .collect();
    if !own_lines.is_empty() {
        parts.push(own_lines.join("\n"));
    }
    Ok(parts)
}

// The columns of a foreign key (pg_constraint) in the order of key_of_row, and where they come from
const KEYS_SELECT: &str = "SELECT c.conname::text, sn.nspname::text, s.relname::text, \
    ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY AS k(attnum, place) \
          JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum ORDER BY k.place), \
    tn.nspname::text, t.relname::text, \
    ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY AS k(attnum, place) \
          JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.attnum ORDER BY k.place), \
    c.confdeltype::text, c.confupdtype::text";
const KEYS_FROM: &str = "FROM pg_constraint c \
    JOIN pg_class s ON s.oid = c.conrelid JOIN pg_namespace sn ON sn.oid = s.relnamespace \
    JOIN pg_class t ON t.oid = c.confrelid JOIN pg_namespace tn ON tn.oid = t.relnamespace \
    WHERE c.contype = 'f' AND c.conparentid = 0";

fn key_of_row(row: &tokio_postgres::Row) -> ForeignKey {
    let on_delete: String = row.get(7);
    let on_update: String = row.get(8);
    ForeignKey {
        name: row.get(0),
        database: row.get(1),
        table: row.get(2),
        columns: row.get(3),
        referenced_database: row.get(4),
        referenced_table: row.get(5),
        referenced_columns: row.get(6),
        on_delete: action_of(&on_delete).to_string(),
        on_update: action_of(&on_update).to_string(),
        compares_as_referenced: false,
    }
}

/// The foreign keys of every table of a schema
pub(crate) async fn read_database_foreign_keys(
    client: &Client,
    schema: &str,
) -> DbResult<Vec<ForeignKey>> {
    let sql = format!(
        "{KEYS_SELECT} {KEYS_FROM} AND sn.nspname = $1 ORDER BY s.relname, c.conname LIMIT {}",
        crate::FOREIGN_KEYS_MAX
    );
    let rows = client.query(&sql, &[&schema]).await.map_err(describe)?;
    Ok(rows.iter().map(key_of_row).collect())
}

/// What a delete or a change of a referenced row does (confdeltype, confupdtype)
fn action_of(code: &str) -> &'static str {
    match code {
        "r" => "RESTRICT",
        "c" => "CASCADE",
        "n" => "SET NULL",
        "d" => "SET DEFAULT",
        _ => "NO ACTION",
    }
}

/// The foreign keys of a table (its columns that point at other rows) and the ones that point at its rows. WHY
/// conparentid = 0: a key of a partitioned table is copied onto each of its parts, and only the key itself is shown.
pub(crate) async fn read_foreign_keys(
    client: &Client,
    oid: u32,
) -> DbResult<(Vec<ForeignKey>, Vec<ForeignKey>)> {
    let sql = format!(
        "{KEYS_SELECT}, c.conrelid = $1, c.confrelid = $1 {KEYS_FROM} \
         AND (c.conrelid = $1 OR c.confrelid = $1) ORDER BY sn.nspname, s.relname, c.conname"
    );
    let rows = client.query(&sql, &[&oid]).await.map_err(describe)?;
    let mut own = Vec::new();
    let mut referencing = Vec::new();
    for row in &rows {
        let key = key_of_row(row);
        if row.get::<_, bool>(10) {
            referencing.push(key.clone());
        }
        if row.get::<_, bool>(9) {
            own.push(key);
        }
    }
    Ok((own, referencing))
}

/// The condition of the rows whose columns have these values (Ex: "id" = '5' AND "code" = 'a''b'). WHY a value as
/// a text literal: PostgreSQL reads it as a value of the type of its column, as it reads the values of a Save.
pub(crate) fn row_filter(columns: &[String], values: &[CellValue]) -> DbResult<String> {
    if columns.is_empty() || columns.len() != values.len() {
        return Err("A link needs a value for each of its columns.".to_string());
    }
    let mut parts = Vec::new();
    for (column, value) in columns.iter().zip(values) {
        parts.push(format!("{} = {}", quote(column), value_literal(value)?));
    }
    Ok(parts.join(" AND "))
}

/// The types whose "=" finds the values that are the same (a domain, an array, a type of the person is asked by its text)
const COMPARED_TYPES: &[&str] = &[
    "smallint",
    "integer",
    "bigint",
    "numeric",
    "real",
    "double",
    "money",
    "boolean",
    "character",
    "text",
    "name",
    "bytea",
    "date",
    "time",
    "timestamp",
    "interval",
    "uuid",
    "inet",
    "cidr",
    "macaddr",
    "macaddr8",
    "oid",
    "jsonb",
    "bit",
    "\"char\"",
];

/// The condition that a column of a type has the value the grid shows of it ("Filter by this value"). WHY by the text
/// of most types: a json, an xml or a point has no "=", and the one of a box or a circle compares their size
pub(crate) fn value_condition(
    column: &str,
    type_name: &str,
    value: &CellValue,
) -> DbResult<String> {
    if let CellValue::Text(text) = value {
        let (term, literals) = compared(column, type_name, &[text]);
        return Ok(format!("{term} = {}", literals[0]));
    }
    row_filter(&[column.to_string()], std::slice::from_ref(value))
}

/// The first word of a type ("character" of "character varying(80)"); "" for an array
fn base_of(type_name: &str) -> String {
    let lower = type_name.trim().to_lowercase();
    if lower.ends_with("[]") {
        return String::new();
    }
    lower
        .split(['(', ' '])
        .next()
        .unwrap_or_default()
        .to_string()
}

/// A column of a type and the texts of its values as a comparison reads them exactly
fn compared(column: &str, type_name: &str, values: &[&str]) -> (String, Vec<String>) {
    let base = base_of(type_name);
    // WHY not a real: 0.1 is a numeric, and the real nearest to it is another number; in quotes it is read as a real
    let is_exact = EXACT_NUMBERS.contains(&base.as_str());
    let literals = if is_exact && values.iter().all(|text| is_plain_number(text)) {
        values.iter().map(|text| text.to_string()).collect()
    } else {
        values.iter().map(|text| literal_of(text)).collect()
    };
    if is_compared_type(type_name) {
        return (quote(column), literals);
    }
    (format!("{}::text", quote(column)), literals)
}

/// true: the server compares the values of the type as they are (value_condition)
pub(crate) fn is_compared_type(type_name: &str) -> bool {
    COMPARED_TYPES.contains(&base_of(type_name).as_str())
}

const EXACT_NUMBERS: &[&str] = &["smallint", "integer", "bigint", "numeric"];
/// The types LIKE reads as they are. WHY not a character(5): LIKE reads the spaces it is filled with, its text has none
const LIKE_TYPES: &[&str] = &["text", "citext", "name"];
const LIKE_TYPE_WITH_SIZE: &str = "character varying";
/// The numbers of PostgreSQL that are not written with digits
const NUMBER_WORDS: &[&str] = &["nan", "infinity", "-infinity", "inf", "-inf"];

/// The conditions of the window of the WHERE, as PostgreSQL reads them (filter.rs)
pub(crate) struct PostgresDialect;

impl Dialect for PostgresDialect {
    fn quote(&self, name: &str) -> String {
        quote(name)
    }

    fn equals(&self, column: &FilterColumn, value: &str) -> DbResult<String> {
        value_condition(
            &column.name,
            &column.type_name,
            &CellValue::Text(value.to_string()),
        )
    }

    fn compared(
        &self,
        column: &FilterColumn,
        values: &[&str],
        _is_list: bool,
    ) -> DbResult<(String, Vec<String>)> {
        Ok(compared(&column.name, &column.type_name, values))
    }

    fn like(&self, column: &FilterColumn) -> (String, &'static str) {
        let name = quote(&column.name);
        let type_name = column.type_name.to_lowercase();
        let is_read = LIKE_TYPES.contains(&type_name.as_str())
            || (type_name.starts_with(LIKE_TYPE_WITH_SIZE) && !type_name.ends_with("[]"));
        match is_read {
            true => (name, "ILIKE"),
            false => (format!("{name}::text"), "ILIKE"),
        }
    }

    fn text_literal(&self, text: &str) -> String {
        literal_of(text)
    }

    fn has_hours(&self, type_name: &str) -> bool {
        base_of(type_name) == "timestamp"
    }

    // WHY any text of money: its values are written with a sign ("$1,200.00")
    fn is_number(&self, type_name: &str, text: &str) -> bool {
        base_of(type_name) == "money"
            || NUMBER_WORDS.contains(&text.trim().to_lowercase().as_str())
            || text.trim().parse::<f64>().is_ok_and(f64::is_finite)
    }

    // WHY: real_column = 0.1 finds no row with 0.1 and = '0.1' finds it; a whole number takes 1e1 and not '1e1'
    fn is_quoted_number_same(&self) -> bool {
        false
    }

    // WHY: a name with no quotes is read in small letters
    fn is_same_name(&self, word: &str, name: &str) -> bool {
        word.to_lowercase() == name
    }
}

pub(crate) fn value_literal(value: &CellValue) -> DbResult<String> {
    match value {
        CellValue::Null => Err("The value is NULL: it points at no row.".to_string()),
        CellValue::Binary { binary, hex } => {
            // WHY checked: the hex comes from the page and goes into the condition as it is
            let is_hex = hex.len() % 2 == 0 && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
            if !is_hex {
                return Err("The bytes of the value are not hex.".to_string());
            }
            if hex.len() != binary * 2 {
                return Err(
                    "The value is longer than the bytes the table shows: its rows can not be found from it."
                        .to_string(),
                );
            }
            Ok(format!("decode('{hex}', 'hex')"))
        }
        CellValue::Text(text) => Ok(literal_of(text)),
    }
}

// WHY a check of the letters: the type is written into the statement as it is (Ex: "character varying(80)",
// "numeric(12,2)", "timestamp with time zone", "text[]"), so a quote, a ";" or a comment must never reach the server;
// a name in double quotes (a type of its own) is closed
fn check_type_name(type_name: &str) -> DbResult<()> {
    let is_plain = type_name
        .chars()
        .all(|letter| letter.is_ascii_alphanumeric() || TYPE_LETTERS.contains(letter));
    let is_closed = type_name.matches('"').count().is_multiple_of(2);
    if !is_plain || !is_closed || type_name.trim().is_empty() {
        return Err(format!(
            "\"{type_name}\" is not a type of PostgreSQL (Ex: integer, bigint, text, varchar(80), numeric(12,2), \
             boolean, date, timestamptz, jsonb)."
        ));
    }
    Ok(())
}

pub(crate) fn check_name(name: &str, what: &str) -> DbResult<()> {
    if name.trim().is_empty() {
        return Err(format!("A {what} needs a name."));
    }
    if name.len() > NAME_MAX_BYTES {
        return Err(format!(
            "The name of a {what} is {NAME_MAX_BYTES} bytes at most in PostgreSQL."
        ));
    }
    Ok(())
}

/// A collation as a name in quotes (Ex: pg_catalog."C" → "pg_catalog"."C"): it goes into the statement
fn collation_sql(collation: &str) -> DbResult<String> {
    let wrong = || format!("\"{collation}\" is not the name of a collation.");
    let mut parts = Vec::new();
    let mut rest = collation;
    loop {
        let (part, after) = if let Some(quoted) = rest.strip_prefix('"') {
            let mut name = String::new();
            let mut letters = quoted.char_indices();
            let end = loop {
                let (at, letter) = letters.next().ok_or_else(wrong)?;
                if letter != '"' {
                    name.push(letter);
                } else if quoted[at + 1..].starts_with('"') {
                    name.push('"');
                    letters.next();
                } else {
                    break at + 1;
                }
            };
            (name, &quoted[end..])
        } else {
            let end = rest
                .find(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'))
                .unwrap_or(rest.len());
            (rest[..end].to_string(), &rest[end..])
        };
        if part.is_empty() {
            return Err(wrong());
        }
        parts.push(quote(&part));
        if after.is_empty() {
            return Ok(parts.join("."));
        }
        rest = after.strip_prefix('.').ok_or_else(wrong)?;
    }
}

/// The value of the DEFAULT of a column
fn default_sql(column: &ColumnDefinition) -> DbResult<Option<String>> {
    match &column.default {
        ColumnDefault::None => Ok(None),
        ColumnDefault::Null => Ok(Some("NULL".to_string())),
        // WHY: 0x41 is how the page writes bytes; PostgreSQL would keep the four letters
        ColumnDefault::Text(text) if type_base(&column.type_name) == "bytea" => {
            Ok(Some(literal_of(&bytea_text(&written_bytes(text)))))
        }
        ColumnDefault::Text(text) => Ok(Some(literal_of(text))),
        ColumnDefault::Expression(expression) if is_now(expression) => {
            Ok(Some(expression.to_string()))
        }
        ColumnDefault::Expression(_) => Err(EXPRESSION_TEXT.to_string()),
    }
}

/// What PostgreSQL can not keep of a column the dialog writes
fn check_column(column: &ColumnDefinition) -> DbResult<()> {
    check_name(&column.name, "column")?;
    check_type_name(column.type_name.trim())?;
    if !column.on_update.is_empty() {
        return Err(
            "PostgreSQL has no ON UPDATE of a column: a trigger does it (in the SQL tab)."
                .to_string(),
        );
    }
    if !column.charset.is_empty() {
        return Err(
            "PostgreSQL keeps one character set for a database: a column has none of its own."
                .to_string(),
        );
    }
    if column.is_auto && column.is_nullable {
        return Err(AUTO_NULL_TEXT.to_string());
    }
    if column.is_auto && column.default != ColumnDefault::None {
        return Err(AUTO_DEFAULT_TEXT.to_string());
    }
    Ok(())
}

/// A type written to be compared: "Character Varying (80)" and "character varying(80)" are the same
fn type_key(type_name: &str) -> String {
    let lower = type_name.trim().to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    words
        .join(" ")
        .replace(" (", "(")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(", ", ",")
        .replace(" ,", ",")
}

/// The base of a type: "numeric" of "Numeric (10, 2)" (an array keeps its brackets)
fn type_base(type_name: &str) -> String {
    let key = type_key(type_name);
    match key.split_once('(') {
        Some((base, rest)) if !rest.ends_with("[]") => base.to_string(),
        _ => key,
    }
}

/// The part of the query of a TypeGuard that takes a value for the same one when only its zeros at the end change: "10"
/// in a numeric(10,2) is 10.00 ("": the types have no such value). WHY not "0012" or "1e3": the number does not give
/// those letters back.
fn same_number_exception(name: &str, old_type: &str, new_type: &str) -> String {
    let is_new_number = DECIMAL_TYPES.contains(&type_base(new_type).as_str());
    let old_base = type_base(old_type);
    let had_number_text =
        TEXT_TYPES.contains(&old_base.as_str()) || DECIMAL_TYPES.contains(&old_base.as_str());
    if !is_new_number || !had_number_text {
        return String::new();
    }
    // WHY CASE: the server may work out the parts of an AND in any order, and a text that is no number is an error.
    // WHY "C": a column whose collation is not deterministic takes no regular expression.
    format!(
        " AND NOT CASE WHEN {name}::text COLLATE \"C\" ~ '^-?(0|[1-9][0-9]*)([.][0-9]+)?$' \
         THEN {name}::text::numeric = {name}::{new_type} ELSE false END"
    )
}

/// The part of the query of a TypeGuard that finds a value that comes back the same and is still another one in the new
/// type: the integer -1 as an oid is 4294967295, the "char" A as an integer is 65, and a time of the zone of the session
/// comes back with its zone, which the new type does not keep ("": the types have no such value)
fn another_value_condition(name: &str, old_type: &str, new_type: &str) -> String {
    if is_clock_with_zone(old_type) && type_base(new_type).starts_with("time") {
        let keeps_zone = is_clock_with_zone(new_type);
        return if keeps_zone {
            String::new()
        } else {
            format!(" OR {name} {HAS_VALUE}")
        };
    }
    let (old_base, new_base) = (type_base(old_type), type_base(new_type));
    let has_codes = |base: &str| CODE_TYPES.contains(&base);
    if !has_codes(&old_base) && !has_codes(&new_base) {
        return String::new();
    }
    format!(
        " OR ({name} {HAS_VALUE} AND ({name}::{new_type})::text COLLATE \"C\" IS DISTINCT FROM {name}::text COLLATE \"C\")"
    )
}

/// "time with time zone", "time(3) with time zone", "timetz"
fn is_clock_with_zone(type_name: &str) -> bool {
    let key = type_key(type_name);
    key.starts_with("timetz")
        || (key.starts_with("time")
            && !key.starts_with("timestamp")
            && key.contains("with time zone"))
}

/// A change of the type of a column: the query that counts the values the new type would change
pub(crate) struct TypeGuard {
    sql: String,
    column: String,
    type_name: String,
}

/// A default written as a text, tried in the type of its column before the change. WHY: PostgreSQL takes
/// varchar(5) DEFAULT 'ABCDEFGHIJ' with no error, and then every new row without a value of that column fails
struct DefaultGuard {
    column: String,
    type_name: String,
    text: String,
}

impl DefaultGuard {
    fn of(column: &ColumnDefinition) -> Option<Self> {
        let ColumnDefault::Text(text) = &column.default else {
            return None;
        };
        Some(Self {
            column: column.name.clone(),
            type_name: column.type_name.trim().to_string(),
            text: text.clone(),
        })
    }

    fn refused(&self, reason: &str) -> String {
        format!(
            "The default {} of \"{}\" does not fit {}: {reason}. Write one that fits; nothing is changed.",
            self.text, self.column, self.type_name
        )
    }
}

/// The statements of a change, and the checks of a new type and of the defaults that run before them
pub(crate) struct ChangePlan {
    statements: Vec<String>,
    guard: Option<TypeGuard>,
    defaults: Vec<DefaultGuard>,
}

impl ChangePlan {
    fn of(statements: Vec<String>) -> Self {
        ChangePlan {
            statements,
            guard: None,
            defaults: Vec::new(),
        }
    }

    /// The same plan with the defaults of its columns tried first
    fn with_defaults<'a>(
        mut self,
        columns: impl IntoIterator<Item = &'a ColumnDefinition>,
    ) -> Self {
        self.defaults
            .extend(columns.into_iter().filter_map(DefaultGuard::of));
        self
    }
}

/// The statements of a new form of a column, in the order they can run: a lost auto increment, the type, NULL, the
/// default, a new auto increment, the name, the comment
fn change_column_plan(
    target: &str,
    old: &PgColumn,
    column: &ColumnDefinition,
) -> DbResult<ChangePlan> {
    let was = definition_of(old)?;
    check_column(column)?;
    if was == *column {
        return Err("The column is as it was: nothing to change.".to_string());
    }
    let name = quote(&old.name);
    let alter = format!("ALTER TABLE {target} ALTER COLUMN {name}");
    let mut statements = Vec::new();
    let mut guard = None;
    let loses_auto = was.is_auto && !column.is_auto;
    if loses_auto && !old.identity.is_empty() {
        statements.push(format!("{alter} DROP IDENTITY"));
    }
    let type_name = column.type_name.trim();
    let is_new_type = type_key(type_name) != type_key(&was.type_name);
    // WHY with a new type too: the default stays as it was written, and a new row gets it rounded to the new type
    let is_default_tried = is_new_type || column.default != was.default;
    if is_default_tried {
        check_default(column, Keeper::Postgres)?;
    }
    if is_new_type || column.collation != was.collation {
        let collate = if column.collation.is_empty() {
            String::new()
        } else {
            format!(" COLLATE {}", collation_sql(&column.collation)?)
        };
        statements.push(format!(
            "{alter} TYPE {type_name}{collate} USING {name}::{type_name}"
        ));
        if is_new_type {
            // WHY "C" in the comparison: a collation that is not deterministic takes "AB-" for "AB" (ICU that
            // leaves out the signs), and a text cut to varchar(2) would look kept
            guard = Some(TypeGuard {
                sql: format!(
                    "SELECT count(*), min({name}::text) FROM {target} WHERE {name} {HAS_VALUE} \
                     AND (({name}::{type_name})::{})::text COLLATE \"C\" IS DISTINCT FROM {name}::text COLLATE \"C\"{}{}",
                    was.type_name,
                    same_number_exception(&name, &was.type_name, type_name),
                    another_value_condition(&name, &was.type_name, type_name)
                ),
                column: old.name.clone(),
                type_name: type_name.to_string(),
            });
        }
    }
    if column.is_nullable != was.is_nullable {
        let word = if column.is_nullable { "DROP" } else { "SET" };
        statements.push(format!("{alter} {word} NOT NULL"));
    }
    // WHY a serial that is no more auto: its default (the nextval) goes, or becomes the new one
    let loses_serial = loses_auto && old.is_serial();
    if loses_serial || column.default != was.default {
        match default_sql(column)? {
            Some(value) => statements.push(format!("{alter} SET DEFAULT {value}")),
            None => statements.push(format!("{alter} DROP DEFAULT")),
        }
    }
    if column.is_auto && !was.is_auto {
        statements.push(format!("{alter} ADD GENERATED BY DEFAULT AS IDENTITY"));
        statements.push(next_number_sql(target, &old.name));
    }
    let new_name = quote(&column.name);
    if column.name != old.name {
        statements.push(format!(
            "ALTER TABLE {target} RENAME COLUMN {name} TO {new_name}"
        ));
    }
    if column.comment != was.comment {
        statements.push(comment_sql(target, &column.name, &column.comment));
    }
    let plan = ChangePlan {
        statements,
        guard,
        defaults: Vec::new(),
    };
    Ok(plan.with_defaults(is_default_tried.then_some(column)))
}

/// The statement that makes the next number of a new auto increment one more than the greatest value of the column
/// (its rows keep their values)
fn next_number_sql(target: &str, column: &str) -> String {
    let name = quote(column);
    format!(
        "SELECT setval(pg_get_serial_sequence({}, {}), GREATEST(COALESCE(max({name}), 0), 0) + 1, false) \
         FROM {target}",
        literal_of(target),
        literal_of(column)
    )
}

fn comment_sql(target: &str, column: &str, comment: &str) -> String {
    let value = if comment.is_empty() {
        "NULL".to_string()
    } else {
        literal_of(comment)
    };
    format!("COMMENT ON COLUMN {target}.{} IS {value}", quote(column))
}

fn add_column_plan(
    target: &str,
    column: &ColumnDefinition,
    after: &Option<String>,
) -> DbResult<ChangePlan> {
    check_column(column)?;
    check_default(column, Keeper::Postgres)?;
    if after.is_some() {
        return Err("PostgreSQL adds a column at the end of the table.".to_string());
    }
    let mut statements = vec![format!(
        "ALTER TABLE {target} ADD COLUMN {}",
        column_part(column)?
    )];
    if !column.comment.is_empty() {
        statements.push(comment_sql(target, &column.name, &column.comment));
    }
    Ok(ChangePlan::of(statements).with_defaults([column]))
}

/// "name type COLLATE ... NOT NULL DEFAULT ...": a column in ADD COLUMN or in CREATE TABLE (checked before)
fn column_part(column: &ColumnDefinition) -> DbResult<String> {
    let mut sql = format!("{} {}", quote(&column.name), column.type_name.trim());
    if !column.collation.is_empty() {
        sql.push_str(&format!(" COLLATE {}", collation_sql(&column.collation)?));
    }
    if column.is_auto {
        sql.push_str(" GENERATED BY DEFAULT AS IDENTITY");
    }
    if !column.is_nullable {
        sql.push_str(" NOT NULL");
    }
    if let Some(value) = default_sql(column)? {
        sql.push_str(&format!(" DEFAULT {value}"));
    }
    Ok(sql)
}

/// The table with its key id, then its columns; their comments after it (in the same transaction)
fn create_table_plan(target: &str, columns: &[ColumnDefinition]) -> DbResult<ChangePlan> {
    check_new_columns(columns, NEW_TABLE_KEY)?;
    let mut parts = vec![format!(
        "{} integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY",
        quote(NEW_TABLE_KEY)
    )];
    let mut comments = Vec::new();
    for column in columns {
        check_column(column)?;
        check_default(column, Keeper::Postgres)?;
        parts.push(column_part(column)?);
        if !column.comment.is_empty() {
            comments.push(comment_sql(target, &column.name, &column.comment));
        }
    }
    let mut statements = vec![format!("CREATE TABLE {target} ({})", parts.join(", "))];
    statements.extend(comments);
    Ok(ChangePlan::of(statements).with_defaults(columns))
}

fn add_index_sql(
    target: &str,
    name: &str,
    columns: &[String],
    is_unique: bool,
) -> DbResult<String> {
    if columns.is_empty() {
        return Err("Choose the columns of the index.".to_string());
    }
    if columns.iter().any(|column| column.contains('(')) {
        return Err(
            "PostgreSQL has no index of the first characters of a column: index the whole column."
                .to_string(),
        );
    }
    let name = name.trim();
    // WHY no name: PostgreSQL names it (Ex: customers_city_idx)
    let named = if name.is_empty() {
        String::new()
    } else {
        check_name(name, "index")?;
        format!("{} ", quote(name))
    };
    let names: Vec<String> = columns.iter().map(|column| quote(column)).collect();
    let unique = if is_unique { "UNIQUE " } else { "" };
    Ok(format!(
        "CREATE {unique}INDEX {named}ON {target} ({})",
        names.join(", ")
    ))
}

/// WHY: PostgreSQL 14 and older drop the generated columns of a column with it, without a word (a newer one refuses). The
/// older ones keep the tie on the column itself, the newer ones on its expression (pg_attrdef)
async fn check_not_computed_from(
    client: &Client,
    relation: &Relation,
    column: &str,
) -> DbResult<()> {
    let rows = client
        .query(
            "SELECT DISTINCT made.attname::text FROM pg_depend d \
             JOIN pg_attribute used ON used.attrelid = d.refobjid AND used.attnum = d.refobjsubid \
             LEFT JOIN pg_attrdef e ON d.classid = 'pg_attrdef'::regclass AND e.oid = d.objid \
             JOIN pg_attribute made ON made.attrelid = d.refobjid AND made.attgenerated <> '' \
              AND made.attnum = CASE WHEN d.classid = 'pg_class'::regclass AND d.objid = d.refobjid THEN d.objsubid \
                                     WHEN e.adrelid = d.refobjid THEN e.adnum END \
             WHERE d.refclassid = 'pg_class'::regclass AND d.refobjid = $1 AND used.attname = $2 \
              AND made.attnum <> used.attnum ORDER BY 1",
            &[&relation.oid, &column],
        )
        .await
        .map_err(describe)?;
    if rows.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = rows
        .iter()
        .map(|row| quote(&row.get::<_, String>(0)))
        .collect();
    Err(format!(
        "The column {} is used by a generated column of the table: {}. Drop that one first.",
        quote(column),
        names.join(", ")
    ))
}

/// The table, then its partitions and the tables that inherit from it: a change of a column is done in all of them
async fn with_partitions(client: &Client, relation: &Relation) -> DbResult<Vec<u32>> {
    let rows = client
        .query(
            "WITH RECURSIVE parts AS (SELECT i.inhrelid FROM pg_inherits i WHERE i.inhparent = $1 \
             UNION SELECT i.inhrelid FROM pg_inherits i JOIN parts ON parts.inhrelid = i.inhparent) \
             SELECT inhrelid FROM parts",
            &[&relation.oid],
        )
        .await
        .map_err(describe)?;
    let parts = rows.iter().map(|row| row.get(0));
    Ok(std::iter::once(relation.oid).chain(parts).collect())
}

/// The tables that lose the column when it is dropped from the table, the table first. WHY not all of with_partitions(): a
/// table that inherits a column and has it of its own too, or from another table, keeps it
async fn tables_that_lose(
    client: &Client,
    relation: &Relation,
    column: &str,
) -> DbResult<Vec<u32>> {
    let rows = client
        .query(
            "WITH RECURSIVE parts AS (SELECT i.inhparent, i.inhrelid FROM pg_inherits i WHERE i.inhparent = $1 \
             UNION SELECT i.inhparent, i.inhrelid FROM pg_inherits i JOIN parts ON parts.inhrelid = i.inhparent) \
             SELECT parts.inhparent, parts.inhrelid, a.attinhcount::int4 FROM parts \
             JOIN pg_attribute a ON a.attrelid = parts.inhrelid AND a.attname = $2 AND NOT a.attislocal",
            &[&relation.oid, &column],
        )
        .await
        .map_err(describe)?;
    let parts: Vec<(u32, u32, i32)> = rows
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .collect();
    let mut gone = vec![relation.oid];
    loop {
        // A table loses the column with the last one it has it from
        let next = parts.iter().find(|(_, table, from_count)| {
            let gone_count = parts
                .iter()
                .filter(|(parent, child, _)| child == table && gone.contains(parent))
                .count();
            !gone.contains(table) && gone_count as i32 >= *from_count
        });
        match next {
            Some((_, table, _)) => gone.push(*table),
            None => return Ok(gone),
        }
    }
}

/// WHY: PostgreSQL drops a key, a CHECK or an index with any one of its columns, without a word: the other columns lose
/// their rule (a primary key with INCLUDE, the UNIQUE of two columns), and the same row can be added twice. What is only
/// of the column goes with it.
/// tables: tables_that_lose(): a partition may have keys of its own (what it has from its table is told once, as the one of
/// the table).
async fn check_no_shared_key(client: &Client, tables: &[u32], column: &str) -> DbResult<()> {
    let rows = client
        .query(
            "SELECT DISTINCT COALESCE(quote_ident(c.conname) || ' ' || pg_get_constraintdef(c.oid) \
                                          || CASE WHEN d.refobjid <> $3 THEN ' of ' || d.refobjid::regclass ELSE '' END, \
                                      pg_get_indexdef(i.indexrelid)) \
             FROM pg_depend d \
             JOIN pg_attribute used ON used.attrelid = d.refobjid AND used.attnum = d.refobjsubid \
             LEFT JOIN pg_constraint c ON d.classid = 'pg_constraint'::regclass AND c.oid = d.objid \
             LEFT JOIN pg_index i ON d.classid = 'pg_class'::regclass AND i.indexrelid = d.objid \
              AND NOT EXISTS (SELECT 1 FROM pg_constraint k WHERE k.conindid = i.indexrelid AND k.conrelid = i.indrelid) \
             WHERE d.refclassid = 'pg_class'::regclass AND d.refobjid = ANY($1) AND used.attname = $2 AND d.deptype = 'a' \
              AND (c.oid IS NOT NULL OR i.indexrelid IS NOT NULL) \
              AND (d.refobjid = $3 OR COALESCE(c.conislocal, true) \
                   AND NOT EXISTS (SELECT 1 FROM pg_inherits h WHERE h.inhrelid = i.indexrelid)) \
              AND EXISTS (SELECT 1 FROM pg_depend o WHERE o.classid = d.classid AND o.objid = d.objid \
                          AND o.refclassid = d.refclassid AND o.refobjid = d.refobjid \
                          AND o.refobjsubid > 0 AND o.refobjsubid <> d.refobjsubid) \
             ORDER BY 1",
            &[&tables, &column, &tables[0]],
        )
        .await
        .map_err(describe)?;
    if rows.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    Err(format!(
        "PostgreSQL would drop this with the column {}, and it is of other columns too: {}. Drop it first (Structure, or \
         ALTER TABLE ... DROP CONSTRAINT in an SQL tab), then the column.",
        quote(column),
        names.join("; ")
    ))
}

/// DROP INDEX, or the DROP CONSTRAINT of a unique key whose index it is (PostgreSQL drops the index with it)
async fn drop_index_sql(
    client: &Client,
    relation: &Relation,
    schema: &str,
    target: &str,
    name: &str,
) -> DbResult<String> {
    if name == PRIMARY {
        return Err(PRIMARY_TEXT.to_string());
    }
    let constraint = client
        .query_opt(
            "SELECT c.conname::text, c.contype::text FROM pg_constraint c JOIN pg_class i ON i.oid = c.conindid \
             WHERE c.conrelid = $1 AND i.relname = $2 AND c.contype IN ('p', 'u', 'x')",
            &[&relation.oid, &name],
        )
        .await
        .map_err(describe)?;
    let Some(constraint) = constraint else {
        return Ok(format!("DROP INDEX {}.{}", quote(schema), quote(name)));
    };
    let kind: String = constraint.get(1);
    if kind == "p" {
        return Err(PRIMARY_TEXT.to_string());
    }
    let constraint_name: String = constraint.get(0);
    Ok(format!(
        "ALTER TABLE {target} DROP CONSTRAINT {}",
        quote(&constraint_name)
    ))
}

/// The statements of a change of the structure of a table (createTable: the new table)
async fn plan_of(
    client: &Client,
    schema: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<ChangePlan> {
    let target = format!("{}.{}", quote(schema), quote(table));
    if let SchemaChange::CreateTable { columns } = change {
        check_name(table, "table")?;
        return create_table_plan(&target, columns);
    }
    let relation = find_relation(client, schema, table).await?;
    let word = relation_word(&relation);
    let tables = match change {
        SchemaChange::DropColumn { name } => tables_that_lose(client, &relation, name).await?,
        _ => with_partitions(client, &relation).await?,
    };
    match change {
        SchemaChange::RenameTable { new_name } => {
            check_name(new_name.trim(), "table")?;
            check_postgres(client, &tables, schema, table, change).await?;
            return Ok(ChangePlan::of(vec![format!(
                "ALTER {word} {target} RENAME TO {}",
                quote(new_name.trim())
            )]));
        }
        SchemaChange::DropTable => {
            check_postgres(client, &tables, schema, table, change).await?;
            return Ok(ChangePlan::of(vec![format!("DROP {word} {target}")]));
        }
        _ => {}
    }
    if relation.kind != "table" {
        return Err(VIEW_TEXT.to_string());
    }
    check_postgres(client, &tables, schema, table, change).await?;
    match change {
        SchemaChange::AddColumn { column, after } => add_column_plan(&target, column, after),
        SchemaChange::ChangeColumn { name, column } => {
            let columns = read_columns(client, relation.oid).await?;
            let Some(old) = columns.iter().find(|item| &item.name == name) else {
                return Err(format!("The table has no column \"{name}\"."));
            };
            change_column_plan(&target, old, column)
        }
        SchemaChange::DropColumn { name } => {
            check_not_computed_from(client, &relation, name).await?;
            check_no_shared_key(client, &tables, name).await?;
            Ok(ChangePlan::of(vec![format!(
                "ALTER TABLE {target} DROP COLUMN {}",
                quote(name)
            )]))
        }
        SchemaChange::AddIndex {
            name,
            columns,
            is_unique,
        } => Ok(ChangePlan::of(vec![add_index_sql(
            &target, name, columns, *is_unique,
        )?])),
        SchemaChange::DropIndex { name } => Ok(ChangePlan::of(vec![
            drop_index_sql(client, &relation, schema, &target, name).await?,
        ])),
        SchemaChange::RenameTable { .. }
        | SchemaChange::DropTable
        | SchemaChange::CreateTable { .. } => Err("The change is not known.".to_string()),
    }
}

/// The statements a change runs, as the dialog shows them before it runs
pub(crate) async fn statements_of(
    client: &Client,
    schema: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<Vec<String>> {
    Ok(plan_of(client, schema, table, change).await?.statements)
}

/// Runs a change of the structure in one transaction: all its statements, or none of them
pub(crate) async fn run_change(
    client: &mut Client,
    schema: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let plan = plan_of(client, schema, table, change).await?;
    let target = format!("{}.{}", quote(schema), quote(table));
    let transaction = client.transaction().await.map_err(describe)?;
    let done = run_plan(&transaction, &target, &plan).await;
    finish(transaction, done).await
}

async fn run_plan(transaction: &Transaction<'_>, target: &str, plan: &ChangePlan) -> DbResult<()> {
    // WHY a limit: a change waits for a table another session uses, and every reader of the table would wait behind
    // it (other people of a server too)
    run(
        transaction,
        &format!("SET LOCAL lock_timeout = '{LOCK_WAIT}'"),
    )
    .await?;
    for default in &plan.defaults {
        try_default(transaction, default).await?;
    }
    if let Some(guard) = &plan.guard {
        // WHY the lock first: no row may change between the check and the new type
        run(
            transaction,
            &format!("LOCK TABLE {target} IN ACCESS EXCLUSIVE MODE"),
        )
        .await?;
        check_guard(transaction, guard).await?;
    }
    for statement in &plan.statements {
        run(transaction, statement).await?;
    }
    Ok(())
}

async fn run(transaction: &Transaction<'_>, statement: &str) -> DbResult<()> {
    transaction
        .execute(statement, &[])
        .await
        .map(|_| ())
        .map_err(describe_change)
}

pub(crate) fn describe_change(error: tokio_postgres::Error) -> String {
    if error.code() == Some(&SqlState::LOCK_NOT_AVAILABLE) {
        return LOCKED_TEXT.to_string();
    }
    describe(error)
}

/// Stops a default its column would refuse (or cut) in the next new row
async fn try_default(transaction: &Transaction<'_>, default: &DefaultGuard) -> DbResult<()> {
    let sql = format!(
        "SELECT v.kept::text, {} FROM (SELECT {}::{} AS kept) v",
        base_type_sql("pg_typeof(v.kept)::oid", "-1"),
        literal_of(&default.text),
        default.type_name
    );
    let row = transaction
        .query_one(&sql, &[])
        .await
        .map_err(|error| default.refused(describe(error).trim_end_matches('.')))?;
    let kept: Option<String> = row.get(0);
    // WHY again: the dialog has only the name of a domain, the server knows what stands under it
    let base_type: String = row.get(1);
    if base_type != default.type_name {
        ColumnRule::of_type(&default.column, &base_type, Keeper::Postgres)
            .map_or(Ok(()), |rule| rule.check(&default.text))?;
    }
    // WHY only the texts: a number, a date or a JSON is written back in other letters (12.50, 2026-01-02). WHY the
    // spaces: a character(5) gives its value back without the ones at its end
    let is_text = TEXT_TYPES.contains(&type_base(&default.type_name).as_str());
    let kept = kept.unwrap_or_default();
    if is_text && kept.trim_end_matches(' ') != default.text.trim_end_matches(' ') {
        return Err(default.refused(&format!("it would be \"{kept}\"")));
    }
    Ok(())
}

/// Stops a new type that would change a value of the column (a text cut, a number rounded, a time lost)
async fn check_guard(transaction: &Transaction<'_>, guard: &TypeGuard) -> DbResult<()> {
    let row = transaction
        .query_one(guard.sql.as_str(), &[])
        .await
        .map_err(|error| {
            format!(
                "\"{}\" can not become {}: {}",
                guard.column,
                guard.type_name,
                describe_change(error)
            )
        })?;
    let count: i64 = row.get(0);
    if count == 0 {
        return Ok(());
    }
    let example: Option<String> = row.get(1);
    Err(changed_values_text(
        &guard.type_name,
        &guard.column,
        count.unsigned_abs(),
        &example.unwrap_or_default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pg_column(name: &str, type_name: &str) -> PgColumn {
        PgColumn {
            name: name.to_string(),
            type_name: type_name.to_string(),
            base_type: String::new(),
            is_nullable: true,
            default_expr: None,
            identity: String::new(),
            generated: String::new(),
            comment: String::new(),
            collation: String::new(),
            kind: "text".to_string(),
            choices: Vec::new(),
        }
    }

    const TARGET: &str = "\"shop\".\"items\"";

    #[test]
    fn a_default_of_the_server_is_read_back_or_locked() {
        let read = |text: &str| default_of(Some(text));
        assert_eq!(
            read("'new'::character varying"),
            Ok(ColumnDefault::Text("new".to_string()))
        );
        assert_eq!(
            read("'it''s'::text"),
            Ok(ColumnDefault::Text("it's".to_string()))
        );
        assert_eq!(
            read("E'a\\\\b\\n'::text"),
            Ok(ColumnDefault::Text("a\\b\n".to_string()))
        );
        assert_eq!(
            read("'{}'::text[]"),
            Ok(ColumnDefault::Text("{}".to_string()))
        );
        assert_eq!(
            read("'-1'::integer"),
            Ok(ColumnDefault::Text("-1".to_string()))
        );
        assert_eq!(read("(-1.5)"), Ok(ColumnDefault::Text("-1.5".to_string())));
        assert_eq!(read("0"), Ok(ColumnDefault::Text("0".to_string())));
        assert_eq!(read("1e10"), Ok(ColumnDefault::Text("1e10".to_string())));
        assert_eq!(read("true"), Ok(ColumnDefault::Text("true".to_string())));
        assert_eq!(read("NULL::text"), Ok(ColumnDefault::Null));
        assert_eq!(
            read("CURRENT_TIMESTAMP"),
            Ok(ColumnDefault::Expression("CURRENT_TIMESTAMP".to_string()))
        );
        assert_eq!(
            read("CURRENT_TIMESTAMP(3)"),
            Ok(ColumnDefault::Expression(
                "CURRENT_TIMESTAMP(3)".to_string()
            ))
        );
        assert_eq!(
            read("now()"),
            Ok(ColumnDefault::Expression("now()".to_string()))
        );
        assert!(read("('a'::text || 'b'::text)").is_err());
        assert!(read("'a'::text || 'b'").is_err());
        assert!(read("gen_random_uuid()").is_err());
        assert!(read("1.").is_err());
        assert_eq!(default_of(None), Ok(ColumnDefault::None));
    }

    #[test]
    fn a_text_is_written_as_a_literal_that_reads_the_same_everywhere() {
        assert_eq!(literal_of("it's"), "'it''s'");
        assert_eq!(literal_of("a\\b'c"), "E'a\\\\b''c'");
        assert_eq!(literal_of("two\nlines"), "E'two\\x0alines'");
        assert_eq!(
            row_filter(
                &["id".to_string(), "photo".to_string()],
                &[
                    CellValue::Text("5".to_string()),
                    CellValue::Binary {
                        binary: 2,
                        hex: "0aff".to_string()
                    }
                ]
            ),
            Ok("\"id\" = '5' AND \"photo\" = decode('0aff', 'hex')".to_string())
        );
        let cut = CellValue::Binary {
            binary: 9,
            hex: "0aff".to_string(),
        };
        assert!(row_filter(&["photo".to_string()], &[cut]).is_err());
        let wrong = CellValue::Binary {
            binary: 1,
            hex: "z'".to_string(),
        };
        assert!(row_filter(&["photo".to_string()], &[wrong]).is_err());
        assert!(row_filter(&["id".to_string()], &[CellValue::Null]).is_err());
    }

    #[test]
    fn a_type_and_a_collation_are_checked_before_they_reach_the_statement() {
        assert!(check_type_name("character varying(80)").is_ok());
        assert!(check_type_name("timestamp(3) with time zone").is_ok());
        assert!(check_type_name("\"My Type\"[]").is_ok());
        assert!(check_type_name("int; DROP TABLE x").is_err());
        assert!(check_type_name("text -- x").is_err());
        assert!(check_type_name("text DEFAULT 'a'").is_err());
        assert!(check_type_name("\"open").is_err());
        assert_eq!(
            collation_sql("pg_catalog.\"C\""),
            Ok("\"pg_catalog\".\"C\"".to_string())
        );
        assert_eq!(
            collation_sql("public.\"a\"\"b\""),
            Ok("\"public\".\"a\"\"b\"".to_string())
        );
        assert!(collation_sql("x\"; DROP").is_err());
        assert!(collation_sql("a..b").is_err());
        assert_eq!(
            type_key("Character  Varying (80)"),
            type_key("character varying(80)")
        );
        assert_eq!(type_key("numeric(12, 2)"), "numeric(12,2)");
    }

    fn definition(old: &PgColumn) -> ColumnDefinition {
        definition_of(old).unwrap()
    }

    #[test]
    fn a_new_form_of_a_column_writes_only_what_changed() {
        let old = pg_column("note", "character varying(80)");
        let same = definition(&old);
        assert!(change_column_plan(TARGET, &old, &same).is_err());

        let mut renamed = definition(&old);
        renamed.name = "memo".to_string();
        renamed.comment = "it's a memo".to_string();
        let plan = change_column_plan(TARGET, &old, &renamed).unwrap();
        assert!(plan.guard.is_none());
        assert_eq!(
            plan.statements,
            vec![
                "ALTER TABLE \"shop\".\"items\" RENAME COLUMN \"note\" TO \"memo\"",
                "COMMENT ON COLUMN \"shop\".\"items\".\"memo\" IS 'it''s a memo'",
            ]
        );

        let mut typed = definition(&old);
        typed.type_name = "varchar(10)".to_string();
        typed.is_nullable = false;
        typed.default = ColumnDefault::Text("none".to_string());
        let plan = change_column_plan(TARGET, &old, &typed).unwrap();
        assert_eq!(
            plan.statements,
            vec![
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"note\" TYPE varchar(10) USING \"note\"::varchar(10)",
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"note\" SET NOT NULL",
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"note\" SET DEFAULT 'none'",
            ]
        );
        assert_eq!(
            plan.guard.unwrap().sql,
            "SELECT count(*), min(\"note\"::text) FROM \"shop\".\"items\" WHERE \"note\" IS DISTINCT FROM NULL \
             AND ((\"note\"::varchar(10))::character varying(80))::text COLLATE \"C\" IS DISTINCT FROM \
             \"note\"::text COLLATE \"C\""
        );
    }

    #[test]
    fn the_same_number_is_taken_only_where_a_number_may_have_other_zeros() {
        let is_taken = |old: &str, new: &str| !same_number_exception("\"v\"", old, new).is_empty();
        assert!(is_taken("character varying(80)", "Numeric (10, 2)"));
        assert!(is_taken("text", "decimal"));
        assert!(is_taken("numeric", "numeric(10,2)"));
        for (old, new) in [
            ("text", "integer"),
            ("text", "varchar(5)"),
            ("double precision", "numeric(10,2)"),
            ("text[]", "numeric(10,2)[]"),
            ("text[]", "numeric[]"),
        ] {
            assert!(!is_taken(old, new), "{old} as {new}");
        }
    }

    #[test]
    fn auto_increment_comes_and_goes_with_its_number() {
        let mut number = pg_column("code", "integer");
        number.is_nullable = false;
        let mut auto = definition(&number);
        auto.is_auto = true;
        let plan = change_column_plan(TARGET, &number, &auto).unwrap();
        assert_eq!(
            plan.statements,
            vec![
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"code\" ADD GENERATED BY DEFAULT AS IDENTITY",
                "SELECT setval(pg_get_serial_sequence('\"shop\".\"items\"', 'code'), \
                 GREATEST(COALESCE(max(\"code\"), 0), 0) + 1, false) FROM \"shop\".\"items\"",
            ]
        );
        auto.is_nullable = true;
        assert_eq!(
            change_column_plan(TARGET, &number, &auto).err().unwrap(),
            AUTO_NULL_TEXT
        );

        let mut identity = number;
        identity.identity = "d".to_string();
        let mut plain = definition(&identity);
        plain.is_auto = false;
        let plan = change_column_plan(TARGET, &identity, &plain).unwrap();
        assert_eq!(
            plan.statements,
            vec!["ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"code\" DROP IDENTITY"]
        );

        let mut serial = pg_column("id", "integer");
        serial.is_nullable = false;
        serial.default_expr = Some("nextval('items_id_seq'::regclass)".to_string());
        let as_it_is = definition(&serial);
        assert!(as_it_is.is_auto);
        assert_eq!(as_it_is.default, ColumnDefault::None);
        let mut plain = as_it_is;
        plain.is_auto = false;
        let plan = change_column_plan(TARGET, &serial, &plain).unwrap();
        assert_eq!(
            plan.statements,
            vec!["ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"id\" DROP DEFAULT"]
        );
    }

    #[test]
    fn a_default_of_bytes_is_written_as_bytes() {
        for (text, literal) in [
            ("0x41", "E'\\\\x41'"),
            ("\\x41", "E'\\\\x41'"),
            ("ab", "E'\\\\x6162'"),
        ] {
            let mut column = definition(&pg_column("data", "bytea"));
            column.default = ColumnDefault::Text(text.to_string());
            assert_eq!(
                default_sql(&column),
                Ok(Some(literal.to_string())),
                "{text}"
            );
        }
    }

    #[test]
    fn a_new_column_and_an_index() {
        let mut column = definition(&pg_column("price", "numeric(12,2)"));
        column.is_nullable = false;
        column.default = ColumnDefault::Text("0".to_string());
        assert_eq!(
            add_column_plan(TARGET, &column, &None).unwrap().statements,
            vec!["ALTER TABLE \"shop\".\"items\" ADD COLUMN \"price\" numeric(12,2) NOT NULL DEFAULT '0'"]
        );
        assert!(add_column_plan(TARGET, &column, &Some(String::new())).is_err());
        column.on_update = "CURRENT_TIMESTAMP".to_string();
        assert!(add_column_plan(TARGET, &column, &None).is_err());
        assert_eq!(
            add_index_sql(TARGET, "", &["a".to_string(), "b".to_string()], true),
            Ok("CREATE UNIQUE INDEX ON \"shop\".\"items\" (\"a\", \"b\")".to_string())
        );
        assert!(add_index_sql(TARGET, "", &["name(10)".to_string()], false).is_err());
        assert!(add_index_sql(TARGET, &"x".repeat(64), &["a".to_string()], false).is_err());
    }
}
