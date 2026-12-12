// Bismillah
//
// pg_databases.rs - Ozden DB v0.4
// A NEW SCHEMA AND THE END OF ONE in the PostgreSQL database of a connection (databases.rs). DROP SCHEMA ... CASCADE
// drops everything that needs something of the schema, wherever it is: a view, a foreign key, a column of one of its
// types in another schema. So what stands outside is read before and after it in the same transaction, and the drop is
// taken back when something there is gone.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::databases::{counted, DatabaseChange, DatabaseContent, RowCount};
use crate::dump::list_names;
use crate::pg_save::finish;
use crate::pg_schema::{check_name, describe_change, LOCK_WAIT};
use crate::postgres::{describe, quote, SHOWN_RELATION};
use crate::DbResult;
use std::collections::HashSet;
use tokio_postgres::{Client, GenericClient, IsolationLevel, Transaction};

// The most things of other schemas the error names
const NAMED_OBJECTS_MAX: usize = 5;

/// Everything outside the schema $1 that a DROP ... CASCADE could take with it: its catalog, its number in it, and the
/// number of a column (0: the thing itself). WHY not pg_toast: the long values of the tables of the schema are there.
/// WHY not the types of the tables (every table has one, and its array): the table itself is named. WHY not the internal triggers: a foreign key of the schema has its triggers on the table it points at
const OUTSIDE_SQL: &str = "WITH outside AS (\
       SELECT oid FROM pg_namespace WHERE nspname <> $1 \
       AND nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast') AND nspname NOT LIKE 'pg\\_temp%' \
       AND nspname NOT LIKE 'pg\\_toast\\_temp%'), \
     tables AS (SELECT oid FROM pg_class WHERE relnamespace IN (SELECT oid FROM outside)) \
     SELECT 'pg_namespace'::regclass::oid, oid, 0 FROM outside \
     UNION ALL SELECT 'pg_class'::regclass::oid, oid, 0 FROM tables \
     UNION ALL SELECT 'pg_class'::regclass::oid, attrelid, attnum::int FROM pg_attribute \
       WHERE attrelid IN (SELECT oid FROM tables) AND attnum > 0 AND NOT attisdropped \
     UNION ALL SELECT 'pg_attrdef'::regclass::oid, oid, 0 FROM pg_attrdef WHERE adrelid IN (SELECT oid FROM tables) \
     UNION ALL SELECT 'pg_constraint'::regclass::oid, oid, 0 FROM pg_constraint \
       WHERE connamespace IN (SELECT oid FROM outside) \
     UNION ALL SELECT 'pg_trigger'::regclass::oid, oid, 0 FROM pg_trigger \
       WHERE tgrelid IN (SELECT oid FROM tables) AND NOT tgisinternal \
     UNION ALL SELECT 'pg_rewrite'::regclass::oid, oid, 0 FROM pg_rewrite WHERE ev_class IN (SELECT oid FROM tables) \
     UNION ALL SELECT 'pg_policy'::regclass::oid, oid, 0 FROM pg_policy WHERE polrelid IN (SELECT oid FROM tables) \
     UNION ALL SELECT 'pg_statistic_ext'::regclass::oid, oid, 0 FROM pg_statistic_ext \
       WHERE stxnamespace IN (SELECT oid FROM outside) \
     UNION ALL SELECT 'pg_type'::regclass::oid, oid, 0 FROM pg_type WHERE typnamespace IN (SELECT oid FROM outside) \
       AND typelem = 0 AND (typrelid = 0 OR typrelid IN (SELECT oid FROM pg_class WHERE relkind = 'c')) \
     UNION ALL SELECT 'pg_proc'::regclass::oid, oid, 0 FROM pg_proc WHERE pronamespace IN (SELECT oid FROM outside) \
     UNION ALL SELECT 'pg_operator'::regclass::oid, oid, 0 FROM pg_operator \
       WHERE oprnamespace IN (SELECT oid FROM outside) \
     UNION ALL SELECT 'pg_opclass'::regclass::oid, oid, 0 FROM pg_opclass \
       WHERE opcnamespace IN (SELECT oid FROM outside) \
     UNION ALL SELECT 'pg_event_trigger'::regclass::oid, oid, 0 FROM pg_event_trigger \
     UNION ALL SELECT 'pg_extension'::regclass::oid, e.oid, 0 FROM pg_extension e \
       WHERE e.extnamespace IN (SELECT oid FROM outside)";

type ObjectAddress = (u32, u32, i32);

