// Bismillah
//
// pg_save.rs - Ozden DB v0.4
// THE SAVE OF A TABLE OF POSTGRESQL, and the import of a CSV file into it: all the statements in one transaction,
// all of them or none. Each changed or deleted row is found by its primary key and must be exactly one row; a changed
// cell is compared with the text the page read, so the change of another session is never written over. Every value
// goes to the server as a text, which it reads as a literal of the type of its column.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::doubt::SaveError;
use crate::grid::{
    cell_sql, changed_text, check_editable, deleted_changed_text, describe_row, fill_marks,
    row_gone_text, save_sql_text, shown_bytes, NOT_ADDED_TEXT,
};
use crate::import::{hex_bytes, not_taken_text, CsvImport, CsvReader, CsvRecord};
use crate::pg_schema::literal_of;
use crate::postgres::{describe, quote, table_name};
use crate::written::{check_record, ColumnRule, Keeper};
use crate::{CellEdit, CellRequest, ColumnInfo, DbResult, RowChange, TableEdits, TableInfo};
use bytes::BytesMut;
use std::error::Error;
use std::io::BufRead;
use tokio_postgres::error::SqlState;
use tokio_postgres::types::{to_sql_checked, Format, IsNull, ToSql, Type};
use tokio_postgres::{Client, Transaction};

// How long a Save or an import waits for a row another session holds
const LOCK_WAIT: &str = "10s";
const LOCKED_TEXT: &str =
    "Another session holds a row of the Save (a transaction it has not ended): Ozden DB \
     waited 10 s, and nothing is saved. End that transaction, then save again.";

/// A value sent as its text (None: NULL). WHY the text format: the page has only texts, and the server reads one as
/// it reads a literal of the column ("12.50" for a numeric, "{a,b}" for an array, "2026-01-01" for a date), with no
/// value of Rust between them that could change it.
#[derive(Debug)]
pub(crate) struct TextValue(pub(crate) Option<String>);

impl ToSql for TextValue {
    fn to_sql(
        &self,
        _ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        let Some(text) = &self.0 else {
            return Ok(IsNull::Yes);
        };
        out.extend_from_slice(text.as_bytes());
        Ok(IsNull::No)
    }

    fn accepts(_ty: &Type) -> bool {
        true
    }

    fn encode_format(&self, _ty: &Type) -> Format {
        Format::Text
    }

    to_sql_checked!();
}

pub(crate) fn params_of(values: &[TextValue]) -> Vec<&(dyn ToSql + Sync)> {
    values
        .iter()
        .map(|value| value as &(dyn ToSql + Sync))
        .collect()
}

/// The values of a statement and their marks ($1, $2...), and how Show SQL writes each one (None: as its literal)
#[derive(Default)]
struct Params {
    values: Vec<TextValue>,
    shown: Vec<Option<String>>,
}

impl Params {
    /// The mark of a new value
    fn add(&mut self, value: &Option<String>) -> String {
        self.values.push(TextValue(value.clone()));
        self.shown.push(None);
        format!("${}", self.values.len())
    }

    /// The mark of bytes, sent as the text of a bytea ("\\x" and their hex)
    fn add_bytes(&mut self, bytes: &[u8]) -> String {
        let mark = self.add(&Some(bytea_text(bytes)));
        let shown = shown_bytes(bytes, |hex| format!("'\\x{hex}'::bytea"));
        self.shown[self.values.len() - 1] = Some(shown);
        mark
    }

    /// The mark of the new value of a cell: the bytes of a file, a text or NULL
    fn add_edit(&mut self, edit: &CellEdit) -> String {
        match &edit.bytes {
            Some(bytes) => self.add_bytes(bytes),
            None => self.add(&edit.value),
        }
    }
}

/// The condition that a cell of bytes is still the one the page read: NULL, or the size and the first bytes (all
/// the page has of it)
fn read_bytes_condition(name: &str, old: &CellEdit, params: &mut Params) -> DbResult<String> {
    if let Some(start) = &old.bytes_start {
        let first = start.first_bytes()?;
        let size = params.add(&Some(start.binary.to_string()));
        let count = params.add(&Some(first.len().to_string()));
        let bytes = params.add_bytes(&first);
        return Ok(format!(
            "(octet_length({name}) = {size} AND substring({name} from 1 for {count}) = {bytes})"
        ));
    }
    if old.value.is_none() {
        return Ok(format!("{name} IS NULL"));
    }
    Ok(format!(
        "{name}::text IS NOT DISTINCT FROM {}::text",
        params.add(&old.value)
    ))
}

