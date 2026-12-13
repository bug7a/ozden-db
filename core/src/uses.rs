// Bismillah
//
// uses.rs - Ozden DB v0.4
// WHAT NAMES A COLUMN OR A TABLE IN A TEXT OF ITS OWN, so a new name or a drop breaks it without a word: a view and a
// trigger of MySQL, the function of a trigger of PostgreSQL (of any table: a trigger of "orders" writes into "log"). The
// view fails, or shows another column that gets the name later, and no row can be added to a table whose trigger fails.
// Such a change is refused here (a view of PostgreSQL or SQLite: the new name goes into it, or the drop is refused, by the
// server itself; a trigger of SQLite: most of them, so it is tried and taken back).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::mysql_dump::read_made;
use crate::sqlite;
use crate::sqlite_names::QuotedNames;
use crate::{DbResult, SchemaChange};
use mysql_async::prelude::Queryable;
use mysql_async::Conn;
use rusqlite::Connection;
use std::collections::BTreeMap;
use tokio_postgres::Client;

/// What a change takes from the texts that name it
#[derive(Clone, Copy, PartialEq)]
enum Lost<'a> {
    /// The table gets another name
    Table,
    /// A column gets another name
    Name(&'a str),
    /// A column goes, so an INSERT that names no column has a value too many
    Column(&'a str),
    /// A column comes, so an INSERT that names no column has a value too few (MySQL, SQLite)
    Count,
}

impl<'a> Lost<'a> {
    /// None: nothing that a text may name is another one
    fn of(table: &str, change: &'a SchemaChange) -> Option<Self> {
        match change {
            SchemaChange::DropColumn { name } => Some(Self::Column(name)),
            SchemaChange::ChangeColumn { name, column } if column.name != *name => {
                Some(Self::Name(name))
            }
            SchemaChange::RenameTable { new_name } if new_name != table => Some(Self::Table),
            SchemaChange::AddColumn { .. } => Some(Self::Count),
            _ => None,
        }
    }

    fn column(&self) -> Option<&'a str> {
        match self {
            Self::Name(column) | Self::Column(column) => Some(column),
            Self::Table | Self::Count => None,
        }
    }
}

fn refuse_used(users: Vec<String>, table: &str, lost: Lost<'_>) -> DbResult<()> {
    if users.is_empty() {
        return Ok(());
    }
    let is_one = users.len() == 1;
    let users = users.join(", ");
    let why = match lost.column() {
        None if lost == Lost::Count => format!(
            "The table \"{table}\" can not get one more column: {users} {} whole rows into it (an INSERT that names \
             no column), so it would fail after this change.",
            if is_one { "writes" } else { "write" }
        ),
        column => format!(
            "The {} is used by its name: {users} {} it, and the server does not change it there, so it would fail after \
             this change.",
            column.map_or(format!("table \"{table}\""), |name| format!("column \"{name}\"")),
            if is_one { "names" } else { "name" }
        ),
    };
    Err(format!(
        "{why} Make both changes in an SQL tab, or drop it first and make it again after."
    ))
}

// *** MYSQL

/// Err: a view or a trigger names what the change takes away
pub(crate) async fn check_mysql(
    conn: &mut Conn,
    database: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let Some(lost) = Lost::of(table, change) else {
        return Ok(());
    };
    let views: Vec<(String, String, Option<String>)> = conn
        .query(
            "SELECT TABLE_SCHEMA, TABLE_NAME, VIEW_DEFINITION FROM information_schema.VIEWS \
             WHERE TABLE_SCHEMA NOT IN ('sys', 'mysql', 'information_schema', 'performance_schema')",
        )
        .await
        .map_err(crate::mysql::describe)?;
    let triggers: Vec<(String, String, String, String)> = conn
        .query(
            "SELECT TRIGGER_SCHEMA, TRIGGER_NAME, EVENT_OBJECT_TABLE, ACTION_STATEMENT FROM information_schema.TRIGGERS \
             WHERE TRIGGER_SCHEMA NOT IN ('sys', 'mysql', 'information_schema', 'performance_schema')",
        )
        .await
        .map_err(crate::mysql::describe)?;
    let quote = crate::mysql::quote;
    let mut users = Vec::new();
    for (view_database, name, definition) in views {
        let definition = definition.unwrap_or_default();
        if lost != Lost::Count && view_reads(&definition, database, table, lost.column()) {
            users.push(format!(
                "the view {}.{}",
                quote(&view_database),
                quote(&name)
            ));
        }
    }
    let (schema, shown_table) = (database.to_lowercase(), table);
    let table = table.to_lowercase();
    let column = lost.column().map(str::to_lowercase);
    for (of_schema, name, of_table, shown) in triggers {
        let shown = shown.to_lowercase();
        let is_column_named = column.as_ref().is_some_and(|name| may_name(&shown, name));
        if !is_column_named && !may_name(&shown, &table) {
            continue;
        }
        let made = format!("SHOW CREATE TRIGGER {}.{}", quote(&of_schema), quote(&name));
        let made = read_made(conn, &made, 2).await?.unwrap_or(shown);
        let is_near = of_schema.to_lowercase() == schema;
        let target = Target {
            schema: &schema,
            table: &table,
            column: column.as_deref(),
            lost,
            is_own: is_near && of_table.to_lowercase() == table,
            is_near,
        };
        if target.is_named_in(body_of(&parts_of(&made, Language::MySql))) {
            users.push(format!(
                "the trigger {}.{} of {}",
                quote(&of_schema),
                quote(&name),
                quote(&of_table)
            ));
        }
    }
    refuse_used(users, shown_table, lost)
}