pub(crate) fn statement_of(schema: &str, change: DatabaseChange) -> DbResult<String> {
    check_name(schema, "schema")?;
    let name = quote(schema);
    Ok(match change {
        DatabaseChange::Create => format!("CREATE SCHEMA {name}"),
        DatabaseChange::Drop => format!("DROP SCHEMA {name} CASCADE"),
    })
}

/// Why a schema may not be dropped ("": it may, as far as its name says)
fn locked_reason(schema: &str) -> String {
    if schema.starts_with("pg_") || schema == "information_schema" {
        return format!("{schema} is a schema of the server itself.");
    }
    String::new()
}

pub(crate) async fn run_change(
    client: &mut Client,
    schema: &str,
    change: DatabaseChange,
) -> DbResult<()> {
    let sql = statement_of(schema, change)?;
    if change == DatabaseChange::Drop {
        return drop_schema(client, schema, &sql).await;
    }
    client.execute(&sql, &[]).await.map_err(describe)?;
    Ok(())
}

async fn drop_schema(client: &mut Client, schema: &str, sql: &str) -> DbResult<()> {
    let reason = locked_reason(schema);
    if !reason.is_empty() {
        return Err(reason);
    }
    // WHY repeatable read: what another session drops meanwhile is not taken for a thing this drop took
    let transaction = client
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .start()
        .await
        .map_err(describe)?;
    let reason = read_outside_tables(&transaction, schema).await?;
    if !reason.is_empty() {
        return Err(format!("{reason} Nothing is dropped."));
    }
    let gone = drop_and_compare(&transaction, schema, sql).await;
    let lost = match gone {
        Ok(lost) if !lost.is_empty() => lost,
        done => return finish(transaction, done.map(|_| ())).await,
    };
    transaction.rollback().await.map_err(describe)?;
    let names = describe_objects(client, &lost).await?;
    Err(format!(
        "Other schemas use it, and these would be dropped with it: {names}. Nothing is dropped. Drop or change them \
         first."
    ))
}

/// The partitions of the schema whose table is in another one, as the reason not to drop it ("": none). WHY: the table
/// stays, so OUTSIDE_SQL finds nothing gone, and its rows go
async fn read_outside_tables(client: &impl GenericClient, schema: &str) -> DbResult<String> {
    let rows = client
        .query(
            "SELECT c.relname::text, format('%I.%I', pn.nspname, p.relname), format('%I.%I', n.nspname, c.relname) \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_inherits i ON i.inhrelid = c.oid \
             JOIN pg_class p ON p.oid = i.inhparent JOIN pg_namespace pn ON pn.oid = p.relnamespace \
             WHERE n.nspname = $1 AND c.relispartition AND p.relnamespace <> c.relnamespace ORDER BY c.relname",
            &[&schema],
        )
        .await
        .map_err(describe)?;
    let Some(first) = rows.first() else {
        return Ok(String::new());
    };
    let names: Vec<String> = rows
        .iter()
        .map(|row| format!("{} of {}", row.get::<_, String>(0), row.get::<_, String>(1)))
        .collect();
    Ok(format!(
        "It holds partitions of tables of other schemas, and their rows are the rows of those tables: {}. Take them \
         out first: ALTER TABLE {} DETACH PARTITION {};",
        list_names(&names),
        first.get::<_, String>(1),
        first.get::<_, String>(2)
    ))
}

/// Drops the schema and gives what is gone outside it
async fn drop_and_compare(
    transaction: &Transaction<'_>,
    schema: &str,
    sql: &str,
) -> DbResult<Vec<ObjectAddress>> {
    transaction
        .execute(&format!("SET LOCAL lock_timeout = '{LOCK_WAIT}'"), &[])
        .await
        .map_err(describe)?;
    let before = read_outside(transaction, schema).await?;
    transaction
        .execute(sql, &[])
        .await
        .map_err(describe_change)?;
    let after: HashSet<ObjectAddress> = read_outside(transaction, schema)
        .await?
        .into_iter()
        .collect();
    Ok(before
        .into_iter()
        .filter(|address| !after.contains(address))
        .collect())
}

async fn read_outside(transaction: &Transaction<'_>, schema: &str) -> DbResult<Vec<ObjectAddress>> {
    let rows = transaction
        .query(OUTSIDE_SQL, &[&schema])
        .await
        .map_err(describe)?;
    Ok(rows
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .collect())
}