/// The condition that a cell still has the value the page read
// WHY as texts: the page read the cell as its text, so the text tells whether another session changed it (a number
// written 12.50 or a json with its keys in another order is the same text it read). WHY "C": a collation of its own
// may take "a" for "A" (deterministic = false), a change missed
fn read_value_condition(
    column: &ColumnInfo,
    old: &CellEdit,
    params: &mut Params,
) -> DbResult<String> {
    let name = quote(&column.name);
    if column.kind == "binary" {
        return read_bytes_condition(&name, old, params);
    }
    let mark = params.add(&old.value);
    Ok(format!(
        "{name}::text COLLATE \"C\" IS NOT DISTINCT FROM {mark}::text"
    ))
}

/// A statement of a Save, and what its error says when it does not change exactly one row
pub(crate) struct SaveStatement {
    sql: String,
    values: Vec<TextValue>,
    /// How Show SQL writes each value (None: as its literal)
    shown: Vec<Option<String>>,
    /// Ex: "id = 7"
    row: String,
    gone: String,
    /// A changed row whose cells were compared: the statement that finds it by its key alone (the error can then say
    /// it is still there), its values and the error when it is
    changed: Option<(String, Vec<TextValue>, String)>,
}

/// The WHERE of a row found by its key
fn find_by_key(info: &TableInfo, key: &[Option<String>], params: &mut Params) -> String {
    let parts: Vec<String> = info
        .key
        .iter()
        .zip(key)
        .map(|(name, value)| format!("{} = {}", quote(name), params.add(value)))
        .collect();
    parts.join(" AND ")
}

fn check_key(info: &TableInfo, key: &[Option<String>], what: &str) -> DbResult<()> {
    if key.len() != info.key.len() || key.iter().any(Option::is_none) {
        return Err(format!("A {what} row has no key: nothing is saved."));
    }
    Ok(())
}

/// The mark of a new value as the column takes it. WHY only money: the server reads its text by lc_monetary, so 12.34 is
/// 1234 where the dot is the letter of thousands; a plain number goes in as a numeric
fn written_mark(info: &TableInfo, name: &str, mark: String) -> String {
    let is_money = info.columns.iter().any(|column| {
        column.name == name && column.base_type.as_ref().unwrap_or(&column.type_name) == "money"
    });
    if !is_money {
        return mark;
    }
    format!(
        "CASE WHEN {mark}::text ~ '^\\s*[-+]?[0-9]*[.]?[0-9]*\\s*$' THEN {mark}::text::numeric::money \
         ELSE {mark}::text::money END"
    )
}

/// The UPDATE of a changed row, and the names of the cells it compares with the values the page read
fn make_update(info: &TableInfo, change: &RowChange) -> DbResult<(String, Params, Vec<String>)> {
    check_key(info, &change.key, "changed")?;
    if change.values.is_empty() {
        return Err("A changed row has no changed cell: nothing is saved.".to_string());
    }
    for edit in &change.values {
        check_editable(info, edit, Keeper::Postgres)?;
    }
    let mut params = Params::default();
    let set_part: Vec<String> = change
        .values
        .iter()
        .map(|edit| {
            let mark = params.add_edit(edit);
            format!(
                "{} = {}",
                quote(&edit.column),
                written_mark(info, &edit.column, mark)
            )
        })
        .collect();
    let mut where_part = vec![find_by_key(info, &change.key, &mut params)];
    let mut compared = Vec::new();
    for old in &change.old {
        let is_changed = change.values.iter().any(|edit| edit.column == old.column);
        let column = info.columns.iter().find(|column| column.name == old.column);
        let Some(column) = column.filter(|_| is_changed) else {
            continue;
        };
        where_part.push(read_value_condition(column, old, &mut params)?);
        compared.push(old.column.clone());
    }
    let sql = format!(
        "UPDATE {} SET {} WHERE {}",
        table_name(info),
        set_part.join(", "),
        where_part.join(" AND ")
    );
    Ok((sql, params, compared))
}