/// May this be the text of a trigger that names it? shown: the text of information_schema. WHY only a first look: a quote
/// written twice stands there once ('it''s' is 'it's'), so what comes after it can not be read, and a letter of 4 bytes
/// is a "?"
fn may_name(shown: &str, name: &str) -> bool {
    let is_changed =
        |letter: char| matches!(letter, '\'' | '"' | '`' | '\\') || letter.len_utf8() == 4;
    let longest = name.split(is_changed).max_by_key(|piece| piece.len());
    shown.contains(longest.unwrap_or_default())
}

/// What a trigger does, without "CREATE TRIGGER ... ON `orders` FOR EACH ROW": its own table is named there
fn body_of(parts: &[Part]) -> &[Part] {
    let is_start = |place: &usize| {
        ["for", "each", "row"]
            .iter()
            .enumerate()
            .all(|(next, word)| name_at(parts, place + next) == Some(*word))
    };
    let start = (0..parts.len()).find(is_start);
    &parts[start.map_or(0, |place| place + 3)..]
}

/// The definition as MySQL keeps it, every name in its quotes: "select `t`.`code` AS `c` from `shop`.`tracks` `t`", or
/// "select `shop`.`tracks`.`code` AS `code` from `shop`.`tracks`" without an alias. column None: is the table read
fn view_reads(definition: &str, database: &str, table: &str, column: Option<&str>) -> bool {
    let quote = crate::mysql::quote;
    let text = definition.to_lowercase();
    let table = format!("{}.{}", quote(database), quote(table)).to_lowercase();
    let Some(column) = column else {
        return text.contains(&table);
    };
    let column = format!(".{}", quote(column)).to_lowercase();
    text.match_indices(&table).any(|(place, _)| {
        let after = &text[place + table.len()..];
        // (its alias is the next name in quotes: "`shop`.`tracks` `t`")
        match after.strip_prefix(' ').filter(|rest| rest.starts_with('`')) {
            Some(rest) => {
                let alias = &rest[..quoted_size(rest, '`', false)];
                text.contains(&format!("{alias}{column}"))
            }
            None => after.starts_with(&column),
        }
    })
}

// *** POSTGRESQL

/// Err: the function of a trigger names what the change takes away. oids: the table and its partitions (a trigger of
/// one of them has the same columns)
pub(crate) async fn check_postgres(
    client: &Client,
    oids: &[u32],
    schema: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    // (a new column breaks nothing: an INSERT with a value less than the columns is right in PostgreSQL)
    let lost = Lost::of(table, change).filter(|lost| *lost != Lost::Count);
    let Some(lost) = lost else {
        return Ok(());
    };
    // WHY public: a function that writes "log" finds the one there, whatever its own schema
    let rows = client
        .query(
            "SELECT DISTINCT t.tgname::text, p.proname::text, p.prosrc, t.tgrelid = ANY($1), \
                    $2::name IN (of_table.nspname, of_function.nspname, 'public'::name) \
             FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace of_table ON of_table.oid = c.relnamespace \
             JOIN pg_proc p ON p.oid = t.tgfoid JOIN pg_namespace of_function ON of_function.oid = p.pronamespace \
             WHERE NOT t.tgisinternal ORDER BY 1, 2",
            &[&oids, &schema],
        )
        .await
        .map_err(crate::postgres::describe)?;
    let quote = crate::postgres::quote;
    let mut users: Vec<String> = Vec::new();
    for row in &rows {
        let (trigger, function, source): (String, String, String) =
            (row.get(0), row.get(1), row.get(2));
        let target = Target {
            schema,
            table,
            column: lost.column(),
            lost,
            is_own: row.get(3),
            is_near: row.get(4),
        };
        let user = format!(
            "the function {} of the trigger {}",
            quote(&function),
            quote(&trigger)
        );
        if target.is_named_in(&parts_of(&source, Language::Postgres)) && !users.contains(&user) {
            users.push(user);
        }
    }
    refuse_used(users, table, lost)
}