/// Ex: "view crm.late_orders, constraint orders_customer_fkey on table crm.orders, …"
async fn describe_objects(client: &Client, objects: &[ObjectAddress]) -> DbResult<String> {
    let mut names: Vec<String> = Vec::new();
    for (catalog, number, column) in objects {
        let row = client
            .query_one(
                "SELECT coalesce(pg_describe_object($1, $2, $3), '')",
                &[catalog, number, column],
            )
            .await
            .map_err(describe)?;
        let name: String = row.get(0);
        // WHY: a column or a rule of a thing that is named already says nothing new
        let is_part = names.iter().any(|known| name.ends_with(known.as_str()));
        if !name.is_empty() && !is_part {
            names.push(name);
        }
        if names.len() > NAMED_OBJECTS_MAX {
            names[NAMED_OBJECTS_MAX] = "…".to_string();
            break;
        }
    }
    Ok(names.join(", "))
}

pub(crate) async fn read_content(client: &Client, schema: &str) -> DbResult<DatabaseContent> {
    let tables = client
        .query(
            &format!(
                "SELECT c.relname::text, c.relkind::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f', 'v', 'm') AND {SHOWN_RELATION} \
                 ORDER BY c.relname"
            ),
            &[&schema],
        )
        .await
        .map_err(describe)?;
    let mut content = DatabaseContent {
        others: read_others(client, schema).await?,
        locked_reason: locked_reason(schema),
        ..Default::default()
    };
    let mut counted_tables = Vec::new();
    for row in &tables {
        let (name, kind): (String, String) = (row.get(0), row.get(1));
        if kind == "v" || kind == "m" {
            content.views += 1;
            continue;
        }
        content.tables += 1;
        // WHY ONLY: the rows of a table that inherits from it are counted with their own table; the rows of a foreign
        // table are on another server, and stay
        let only = if kind == "r" { "ONLY " } else { "" };
        if kind != "f" {
            counted_tables.push(format!("{only}{}.{}", quote(schema), quote(&name)));
        }
    }
    if !content.locked_reason.is_empty() {
        return Ok(content);
    }
    let mut count = RowCount::new();
    for table in &counted_tables {
        if !count.may_go_on() {
            break;
        }
        let row = client
            .query_one(&RowCount::sql(table), &[])
            .await
            .map_err(describe)?;
        count.add(row.get::<_, i64>(0) as u64);
    }
    count.write_into(&mut content);
    content.locked_reason = read_outside_tables(client, schema).await?;
    Ok(content)
}

/// WHY not what belongs to an extension: it is the extension that goes
async fn read_others(client: &Client, schema: &str) -> DbResult<Vec<String>> {
    const OF_NO_EXTENSION: &str =
        "AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = o.oid AND d.deptype = 'e')";
    let sql = format!(
        "WITH s AS (SELECT oid FROM pg_namespace WHERE nspname = $1) SELECT \
         (SELECT count(*) FROM pg_extension WHERE extnamespace = (SELECT oid FROM s)), \
         (SELECT count(*) FROM pg_proc o WHERE pronamespace = (SELECT oid FROM s) {OF_NO_EXTENSION}), \
         (SELECT count(*) FROM pg_type o WHERE typnamespace = (SELECT oid FROM s) AND typelem = 0 \
            AND (typtype IN ('e', 'd', 'r') OR (typtype = 'c' AND EXISTS \
              (SELECT 1 FROM pg_class c WHERE c.oid = o.typrelid AND c.relkind = 'c'))) {OF_NO_EXTENSION}), \
         (SELECT count(*) FROM pg_class o WHERE relnamespace = (SELECT oid FROM s) AND relkind = 'S' \
            AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = o.oid AND d.deptype IN ('a', 'i', 'e')))"
    );
    let row = client.query_one(&sql, &[&schema]).await.map_err(describe)?;
    let names = ["extension", "function", "type", "sequence"];
    Ok(names
        .iter()
        .enumerate()
        .filter_map(|(index, name)| counted(row.get::<_, i64>(index) as u64, name))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statements_quote_the_name() {
        assert_eq!(
            statement_of("my \"shop\"", DatabaseChange::Create).unwrap(),
            "CREATE SCHEMA \"my \"\"shop\"\"\""
        );
        assert_eq!(
            statement_of("shop", DatabaseChange::Drop).unwrap(),
            "DROP SCHEMA \"shop\" CASCADE"
        );
        assert!(statement_of(" ", DatabaseChange::Create).is_err());
        assert!(statement_of(&"é".repeat(32), DatabaseChange::Create).is_err());
        assert!(!locked_reason("pg_catalog").is_empty());
        assert!(locked_reason("public").is_empty());
    }
}
