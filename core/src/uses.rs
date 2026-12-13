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

use crate::mysql::{describe, free_wait, is_lock_wait, limit_wait, quote, LOCKED_TEXT};
use crate::mysql_dump::try_made;
use crate::sqlite;
use crate::sqlite_names::QuotedNames;
use crate::trigger_text::{body_of, parts_of, quoted_size, Language, Lost, Target, Use};
use crate::{DbResult, SchemaChange};
use mysql_async::prelude::Queryable;
use mysql_async::Conn;
use rusqlite::Connection;
use std::collections::BTreeMap;
use tokio_postgres::Client;

/// None: nothing that a text may name is another one
fn lost_by<'a>(table: &str, change: &'a SchemaChange) -> Option<Lost<'a>> {
    match change {
        SchemaChange::DropColumn { name } => Some(Lost::Column(name)),
        SchemaChange::ChangeColumn { name, column } if column.name != *name => {
            Some(Lost::Name(name))
        }
        SchemaChange::RenameTable { new_name } if new_name != table => Some(Lost::Table),
        SchemaChange::DropTable => Some(Lost::Dropped),
        SchemaChange::AddColumn { .. } => Some(Lost::Count),
        _ => None,
    }
}

/// users: the views and the triggers that use what is lost, by the words the error has for each
fn refuse_used(users: Vec<(String, Use)>, table: &str, lost: Lost<'_>) -> DbResult<()> {
    if users.is_empty() {
        return Ok(());
    }
    let is_one = users.len() == 1;
    let is_whole = users.iter().all(|(_, used)| *used == Use::WholeRows);
    let names: Vec<String> = users.into_iter().map(|(user, _)| user).collect();
    let names = names.join(", ");
    let verb = |word: &str| format!("{names} {word}{}", if is_one { "s" } else { "" });
    let what = lost.column().map_or(format!("table \"{table}\""), |name| {
        format!("column \"{name}\"")
    });
    if lost == Lost::Dropped {
        return Err(format!(
            "The {what} can not be dropped: {} it, so every write that runs {} would fail after this change. Change or \
             drop the trigger first.",
            verb("name"),
            if is_one { "it" } else { "them" }
        ));
    }
    let why = if is_whole {
        format!(
            "The {what} can not {}: {} the rows of \"{table}\" whole (an INSERT that names no column, a SELECT *), so it \
             would fail after this change, or write values into other columns.",
            match lost {
                Lost::Count => "get one more column",
                Lost::Name(_) => "get another name",
                _ => "be dropped",
            },
            verb("take")
        )
    } else {
        format!(
            "The {what} is used by its name: {} it, and the server does not change it there, so it would fail after this \
             change.",
            verb("name")
        )
    };
    Err(format!(
        "{why} Make both changes in an SQL tab, or drop it first and make it again after."
    ))
}

// *** MYSQL

/// Err: a view or a trigger uses what the change takes away
pub(crate) async fn check_mysql(
    conn: &mut Conn,
    database: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let Some(lost) = lost_by(table, change) else {
        return Ok(());
    };
    let mut users = views_that_use(conn, database, table, lost).await?;
    users.extend(triggers_that_use(conn, database, table, lost).await?);
    refuse_used(users, table, lost)
}

/// WHY not for a drop of the table: its view fails, and nothing that is written does
async fn views_that_use(
    conn: &mut Conn,
    database: &str,
    table: &str,
    lost: Lost<'_>,
) -> DbResult<Vec<(String, Use)>> {
    if matches!(lost, Lost::Count | Lost::Dropped) {
        return Ok(Vec::new());
    }
    let views: Vec<(String, String, Option<String>)> = conn
        .query(
            "SELECT TABLE_SCHEMA, TABLE_NAME, VIEW_DEFINITION FROM information_schema.VIEWS \
             WHERE TABLE_SCHEMA NOT IN ('sys', 'mysql', 'information_schema', 'performance_schema')",
        )
        .await
        .map_err(describe)?;
    let users = views.into_iter().filter(|(_, _, definition)| {
        view_reads(
            definition.as_deref().unwrap_or_default(),
            database,
            table,
            lost.column(),
        )
    });
    Ok(users
        .map(|(of_schema, name, _)| {
            let user = format!("the view {}.{}", quote(&of_schema), quote(&name));
            (user, Use::Named)
        })
        .collect())
}