/// "INSERT INTO "schema"."table" ("a", "b") VALUES ($1, $2)": the columns the person gave; the others take their
/// defaults
fn make_insert(info: &TableInfo, values: &[CellEdit]) -> DbResult<(String, Params)> {
    for edit in values {
        check_editable(info, edit, Keeper::Postgres)?;
    }
    // WHY DEFAULT VALUES: a new row the person gave no value keeps every default
    if values.is_empty() {
        return Ok((
            format!("INSERT INTO {} DEFAULT VALUES", table_name(info)),
            Params::default(),
        ));
    }
    let mut params = Params::default();
    let names: Vec<String> = values.iter().map(|edit| quote(&edit.column)).collect();
    let marks: Vec<String> = values
        .iter()
        .map(|edit| {
            let mark = params.add_edit(edit);
            written_mark(info, &edit.column, mark)
        })
        .collect();
    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        table_name(info),
        names.join(", "),
        marks.join(", ")
    );
    Ok((sql, params))
}

/// The DELETE of a row that still has the values the page read (old: empty, they are not compared)
fn make_delete(
    info: &TableInfo,
    key: &[Option<String>],
    old: &[CellEdit],
) -> DbResult<(String, Params)> {
    check_key(info, key, "deleted")?;
    let mut params = Params::default();
    let mut where_part = vec![find_by_key(info, key, &mut params)];
    for cell in old {
        let column = info
            .columns
            .iter()
            .find(|column| column.name == cell.column);
        if let Some(column) = column {
            where_part.push(read_value_condition(column, cell, &mut params)?);
        }
    }
    let sql = format!(
        "DELETE FROM {} WHERE {}",
        table_name(info),
        where_part.join(" AND ")
    );
    Ok((sql, params))
}

/// The SELECT of the whole value of a cell (CellRequest) and its values
pub(crate) fn cell_select(
    info: &TableInfo,
    cell: &CellRequest,
) -> DbResult<(String, Vec<TextValue>)> {
    let mut params = Params::default();
    let sql = cell_sql(info, cell, &table_name(info), quote, || {
        find_by_key(info, &cell.key, &mut params)
    })?;
    Ok((sql, params.values))
}

/// The statement that finds a row by its key alone
fn find_row(info: &TableInfo, key: &[Option<String>]) -> (String, Vec<TextValue>) {
    let mut params = Params::default();
    let key_part = find_by_key(info, key, &mut params);
    (
        format!(
            "SELECT 1 FROM {} WHERE {key_part} LIMIT 1",
            table_name(info)
        ),
        params.values,
    )
}

/// The statements of the edits, in the order they run: the changed rows, the deleted ones, the new ones
pub(crate) fn make_statements(
    info: &TableInfo,
    edits: &TableEdits,
) -> DbResult<Vec<SaveStatement>> {
    let mut statements = Vec::new();
    for change in &edits.updates {
        let (sql, params, compared) = make_update(info, change)?;
        let row = describe_row(info, &change.key);
        let changed = (!compared.is_empty()).then(|| {
            let (find_sql, key_values) = find_row(info, &change.key);
            (find_sql, key_values, changed_text(&compared, &row))
        });
        statements.push(SaveStatement {
            sql,
            values: params.values,
            shown: params.shown,
            gone: row_gone_text(&row),
            row,
            changed,
        });
    }
    for (place, key) in edits.deletes.iter().enumerate() {
        let old = edits.old_of_deleted(place);
        let (sql, params) = make_delete(info, key, old)?;
        let row = describe_row(info, key);
        let changed = (!old.is_empty()).then(|| {
            let (find_sql, key_values) = find_row(info, key);
            (find_sql, key_values, deleted_changed_text(&row))
        });
        statements.push(SaveStatement {
            sql,
            values: params.values,
            shown: params.shown,
            gone: row_gone_text(&row),
            row,
            changed,
        });
    }
    for values in &edits.inserts {
        let (sql, params) = make_insert(info, values)?;
        statements.push(SaveStatement {
            sql,
            values: params.values,
            shown: params.shown,
            row: String::new(),
            gone: NOT_ADDED_TEXT.to_string(),
            changed: None,
        });
    }
    Ok(statements)
}

/// What a Save of edits runs, as a text to read (save_sql of the driver): nothing runs
pub(crate) fn save_sql(info: &TableInfo, edits: &TableEdits) -> DbResult<String> {
    let texts: Vec<String> = make_statements(info, edits)?
        .iter()
        .map(|statement| {
            let literals: Vec<String> = statement
                .values
                .iter()
                .zip(&statement.shown)
                .map(|(value, shown)| match (&value.0, shown) {
                    (_, Some(shown)) => shown.clone(),
                    (None, None) => "NULL".to_string(),
                    (Some(text), None) => literal_of(text),
                })
                .collect();
            fill_marks(&statement.sql, '"', &literals)
        })
        .collect();
    let begin = vec![
        "BEGIN".to_string(),
        format!("SET LOCAL lock_timeout = '{LOCK_WAIT}'"),
    ];
    Ok(save_sql_text(&begin, &texts, ""))
}