// *** SQLITE

/// The writes a trigger stops: (its table, what can not be done with a row of it) -> the error
pub(crate) type Stopped = BTreeMap<(String, &'static str), String>;

/// WHY the statements are only made: SQLite makes the program of the triggers with the statement that runs them, so it
/// tells there what they name that is gone. Its ALTER TABLE gives a new name to the triggers and refuses most drops, but
/// it does not look at the columns of an INSERT in a trigger
pub(crate) fn stopped_by_triggers(conn: &Connection, database: &str) -> DbResult<Stopped> {
    let names = QuotedNames::of(conn);
    let mut stopped = Stopped::new();
    let list = format!(
        "SELECT DISTINCT tbl_name FROM {}.sqlite_schema WHERE type = 'trigger'",
        sqlite::quote(database)
    );
    for table in read_names(conn, &list, [])? {
        let target = format!("{}.{}", sqlite::quote(database), sqlite::quote(&table));
        // (hidden: a generated column, which no one writes)
        let columns = "SELECT name FROM pragma_table_xinfo(?1, ?2) WHERE hidden = 0";
        let sets: Vec<String> = read_names(conn, columns, [&table, database])?
            .iter()
            .map(|name| format!("{0} = {0}", sqlite::quote(name)))
            .collect();
        for (act, sql) in [
            ("added", format!("INSERT INTO {target} DEFAULT VALUES")),
            (
                "changed",
                format!("UPDATE {target} SET {}", sets.join(", ")),
            ),
            ("deleted", format!("DELETE FROM {target}")),
        ] {
            if let Err(error) = names.prepare(&sql) {
                stopped.insert((table.clone(), act), sqlite::describe(error));
            }
        }
    }
    Ok(stopped)
}

fn read_names(
    conn: &Connection,
    sql: &str,
    values: impl rusqlite::Params,
) -> DbResult<Vec<String>> {
    let read = || -> rusqlite::Result<Vec<String>> {
        conn.prepare(sql)?
            .query_map(values, |row| row.get(0))?
            .collect()
    };
    read().map_err(sqlite::describe)
}

/// Err: a trigger that worked before the change stops a write now (the change is taken back then)
pub(crate) fn check_sqlite(
    before: &Stopped,
    after: &Stopped,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let name_before = |name: &String| match change {
        SchemaChange::RenameTable { new_name } if new_name == name => table.to_string(),
        _ => name.clone(),
    };
    let broken = after
        .iter()
        .find(|((name, act), _)| !before.contains_key(&(name_before(name), *act)));
    match broken {
        None => Ok(()),
        Some(((name, act), error)) => Err(format!(
            "A trigger of the table \"{name}\" would fail after this change, and no row of it could be {act}: {error}. \
             Make both changes in an SQL tab, or drop the trigger first and make it again after."
        )),
    }
}

// *** THE TEXT OF A TRIGGER

#[derive(Clone, Copy, PartialEq)]
enum Language {
    MySql,
    Postgres,
}

/// What a text is read as: a name or a word (in small letters, as the server compares it), or another sign
#[derive(Debug, PartialEq)]
enum Part {
    Name(String),
    Sign(char),
}

/// What a change takes away, looked for in the text of a trigger
struct Target<'a> {
    schema: &'a str,
    table: &'a str,
    /// As the language compares it (None: of no column)
    column: Option<&'a str>,
    lost: Lost<'a>,
    /// The trigger is of this table: NEW and OLD are its rows
    is_own: bool,
    /// A table named without its schema may be this one
    is_near: bool,
}

/// The words that begin the rows of an INSERT with no list of columns
const ROW_WORDS: &[&str] = &["values", "value", "select", "with", "table"];
const ROW_NAMES: &[&str] = &["new", "old"];