async fn triggers_that_use(
    conn: &mut Conn,
    database: &str,
    table: &str,
    lost: Lost<'_>,
) -> DbResult<Vec<(String, Use)>> {
    let triggers: Vec<(String, String, String, String)> = conn
        .query(
            "SELECT TRIGGER_SCHEMA, TRIGGER_NAME, EVENT_OBJECT_TABLE, ACTION_STATEMENT FROM information_schema.TRIGGERS \
             WHERE TRIGGER_SCHEMA NOT IN ('sys', 'mysql', 'information_schema', 'performance_schema')",
        )
        .await
        .map_err(describe)?;
    let schema = database.to_lowercase();
    let table = table.to_lowercase();
    let column = lost.column().map(str::to_lowercase).unwrap_or_default();
    let lost = match lost {
        Lost::Name(_) => Lost::Name(&column),
        Lost::Column(_) => Lost::Column(&column),
        other => other,
    };
    let tables = [(schema.clone(), table.clone())];
    let keeps_stars = matches!(lost, Lost::Name(_)) && keeps_columns_of_a_star(conn);
    let mut users = Vec::new();
    for (of_schema, name, of_table, shown) in triggers {
        let near = of_schema.to_lowercase();
        let is_own = near == schema && of_table.to_lowercase() == table;
        // (the triggers of a dropped table go with it)
        if is_own && lost == Lost::Dropped {
            continue;
        }
        // WHY not every trigger: the server gives the text of one only when its table is free
        let shown = shown.to_lowercase();
        if !is_own && !may_name(&shown, &table) {
            continue;
        }
        let shown_name = format!("{}.{}", quote(&of_schema), quote(&name));
        let made = read_trigger(conn, &shown_name).await?.unwrap_or(shown);
        let target = Target {
            tables: &tables,
            near: &[&near],
            lost,
            is_own,
            row_tables: &[],
            column_place: None,
            language: Language::MySql,
        };
        let parts = parts_of(&made, Language::MySql);
        let body = body_of(&parts, Language::MySql);
        let is_kept = || keeps_stars && !is_own && target.reads_every_column(body);
        let used = target
            .use_in(body)
            .or_else(|| is_kept().then_some(Use::WholeRows));
        if let Some(used) = used {
            let user = format!("the trigger {shown_name} of {}", quote(&of_table));
            users.push((user, used));
        }
    }
    Ok(users)
}

/// MariaDB before 11.2: a trigger that ran once keeps the columns of its "SELECT *" by their names, and fails for every
/// session when one of them gets another name, until the server starts again (MDEV-5816). (No MySQL has these numbers)
fn keeps_columns_of_a_star(conn: &Conn) -> bool {
    matches!(conn.server_version(), (10, ..) | (11, 0..=1, _))
}