/// A transaction of a Save or an import. WHY a limit of the wait: a row held by a transaction another session has
/// not ended would keep the Save waiting with no end (and the rows of a server have other people too).
async fn begin(client: &mut Client) -> DbResult<Transaction<'_>> {
    let transaction = client.transaction().await.map_err(describe)?;
    let limit = format!("SET LOCAL lock_timeout = '{LOCK_WAIT}'");
    transaction.batch_execute(&limit).await.map_err(describe)?;
    Ok(transaction)
}

fn describe_write(error: tokio_postgres::Error) -> String {
    if error.code() == Some(&SqlState::LOCK_NOT_AVAILABLE) {
        return LOCKED_TEXT.to_string();
    }
    describe(error)
}

/// The number of a transaction: what the server is asked by whether it was committed (doubt.rs)
pub(crate) type TransactionId = String;

/// Runs the statements of a Save in one transaction: all of them, or (an error, a row that is gone) none of them
pub(crate) async fn write_statements(
    client: &mut Client,
    statements: &[SaveStatement],
) -> Result<(), SaveError<TransactionId>> {
    let transaction = begin(client).await?;
    let written = write_all(&transaction, statements).await;
    finish_known(transaction, written).await
}

/// finish(), and a COMMIT without an answer is told from one the server refused
async fn finish_known<T>(
    transaction: Transaction<'_>,
    done: DbResult<T>,
) -> Result<T, SaveError<TransactionId>> {
    let value = match done {
        Ok(value) => value,
        Err(error) => {
            let _ = transaction.rollback().await;
            return Err(SaveError::Failed(error));
        }
    };
    let id: String = transaction
        .query_one("SELECT txid_current()::text", &[])
        .await
        .map_err(describe)?
        .get(0);
    match transaction.commit().await {
        Ok(()) => Ok(value),
        Err(error) if error.as_db_error().is_some() => Err(SaveError::Failed(describe(error))),
        Err(_) => Err(SaveError::NoAnswer(Some(id))),
    }
}

/// true: the transaction was committed; false: it was taken back. None: not known (it may still run on the server)
pub(crate) async fn was_committed(client: &Client, id: &str) -> Option<bool> {
    let status: Option<String> = client
        .query_one("SELECT txid_status($1::text::bigint)", &[&id])
        .await
        .ok()?
        .get(0);
    match status.as_deref() {
        Some("committed") => Some(true),
        Some("aborted") => Some(false),
        _ => None,
    }
}

/// Commits a transaction whose work went well; takes it back when it did not
pub(crate) async fn finish<T>(transaction: Transaction<'_>, done: DbResult<T>) -> DbResult<T> {
    match done {
        Ok(value) => {
            transaction.commit().await.map_err(describe)?;
            Ok(value)
        }
        Err(error) => {
            // WHY awaited (a dropped transaction would only send it): the connection goes back to the pool clean
            let _ = transaction.rollback().await;
            Err(error)
        }
    }
}

async fn write_all(transaction: &Transaction<'_>, statements: &[SaveStatement]) -> DbResult<()> {
    for statement in statements {
        let count = transaction
            .execute(statement.sql.as_str(), &params_of(&statement.values))
            .await
            .map_err(describe_write)?;
        match count {
            1 => continue,
            0 => return Err(why_not_written(transaction, statement).await),
            more => {
                return Err(format!(
                    "{more} rows have the key {}: nothing is saved.",
                    statement.row
                ))
            }
        }
    }
    Ok(())
}

/// The error of a statement that changed no row: the row is there (so another session changed a cell of it) or not
async fn why_not_written(transaction: &Transaction<'_>, statement: &SaveStatement) -> String {
    let Some((find_sql, key, changed_text)) = &statement.changed else {
        return statement.gone.clone();
    };
    let found = transaction
        .query_opt(find_sql.as_str(), &params_of(key))
        .await;
    match found {
        Ok(Some(_)) => changed_text.clone(),
        _ => statement.gone.clone(),
    }
}