impl Target<'_> {
    fn is_named_in(&self, parts: &[Part]) -> bool {
        let tables: Vec<usize> = (0..parts.len())
            .filter(|place| self.is_table(parts, *place))
            .collect();
        if self.lost == Lost::Table {
            return !tables.is_empty();
        }
        let is_column_named = (0..parts.len()).any(|place| {
            self.column.is_some()
                && name_at(parts, place) == self.column
                && match qualifier(parts, place) {
                    Some(row) if ROW_NAMES.contains(&row) => self.is_own,
                    _ => !tables.is_empty(),
                }
        });
        let has_other_count = matches!(self.lost, Lost::Column(_) | Lost::Count);
        is_column_named
            || (has_other_count && tables.iter().any(|place| is_whole_insert(parts, *place)))
    }

    fn is_table(&self, parts: &[Part], place: usize) -> bool {
        name_at(parts, place) == Some(self.table)
            && match qualifier(parts, place) {
                Some(schema) => schema == self.schema,
                None => self.is_near,
            }
    }
}

fn name_at(parts: &[Part], place: usize) -> Option<&str> {
    match parts.get(place) {
        Some(Part::Name(name)) => Some(name),
        _ => None,
    }
}

/// "shop" of shop.orders
fn qualifier(parts: &[Part], place: usize) -> Option<&str> {
    (place > 1 && parts[place - 1] == Part::Sign('.')).then(|| name_at(parts, place - 2))?
}

/// INSERT INTO log VALUES (...), with no list of the columns: every column of the table has its value there, so it fails
/// when one of them is dropped. place: of the name of the table
fn is_whole_insert(parts: &[Part], place: usize) -> bool {
    let first = match qualifier(parts, place) {
        Some(_) => place - 2,
        None => place,
    };
    let is_written = first > 0 && name_at(parts, first - 1) == Some("into");
    let next = match parts.get(place + 1) {
        Some(Part::Sign('(')) => place + 2,
        _ => place + 1,
    };
    is_written && name_at(parts, next).is_some_and(|word| ROW_WORDS.contains(&word))
}

/// The names and the signs of a text; comments are left out, and the texts in it too. WHY not the texts of a function of
/// PostgreSQL with an EXECUTE: it runs them as statements
fn parts_of(text: &str, language: Language) -> Vec<Part> {
    let reads_texts = language == Language::Postgres && text.to_lowercase().contains("execute");
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let size = if is_comment(rest, language) {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else if letter == '\'' && !reads_texts {
            quoted_size(rest, letter, language == Language::MySql)
        } else if letter == '`' || letter == '"' {
            let size = quoted_size(rest, letter, false);
            let doubled = letter.to_string().repeat(2);
            let inner = &rest[1..size];
            let name = inner
                .strip_suffix(letter)
                .unwrap_or(inner)
                .replace(&doubled, &letter.to_string());
            parts.push(Part::Name(match language {
                Language::MySql => name.to_lowercase(),
                Language::Postgres => name,
            }));
            size
        } else if is_of_word(letter) {
            let size = rest
                .find(|letter| !is_of_word(letter))
                .unwrap_or(rest.len());
            parts.push(Part::Name(rest[..size].to_lowercase()));
            size
        } else {
            if !letter.is_whitespace() {
                parts.push(Part::Sign(letter));
            }
            letter.len_utf8()
        };
        rest = &rest[size..];
    }
    parts
}

fn is_comment(rest: &str, language: Language) -> bool {
    rest.starts_with("--") || (language == Language::MySql && rest.starts_with('#'))
}

/// The size of a text or a name in quotes at the start of rest (a quote in it is written twice, or after a backslash)
fn quoted_size(rest: &str, quote: char, has_escapes: bool) -> usize {
    let mut letters = rest.char_indices().skip(1).peekable();
    while let Some((place, letter)) = letters.next() {
        if has_escapes && letter == '\\' {
            letters.next();
        } else if letter == quote && letters.next_if(|(_, next)| *next == quote).is_none() {
            return place + quote.len_utf8();
        }
    }
    rest.len()
}

