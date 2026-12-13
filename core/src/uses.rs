// Bismillah
//
// uses.rs - Ozden DB v0.4
// WHAT NAMES A COLUMN OR A TABLE IN A TEXT OF ITS OWN, so a new name or a drop breaks it without a word: a view and a
// trigger of MySQL, the function of a trigger of PostgreSQL. The view fails, or shows another column that gets the name
// later, and no row can be added to a table whose trigger fails. Such a change is refused here (a view of PostgreSQL, a
// view and a trigger of SQLite: the server gives them the new name, or refuses the drop itself).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{DbResult, SchemaChange};
use mysql_async::prelude::Queryable;
use mysql_async::Conn;
use tokio_postgres::Client;

/// The name a change takes away
struct Lost<'a> {
    /// None: the table itself gets another name
    column: Option<&'a str>,
    said: String,
}

/// None: every name stays
fn lost_name<'a>(table: &str, change: &'a SchemaChange) -> Option<Lost<'a>> {
    let column = match change {
        SchemaChange::DropColumn { name } => name,
        SchemaChange::ChangeColumn { name, column } if column.name != *name => name,
        SchemaChange::RenameTable { new_name } if new_name != table => {
            return Some(Lost {
                column: None,
                said: format!("the table \"{table}\""),
            });
        }
        _ => return None,
    };
    Some(Lost {
        column: Some(column),
        said: format!("the column \"{column}\""),
    })
}

fn refuse_used(users: Vec<String>, lost: &Lost<'_>) -> DbResult<()> {
    if users.is_empty() {
        return Ok(());
    }
    let verb = if users.len() == 1 { "names" } else { "name" };
    Err(format!(
        "{} is used by its name: {} {verb} it, and the server does not change it there, so it would fail after this \
         change. Make both changes in an SQL tab, or drop it first and make it again after.",
        upper_first(&lost.said),
        users.join(", "),
    ))
}

fn upper_first(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().collect::<String>() + letters.as_str()
    })
}

// *** MYSQL

/// Err: a view or a trigger names what the change takes away
pub(crate) async fn check_mysql(
    conn: &mut Conn,
    database: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let Some(lost) = lost_name(table, change) else {
        return Ok(());
    };
    let views: Vec<(String, String, Option<String>)> = conn
        .query(
            "SELECT TABLE_SCHEMA, TABLE_NAME, VIEW_DEFINITION FROM information_schema.VIEWS \
             WHERE TABLE_SCHEMA NOT IN ('sys', 'mysql', 'information_schema', 'performance_schema')",
        )
        .await
        .map_err(crate::mysql::describe)?;
    let triggers: Vec<(String, String, String)> = conn
        .exec(
            "SELECT TRIGGER_NAME, EVENT_OBJECT_TABLE, ACTION_STATEMENT FROM information_schema.TRIGGERS \
             WHERE TRIGGER_SCHEMA = ?",
            (database,),
        )
        .await
        .map_err(crate::mysql::describe)?;
    let quote = crate::mysql::quote;
    let mut users = Vec::new();
    for (view_database, name, definition) in views {
        let definition = definition.unwrap_or_default();
        if view_reads(&definition, database, table, lost.column) {
            users.push(format!(
                "the view {}.{}",
                quote(&view_database),
                quote(&name)
            ));
        }
    }
    for (name, of_table, statement) in triggers {
        let is_own = of_table.eq_ignore_ascii_case(table);
        let is_of_row = |column: &str| is_own && trigger_reads(&statement, column, &quote(column));
        let names_it = match lost.column {
            Some(column) => {
                is_of_row(column) || has_word(&statement, table) && has_word(&statement, column)
            }
            None => has_word(&statement, table),
        };
        if names_it {
            users.push(format!(
                "the trigger {} of {}",
                quote(&name),
                quote(&of_table)
            ));
        }
    }
    refuse_used(users, &lost)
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
        let alias = after
            .strip_prefix(" `")
            .and_then(|rest| rest.split('`').next());
        match alias {
            Some(alias) => text.contains(&format!("`{alias}`{column}")),
            None => after.starts_with(&column),
        }
    })
}

// *** POSTGRESQL

/// Err: the function of a trigger of the table names the column of its row. oid: of the table
pub(crate) async fn check_postgres(
    client: &Client,
    oid: u32,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let Some(lost) = lost_name(table, change) else {
        return Ok(());
    };
    let Some(column) = lost.column else {
        return Ok(());
    };
    let rows = client
        .query(
            "SELECT t.tgname::text, p.proname::text, p.prosrc FROM pg_trigger t JOIN pg_proc p ON p.oid = t.tgfoid \
             WHERE t.tgrelid = $1 AND NOT t.tgisinternal ORDER BY 1",
            &[&oid],
        )
        .await
        .map_err(crate::postgres::describe)?;
    let quote = crate::postgres::quote;
    let users = rows
        .iter()
        .filter(|row| trigger_reads(row.get(2), column, &quote(column)))
        .map(|row| {
            let (trigger, function): (String, String) = (row.get(0), row.get(1));
            format!(
                "the function {} of the trigger {}",
                quote(&function),
                quote(&trigger)
            )
        })
        .collect();
    refuse_used(users, &lost)
}

// *** THE TEXT OF A TRIGGER

/// A column of the row, as the person wrote it: NEW.code, old . `Code`
fn trigger_reads(statement: &str, column: &str, quoted: &str) -> bool {
    let text = statement.to_lowercase();
    let (column, quoted) = (column.to_lowercase(), quoted.to_lowercase());
    text.match_indices('.').any(|(place, _)| {
        let row = text[..place].trim_end();
        let is_row = ["new", "old", "`new`", "`old`"].iter().any(|word| {
            row.strip_suffix(word)
                .is_some_and(|before| !before.ends_with(is_of_word))
        });
        let name = text[place + 1..].trim_start();
        let is_name = name.starts_with(&quoted)
            || name
                .strip_prefix(column.as_str())
                .is_some_and(|after| !after.starts_with(is_of_word));
        is_row && is_name
    })
}

fn has_word(statement: &str, word: &str) -> bool {
    let (text, word) = (statement.to_lowercase(), word.to_lowercase());
    text.match_indices(&word).any(|(place, _)| {
        !text[..place].ends_with(is_of_word) && !text[place + word.len()..].starts_with(is_of_word)
    })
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

        let trigger = "INSERT INTO log VALUES (NEW.code, old . `Price`, renew.note, new.sizes)";
        for (column, is_read) in [
            ("Code", true),
            ("price", true),
            ("note", false),
            ("size", false),
            ("log", false),
        ] {
            let quoted = crate::mysql::quote(column);
            assert_eq!(trigger_reads(trigger, column, &quoted), is_read, "{column}");
        }
        assert!(has_word(trigger, "Log") && !has_word(trigger, "lo"));
    }
}
