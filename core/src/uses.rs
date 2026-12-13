// Bismillah
//
// uses.rs - Ozden DB v0.4
// WHAT NAMES A COLUMN OR A TABLE IN A TEXT OF ITS OWN, so a new name or a drop breaks it without a word: a view and a
// trigger of MySQL, the function of a trigger of PostgreSQL (of any table: a trigger of "orders" writes into "log"). The
// view fails, or shows another column that gets the name later, and no row can be added to a table whose trigger fails.
// Such a change is refused here (a view of PostgreSQL, a view and a trigger of SQLite: the server gives them the new
// name, or refuses the drop itself).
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
        if view_reads(&definition, database, table, lost.column) {
            users.push(format!(
                "the view {}.{}",
                quote(&view_database),
                quote(&name)
            ));
        }
    }
    let (schema, table) = (database.to_lowercase(), table.to_lowercase());
    for (of_schema, name, of_table, statement) in triggers {
        let is_near = of_schema.to_lowercase() == schema;
        let target = Target {
            schema: &schema,
            table: &table,
            column: lost.column.map(str::to_lowercase),
            is_own: is_near && of_table.to_lowercase() == table,
            is_near,
        };
        if target.is_named_in(&parts_of(&statement, Language::MySql)) {
            users.push(format!(
                "the trigger {}.{} of {}",
                quote(&of_schema),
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

/// Err: the function of a trigger names what the change takes away. oids: the table and its partitions (a trigger of
/// one of them has the same columns)
pub(crate) async fn check_postgres(
    client: &Client,
    oids: &[u32],
    schema: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<()> {
    let Some(lost) = lost_name(table, change) else {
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
            column: lost.column.map(str::to_string),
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
    refuse_used(users, &lost)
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
    /// None: the table itself
    column: Option<String>,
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
        let Some(column) = &self.column else {
            return !tables.is_empty();
        };
        (0..parts.len()).any(|place| {
            name_at(parts, place) == Some(column)
                && match qualifier(parts, place) {
                    Some(row) if ROW_NAMES.contains(&row) => self.is_own,
                    _ => !tables.is_empty(),
                }
        }) || tables.iter().any(|place| is_whole_insert(parts, *place))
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
            let name = rest[1..size]
                .trim_end_matches(letter)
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
            column: column.map(str::to_string),
            is_own: table == "clients",
            is_near: true,
        };
        target.is_named_in(&parts_of(statement, language))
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