/// The INSERT of a row of a file and the columns its values go into
struct ImportTarget {
    sql: String,
    /// The place of each value in a row of the file, is it binary
    places: Vec<(usize, bool)>,
    /// What its columns keep, and the place of their value
    rules: Vec<(usize, ColumnRule)>,
}

fn make_target(info: &TableInfo, import: &CsvImport) -> DbResult<ImportTarget> {
    let mut names: Vec<&String> = Vec::new();
    let mut places = Vec::new();
    let mut rules = Vec::new();
    for (place, column) in import.columns.iter().enumerate() {
        let Some(name) = column else {
            continue;
        };
        let Some(found) = info.columns.iter().find(|item| &item.name == name) else {
            return Err(format!("There is no column \"{name}\" in {}.", info.table));
        };
        if names.contains(&name) {
            return Err(format!(
                "Two values of the file go into the column \"{name}\"."
            ));
        }
        names.push(name);
        places.push((place, found.kind == "binary"));
        rules.extend(ColumnRule::of(found, Keeper::Postgres).map(|rule| (place, rule)));
    }
    if names.is_empty() {
        return Err(
            "Choose the column of the table at least one value of the file goes into.".to_string(),
        );
    }
    let quoted: Vec<String> = names.iter().map(|name| quote(name)).collect();
    let marks: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(place, name)| written_mark(info, name, format!("${}", place + 1)))
        .collect();
    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        table_name(info),
        quoted.join(", "),
        marks.join(", ")
    );
    Ok(ImportTarget { sql, places, rules })
}

/// The text of bytes as bytea reads it: \x and their hex
pub(crate) fn bytea_text(bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("\\x{hex}")
}

