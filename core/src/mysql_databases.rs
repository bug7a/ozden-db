// Bismillah
//
// mysql_databases.rs - Ozden DB v0.4
// A NEW DATABASE AND THE END OF ONE on a MySQL or MariaDB server (databases.rs). A DROP DATABASE can not be taken back,
// and MariaDB drops the tables one by one: what would stop it half way (a foreign key of another database) is looked for
// before it starts.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::databases::{counted, DatabaseChange, DatabaseContent, RowCount};
use crate::mysql::{describe, quote, wait_shortly};
use crate::mysql_schema::check_name;
use crate::DbResult;
use mysql_async::prelude::Queryable;
use mysql_async::Conn;

/// The databases of the server itself: its users, its settings, its counters
const SYSTEM_DATABASES: &[&str] = &["mysql", "information_schema", "performance_schema", "sys"];
// The most foreign keys of other databases the error names
const NAMED_KEYS_MAX: usize = 3;

/// The statement of a change. WHY utf8mb4: the default of an older server (latin1, utf8mb3) loses letters or refuses
/// them; the collation stays the one the server gives it
pub(crate) fn statement_of(database: &str, change: DatabaseChange) -> DbResult<String> {
    check_name(database, "database")?;
    let name = quote(database);
    Ok(match change {
        DatabaseChange::Create => format!("CREATE DATABASE {name} CHARACTER SET utf8mb4"),
        DatabaseChange::Drop => format!("DROP DATABASE {name}"),
    })
}

/// own_database: the one the connection opens with ("": none)
pub(crate) async fn run_change(
    conn: &mut Conn,
    database: &str,
    own_database: &str,
    change: DatabaseChange,
) -> DbResult<()> {
    let sql = statement_of(database, change)?;
    if change == DatabaseChange::Drop {
        let reason = read_locked_reason(conn, database, own_database).await?;
        if !reason.is_empty() {
            return Err(reason);
        }
    }
    wait_shortly(conn, &sql).await
}

/// Why a database may not be dropped ("": it may)
/// WHY without the case of the letters: on macOS and Windows `MySQL` is the database `mysql`
pub(crate) fn is_of_server(database: &str) -> bool {
    SYSTEM_DATABASES.contains(&database.to_lowercase().as_str())
}

async fn read_locked_reason(
    conn: &mut Conn,
    database: &str,
    own_database: &str,
) -> DbResult<String> {
    let name = database.to_lowercase();
    if is_of_server(database) {
        return Ok(format!(
            "{database} is a database of the server itself: the server does not work without it."
        ));
    }
    if name == own_database.to_lowercase() {
        return Ok(format!(
            "This connection opens with {database}, and would not open without it: choose another database (or none) \
             in its settings first."
        ));
    }
    let keys: Vec<(String, String, String)> = conn
        .exec(
            "SELECT DISTINCT TABLE_SCHEMA, TABLE_NAME, CONSTRAINT_NAME FROM information_schema.KEY_COLUMN_USAGE \
             WHERE REFERENCED_TABLE_SCHEMA = ? AND TABLE_SCHEMA <> ? ORDER BY 1, 2, 3",
            (database, database),
        )
        .await
        .map_err(describe)?;
    if keys.is_empty() {
        return Ok(String::new());
    }
    let more = if keys.len() > NAMED_KEYS_MAX {
        ", …"
    } else {
        ""
    };
    let names: Vec<String> = keys
        .into_iter()
        .take(NAMED_KEYS_MAX)
        .map(|(schema, table, key)| format!("{schema}.{table} ({key})"))
        .collect();
    Ok(format!(
        "Foreign keys of other databases point at its tables: {}{more}. Drop those keys first.",
        names.join(", ")
    ))
}

pub(crate) async fn read_content(
    conn: &mut Conn,
    database: &str,
    own_database: &str,
) -> DbResult<DatabaseContent> {
    let tables: Vec<(String, String)> = conn
        .exec(
            "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME",
            (database,),
        )
        .await
        .map_err(describe)?;
    let (views, tables): (Vec<_>, Vec<_>) = tables
        .into_iter()
        .partition(|(_, table_type)| table_type.contains("VIEW"));
    let mut content = DatabaseContent {
        tables: tables.len() as u64,
        views: views.len() as u64,
        others: read_others(conn, database).await?,
        locked_reason: read_locked_reason(conn, database, own_database).await?,
        ..Default::default()
    };
    // WHY no count: a database that stays is not asked about, and the ones of the server have tables that can not be
    // counted
    if !content.locked_reason.is_empty() {
        return Ok(content);
    }
    let mut count = RowCount::new();
    for (table, _) in &tables {
        if !count.may_go_on() {
            break;
        }
        let name = format!("{}.{}", quote(database), quote(table));
        let rows: Option<u64> = conn
            .query_first(RowCount::sql(&name))
            .await
            .map_err(describe)?;
        count.add(rows.unwrap_or_default());
    }
    count.write_into(&mut content);
    Ok(content)
}

async fn read_others(conn: &mut Conn, database: &str) -> DbResult<Vec<String>> {
    let counts: Option<(u64, u64, u64, u64)> = conn
        .exec_first(
            "SELECT \
             (SELECT COUNT(*) FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA = ?), \
             (SELECT COUNT(*) FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA = ? AND ROUTINE_TYPE = 'PROCEDURE'), \
             (SELECT COUNT(*) FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA = ? AND ROUTINE_TYPE = 'FUNCTION'), \
             (SELECT COUNT(*) FROM information_schema.EVENTS WHERE EVENT_SCHEMA = ?)",
            (database, database, database, database),
        )
        .await
        .map_err(describe)?;
    let (triggers, procedures, functions, events) = counts.unwrap_or_default();
    Ok([
        counted(triggers, "trigger"),
        counted(procedures, "procedure"),
        counted(functions, "function"),
        counted(events, "event"),
    ]
    .into_iter()
    .flatten()
    .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statements_quote_the_name() {
        assert_eq!(
            statement_of("my `shop`", DatabaseChange::Create).unwrap(),
            "CREATE DATABASE `my ``shop``` CHARACTER SET utf8mb4"
        );
        assert_eq!(
            statement_of("shop", DatabaseChange::Drop).unwrap(),
            "DROP DATABASE `shop`"
        );
        assert!(statement_of("", DatabaseChange::Create).is_err());
        assert!(statement_of(&"a".repeat(65), DatabaseChange::Create).is_err());
    }
}