/// The text of a trigger as it was written. WHY a short wait: its table may be held by another session
async fn read_trigger(conn: &mut Conn, name: &str) -> DbResult<Option<String>> {
    limit_wait(conn).await?;
    let made = try_made(conn, &format!("SHOW CREATE TRIGGER {name}"), 2).await;
    free_wait(conn).await;
    made.map_err(|error| match is_lock_wait(&error) {
        true => format!("The trigger {name} could not be read. {LOCKED_TEXT}"),
        false => describe(error),
    })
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

/// The definition as MySQL keeps it, every name in its quotes: "select `t`.`code` AS `c` from `shop`.`tracks` `t`", or
/// "select `shop`.`tracks`.`code` AS `code` from `shop`.`tracks`" without an alias. column None: is the table read
fn view_reads(definition: &str, database: &str, table: &str, column: Option<&str>) -> bool {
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

/// Err: the function of a trigger uses what the change takes away. oids: the tables the change is done in (the table, its
/// partitions)
pub(crate) async fn check_postgres(
    client: &Client,
    oids: &[u32],
    schema: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let Some(lost) = lost_by(table, change) else {
        return Ok(());
    };
    let names = client
        .query(
            "SELECT n.nspname::text, c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE c.oid = ANY($1)",
            &[&oids],
        )
        .await
        .map_err(crate::postgres::describe)?;
    // (a new name of the table is not one of its partitions)
    let tables: Vec<(String, String)> = match lost {
        Lost::Table => vec![(schema.to_string(), table.to_string())],
        _ => names.iter().map(|row| (row.get(0), row.get(1))).collect(),
    };
    // (a partition may have its columns in another order: the first place of them)
    let column_place: Option<i64> = client
        .query_one(
            "SELECT min((SELECT count(*) FROM pg_attribute o \
                         WHERE o.attrelid = a.attrelid AND o.attnum > 0 AND o.attnum <= a.attnum AND NOT o.attisdropped)) \
             FROM pg_attribute a WHERE a.attrelid = ANY($1) AND a.attname = $2",
            &[&oids, &lost.column().unwrap_or_default()],
        )
        .await
        .map_err(crate::postgres::describe)?
        .get(0);
    let column_place = column_place.map(|place| place as usize);
    let rows = client
        .query(
            "SELECT t.tgname::text, p.proname::text, p.prosrc, t.tgrelid = ANY($1), of_table.nspname::text, \
                    of_function.nspname::text, array_remove(ARRAY[t.tgnewtable::text, t.tgoldtable::text], NULL) \
             FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace of_table ON of_table.oid = c.relnamespace \
             JOIN pg_proc p ON p.oid = t.tgfoid JOIN pg_namespace of_function ON of_function.oid = p.pronamespace \
             WHERE NOT t.tgisinternal ORDER BY 1, 2",
            &[&oids],
        )
        .await
        .map_err(crate::postgres::describe)?;
    let quote = crate::postgres::quote;
    let mut users: Vec<(String, Use)> = Vec::new();
    for row in &rows {
        let (trigger, function, source): (String, String, String) =
            (row.get(0), row.get(1), row.get(2));
        let (is_own, of_table, of_function): (bool, String, String) =
            (row.get(3), row.get(4), row.get(5));
        // (the triggers of a dropped table go with it)
        if is_own && lost == Lost::Dropped {
            continue;
        }
        let row_tables: Vec<String> = row.get(6);
        let target = Target {
            tables: &tables,
            // WHY public: a function that writes "log" finds the one there, whatever its own schema
            near: &[&of_table, &of_function, "public"],
            lost,
            is_own,
            row_tables: &row_tables,
            column_place,
            language: Language::Postgres,
        };
        let Some(used) = target.use_in(&parts_of(&source, Language::Postgres)) else {
            continue;
        };
        let user = format!(
            "the function {} of the trigger {}",
            quote(&function),
            quote(&trigger)
        );
        if !users.iter().any(|(known, _)| *known == user) {
            users.push((user, used));
        }
    }
    refuse_used(users, table, lost)
}

// *** SQLITE

/// The writes that can not be done: (the table, what can not be done with a row of it) -> the error
pub(crate) type Stopped = BTreeMap<(String, &'static str), String>;

/// WHY the statements are only made: SQLite makes the program of the triggers with the statement that runs them, so it
/// tells there what they name that is gone. Its ALTER TABLE gives a new name to the triggers and refuses most drops, but
/// it does not look at the columns of an INSERT in a trigger, and its DROP TABLE at nothing (a foreign key to the table
/// stops every new row too)
pub(crate) fn stopped_writes(conn: &Connection, database: &str) -> DbResult<Stopped> {
    let names = QuotedNames::of(conn);
    let mut stopped = Stopped::new();
    let list = format!(
        "SELECT DISTINCT tbl_name FROM {}.sqlite_schema WHERE type IN ('table', 'trigger') AND tbl_name NOT GLOB 'sqlite_*'",
        sqlite::quote(database)
    );
    for table in read_names(conn, &list, [])? {
        let target = format!("{}.{}", sqlite::quote(database), sqlite::quote(&table));
        // (hidden: a generated column, which no one writes)
        let columns = "SELECT name FROM pragma_table_xinfo(?1, ?2) WHERE hidden = 0";
        let sets: Vec<String> = match read_names(conn, columns, [&table, database]) {
            Ok(names) => names
                .iter()
                .map(|name| format!("{0} = {0}", sqlite::quote(name)))
                .collect(),
            // WHY not an error: a virtual table of a module this SQLite does not have, or a view of a table that is gone.
            // It could not be written before the change either
            Err(error) => {
                for act in ["added", "changed", "deleted"] {
                    stopped.insert((table.clone(), act), error.clone());
                }
                continue;
            }
        };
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

/// Err: a write that could be done before the change can not be done now (the change is taken back then)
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
            "After this change no row of the table \"{name}\" could be {act}: {error}. A trigger or a foreign key uses what \
             the change takes away: make both changes in an SQL tab, or drop it first and make it again after."
        )),
    }
}

/// Err: a trigger names the column that went, and finds another one in its place. WHY read too: in "UPDATE a SET size =
/// (SELECT size FROM b)" the size of a answers when b has none any more, with no error
pub(crate) fn check_sqlite_names(
    conn: &Connection,
    database: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let SchemaChange::DropColumn { name } = change else {
        return Ok(());
    };
    let column = name.to_lowercase();
    let schema = database.to_lowercase();
    let tables = [(schema.clone(), table.to_lowercase())];
    let of = format!(
        "{}.sqlite_schema WHERE type = 'trigger' ORDER BY name",
        sqlite::quote(database)
    );
    let read = |what: &str| read_names(conn, &format!("SELECT {what} FROM {of}"), []);
    let (names, owners) = (read("name")?, read("lower(tbl_name)")?);
    let texts = read("sql")?;
    let mut users = Vec::new();
    for ((trigger, owner), text) in names.into_iter().zip(owners).zip(texts) {
        let target = Target {
            tables: &tables,
            near: &[&schema],
            lost: Lost::Column(&column),
            is_own: owner == tables[0].1,
            row_tables: &[],
            column_place: None,
            language: Language::Sqlite,
        };
        let parts = parts_of(&text, Language::Sqlite);
        // (one that takes whole rows is found by stopped_writes)
        if target.use_in(body_of(&parts, Language::Sqlite)) == Some(Use::Named) {
            users.push((
                format!("the trigger {}", sqlite::quote(&trigger)),
                Use::Named,
            ));
        }
    }
    refuse_used(users, table, Lost::Column(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trigger_text::name_at;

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
        let body = body_of(&parts, Language::MySql);
        assert_eq!(name_at(body, 0), Some("set"));
        assert!((0..body.len()).all(|at| name_at(body, at) != Some("cli`ents")));
        // (as information_schema gives it)
        assert!(may_name("set @a = 'it's', @b = new.`na`me`", "na`me`"));
        assert!(!may_name("set @a = 'it's', @b = new.`na`me`", "size"));
        let view = "select `a``s`.`co``de` AS `x` from `shop`.`tra``cks` `a``s`";
        assert!(view_reads(view, "shop", "tra`cks", Some("co`de")));
        assert!(!view_reads(view, "shop", "tra`cks", Some("de")));
    }
}