fn is_of_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || letter == '$'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_column_of_the_table_is_found() {
        let alias =
            "select `t`.`Code` AS `c`,1 AS `free`,`a`.`name` AS `name` from (`shop`.`tracks` `t` \
                     join `shop`.`artists` `a` on((`a`.`id` = `t`.`artist`)))";
        assert!(view_reads(alias, "shop", "Tracks", Some("code")));
        assert!(view_reads(alias, "shop", "tracks", Some("artist")));
        assert!(view_reads(alias, "shop", "artists", Some("name")));
        assert!(view_reads(alias, "shop", "artists", None));
        assert!(!view_reads(alias, "shop", "tracks", Some("name")));
        assert!(!view_reads(alias, "shop", "tracks", Some("free")));
        assert!(!view_reads(alias, "other", "tracks", Some("code")));
        assert!(!view_reads(alias, "shop", "track", None));
        let plain = "select `shop`.`tracks`.`code` AS `c` from `shop`.`tracks`";
        assert!(view_reads(plain, "shop", "tracks", Some("code")));
        assert!(!view_reads(plain, "shop", "tracks", Some("c")));
    }

    /// Does a trigger of clients name this column (None: the table)
    fn is_named(statement: &str, language: Language, table: &str, column: Option<&str>) -> bool {
        let target = Target {
            schema: "shop",
            table,
            column,
            lost: column.map_or(Lost::Table, Lost::Column),
            is_own: table == "clients",
            is_near: true,
        };
        target.is_named_in(&parts_of(statement, language))
    }

    #[test]
    fn a_name_with_a_quote_in_it_is_read_whole() {
        let made =
            "CREATE DEFINER=`root`@`%` TRIGGER `t` AFTER INSERT ON `cli``ents` FOR EACH ROW \
                    SET @a = 'it''s', @b = NEW.`na``me```";
        let parts = parts_of(made, Language::MySql);
        let names: Vec<&str> = (0..parts.len())
            .filter_map(|at| name_at(&parts, at))
            .collect();
        assert!(
            names.contains(&"cli`ents") && names.contains(&"na`me`"),
            "{names:?}"
        );
        let body = body_of(&parts);
        assert_eq!(body[0], Part::Name("set".to_string()));
        assert!(!body.contains(&Part::Name("cli`ents".to_string())));
        // (as information_schema gives it)
        assert!(may_name("set @a = 'it's', @b = new.`na`me`", "na`me`"));
        assert!(!may_name("set @a = 'it's', @b = new.`na`me`", "size"));
        let view = "select `a``s`.`co``de` AS `x` from `shop`.`tra``cks` `a``s`";
        assert!(view_reads(view, "shop", "tra`cks", Some("co`de")));
        assert!(!view_reads(view, "shop", "tra`cks", Some("de")));
    }

    #[test]
    fn a_trigger_names_the_column_of_its_own_table_or_of_the_one_it_writes() {
        let trigger = "BEGIN -- price of the clients\n INSERT INTO `Log` (customer, `note`) \
                       VALUES (NEW . `Name`, 'the it''s price \\' code'); SET NEW.size = old.renew_size; END";
        for (table, column, is_read) in [
            ("clients", "name", true),
            ("clients", "size", true),
            ("clients", "renew", false),
            ("clients", "customer", false),
            ("clients", "price", false),
            ("log", "note", true),
            ("log", "customer", true),
            ("log", "name", false),
            ("log", "code", false),
            ("other", "note", false),
        ] {
            let found = is_named(trigger, Language::MySql, table, Some(column));
            assert_eq!(found, is_read, "{table}.{column}");
        }
        assert!(is_named(trigger, Language::MySql, "log", None));
        assert!(!is_named(trigger, Language::MySql, "other", None));

        // With no list of the columns each one has its value, also the one that is not named
        for (insert, is_whole) in [
            ("INSERT INTO log VALUES (NEW.id)", true),
            ("insert into shop.log (SELECT id FROM other)", true),
            ("INSERT INTO log (id) VALUES (NEW.id)", false),
            ("INSERT INTO log SET id = NEW.id", false),
            ("INSERT INTO there.log VALUES (NEW.id)", false),
            ("INSERT INTO log (SELECT 'it''s', NEW.id)", true),
            ("UPDATE log SET id = NEW.id", false),
        ] {
            let found = is_named(insert, Language::MySql, "log", Some("note"));
            assert_eq!(found, is_whole, "{insert}");
        }
    }

    #[test]
    fn a_function_of_postgresql_is_read_with_its_statements_in_texts() {
        let plain =
            "BEGIN INSERT INTO shop.log (\"Note\", NAME) VALUES ('size', NEW.id); RETURN NEW; END";
        let by_text = "BEGIN EXECUTE 'INSERT INTO log (name) VALUES ($1)' USING NEW.id; END";
        for (source, column, is_read) in [
            (plain, "Note", true),
            (plain, "note", false),
            (plain, "name", true),
            (plain, "size", false),
            (by_text, "name", true),
        ] {
            let found = is_named(source, Language::Postgres, "log", Some(column));
            assert_eq!(found, is_read, "{column} in {source}");
        }
    }
}