/// The values of a row as the statement sends them: a binary value from its 0x hex (another text: its own bytes)
/// The bytes of a text written for a bytea: the hex after 0x (an export of the app) or \\x (how psql writes them), else its letters
pub(crate) fn written_bytes(text: &str) -> Vec<u8> {
    let hex = text.strip_prefix("\\x").map(|digits| format!("0x{digits}"));
    hex.as_deref()
        .and_then(hex_bytes)
        .or_else(|| hex_bytes(text))
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

fn row_values(
    places: &[(usize, bool)],
    field_count: usize,
    record: CsvRecord,
) -> DbResult<Vec<TextValue>> {
    if record.values.len() != field_count {
        return Err(format!(
            "Line {}: it has {} values, the first row has {}.",
            record.line,
            record.values.len(),
            field_count
        ));
    }
    let mut values = record.values;
    Ok(places
        .iter()
        .map(|(place, is_binary)| match values[*place].take() {
            Some(text) if *is_binary => TextValue(Some(bytea_text(&written_bytes(&text)))),
            text => TextValue(text),
        })
        .collect())
}

/// Writes the rows of the file in one transaction; returns their count (an error names the line of the file, and no
/// row stays written)
pub(crate) async fn import_rows(
    client: &mut Client,
    info: &TableInfo,
    import: &CsvImport,
    input: &mut (dyn BufRead + Send),
) -> Result<u64, SaveError<TransactionId>> {
    if info.kind != "table" {
        return Err(SaveError::Failed(format!(
            "{} is a view: rows are imported into a table.",
            info.table
        )));
    }
    let target = make_target(info, import)?;
    let mut reader = CsvReader::new(
        input,
        import.options.delimiter_byte()?,
        import.options.has_header,
    );
    if import.options.has_header {
        reader.next_record()?;
    }
    let transaction = begin(client).await?;
    let written = write_rows(&transaction, &target, import, &mut reader).await;
    finish_known(transaction, written).await
}

async fn write_rows(
    transaction: &Transaction<'_>,
    target: &ImportTarget,
    import: &CsvImport,
    reader: &mut CsvReader<'_>,
) -> DbResult<u64> {
    let statement = transaction.prepare(&target.sql).await.map_err(describe)?;
    let mut count: u64 = 0;
    while let Some(record) = reader.next_record()? {
        let line = record.line;
        if record.values.len() == import.columns.len() {
            check_record(&target.rules, &record)?;
        }
        let values = row_values(&target.places, import.columns.len(), record)?;
        let written = transaction
            .execute(&statement, &params_of(&values))
            .await
            .map_err(|error| format!("Line {line}: {}", describe_write(error)))?;
        // WHY checked: a trigger or a rule leaves a row out without an error
        if written != 1 {
            return Err(not_taken_text(line));
        }
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColumnInfo;

    fn column(name: &str, kind: &str, is_key: bool) -> ColumnInfo {
        ColumnInfo {
            name: name.to_string(),
            kind: kind.to_string(),
            type_name: String::new(),
            base_type: None,
            is_key,
            is_nullable: true,
            default_value: None,
            is_auto: false,
            is_generated: false,
            choices: Vec::new(),
        }
    }

    fn info() -> TableInfo {
        TableInfo {
            database: "shop".to_string(),
            table: "items".to_string(),
            kind: "table".to_string(),
            columns: vec![
                column("order_id", "number", true),
                column("product_id", "number", true),
                column("note", "text", false),
                column("photo", "binary", false),
            ],
            key: vec!["order_id".to_string(), "product_id".to_string()],
            can_edit: true,
            read_only_reason: String::new(),
            engine: String::new(),
            is_transactional: true,
            kept_by_triggers: Vec::new(),
            foreign_keys: Vec::new(),
            referenced_by: Vec::new(),
        }
    }

    fn edit(column: &str, value: Option<&str>) -> CellEdit {
        CellEdit {
            column: column.to_string(),
            value: value.map(str::to_string),
            ..Default::default()
        }
    }

    fn texts(values: &[TextValue]) -> Vec<Option<String>> {
        values.iter().map(|value| value.0.clone()).collect()
    }

    #[test]
    fn a_save_finds_each_row_by_its_key_and_compares_the_texts_it_read() {
        let change = RowChange {
            key: vec![Some("1".to_string()), Some("4".to_string())],
            values: vec![edit("note", Some("it's new"))],
            old: vec![edit("note", None), edit("order_id", Some("1"))],
        };
        let (sql, params, compared) = make_update(&info(), &change).unwrap();
        assert_eq!(
            sql,
            "UPDATE \"shop\".\"items\" SET \"note\" = $1 WHERE \"order_id\" = $2 AND \"product_id\" = $3 \
             AND \"note\"::text COLLATE \"C\" IS NOT DISTINCT FROM $4::text"
        );
        assert_eq!(
            texts(&params.values),
            vec![
                Some("it's new".to_string()),
                Some("1".to_string()),
                Some("4".to_string()),
                None
            ]
        );
        assert_eq!(compared, vec!["note".to_string()]);

        let edits = TableEdits {
            updates: Vec::new(),
            inserts: vec![Vec::new(), vec![edit("note", Some("a"))]],
            deletes: vec![vec![Some("2".to_string()), Some("5".to_string())]],
            ..TableEdits::default()
        };
        let statements = make_statements(&info(), &edits).unwrap();
        let sqls: Vec<&str> = statements.iter().map(|item| item.sql.as_str()).collect();
        assert_eq!(
            sqls,
            vec![
                "DELETE FROM \"shop\".\"items\" WHERE \"order_id\" = $1 AND \"product_id\" = $2",
                "INSERT INTO \"shop\".\"items\" DEFAULT VALUES",
                "INSERT INTO \"shop\".\"items\" (\"note\") VALUES ($1)",
            ]
        );

        let no_key = RowChange {
            key: vec![Some("1".to_string()), None],
            values: vec![edit("note", Some("x"))],
            old: Vec::new(),
        };
        assert!(make_update(&info(), &no_key).is_err());
        let bytes = RowChange {
            key: vec![Some("1".to_string()), Some("4".to_string())],
            values: vec![edit("photo", Some("x"))],
            old: Vec::new(),
        };
        assert!(make_update(&info(), &bytes).is_err());
    }

    #[test]
    fn a_binary_value_of_a_file_goes_in_as_the_hex_of_bytea() {
        let record = CsvRecord {
            line: 3,
            values: vec![Some("0x0aFF".to_string()), Some("ab".to_string()), None],
        };
        let values = row_values(&[(0, true), (1, true), (2, false)], 3, record).unwrap();
        assert_eq!(
            texts(&values),
            vec![
                Some("\\x0aff".to_string()),
                Some("\\x6162".to_string()),
                None
            ]
        );
        let short = CsvRecord {
            line: 7,
            values: vec![Some("1".to_string())],
        };
        assert_eq!(
            row_values(&[(0, false)], 2, short).err().unwrap(),
            "Line 7: it has 1 values, the first row has 2."
        );
    }
}
