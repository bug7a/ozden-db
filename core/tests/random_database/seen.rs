// Bismillah
//
// random_database/seen.rs - Ozden DB v0.4
// What a database holds, read past the code under test: each thing by the words of the catalog of the server, each value
// by its bytes or by its exact text.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::{quote, text};
use ozden_db_core::{CellValue, Driver};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    pub columns: Vec<String>,
    /// In the order of their texts: a table has no order of its own
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct Seen {
    /// "table people", "trigger x"... -> what the server says of it
    pub things: BTreeMap<String, String>,
    pub rows: BTreeMap<String, Rows>,
    /// The views that can not be read, and why. WHY beside their definitions: MySQL keeps the definition of a view whose
    /// column is gone as it was
    pub unread: BTreeMap<String, String>,
}

/// The rows of a query of this file as texts ("∅": NULL)
pub async fn ask(driver: &dyn Driver, place: &str, sql: &str) -> Vec<Vec<String>> {
    let run = driver.run_query(place, sql, true).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    let text_of = |cell: &CellValue| match cell {
        CellValue::Text(text) => text.clone(),
        CellValue::Null => "∅".to_string(),
        CellValue::Binary { hex, .. } => format!("0x{hex}"),
    };
    let rows = run.results.last().map(|result| &result.rows);
    rows.map_or(Vec::new(), |rows| {
        rows.iter()
            .map(|row| row.iter().map(text_of).collect())
            .collect()
    })
}

pub async fn look(kind: &str, driver: &dyn Driver, place: &str) -> Seen {
    let mut seen = match kind {
        "mysql" => look_mysql(driver, place).await,
        "postgres" => look_postgres(driver, place).await,
        _ => look_sqlite(driver, place).await,
    };
    let views: Vec<String> = seen
        .things
        .keys()
        .filter_map(|key| key.strip_prefix("view ").map(str::to_string))
        .collect();
    for view in views {
        let sql = format!("SELECT count(*) FROM {}", quote(kind, &view));
        let run = driver.run_query(place, &sql, true).await.unwrap();
        if let Some(error) = run.error {
            seen.unread.insert(view, error);
        }
    }
    seen
}

async fn read_rows(
    seen: &mut Seen,
    driver: &dyn Driver,
    place: &str,
    kind: &str,
    table: &str,
    columns: Vec<(String, String)>,
) {
    let (names, shown): (Vec<String>, Vec<String>) = columns.into_iter().unzip();
    let sql = format!("SELECT {} FROM {}", shown.join(", "), quote(kind, table));
    let mut rows = ask(driver, place, &sql).await;
    rows.sort();
    let rows = Rows {
        columns: names,
        rows,
    };
    seen.rows.insert(table.to_string(), rows);
}

// *** MYSQL

async fn look_mysql(driver: &dyn Driver, place: &str) -> Seen {
    let mut seen = Seen::default();
    let of_place = text("mysql", place);
    let list = format!(
        "SELECT table_name, table_type FROM information_schema.tables WHERE table_schema = {of_place}"
    );
    for row in ask(driver, place, &list).await {
        let (name, is_table) = (&row[0], row[1] == "BASE TABLE");
        let word = if is_table { "table" } else { "view" };
        let made = show_create(driver, place, word, name, 1).await;
        seen.things.insert(format!("{word} {name}"), made);
        if !is_table {
            continue;
        }
        let columns = format!(
            "SELECT column_name, data_type FROM information_schema.columns WHERE table_schema = {of_place} AND \
             table_name = {} ORDER BY ordinal_position",
            text("mysql", name)
        );
        let columns = ask(driver, place, &columns).await.into_iter().map(|row| {
            let column = quote("mysql", &row[0]);
            let shown = match row[1].as_str() {
                // WHY * 1E0: the text of a FLOAT has only 6 digits
                "float" => format!("CAST({column} * 1E0 AS CHAR)"),
                "point" | "geometry" => format!("HEX(ST_AsWKB({column}))"),
                // (the type of a document is a part of it: 1 and 1.0 are two)
                "json" => format!("concat(JSON_TYPE({column}), ' ', CAST({column} AS CHAR))"),
                _ => format!("HEX(CAST({column} AS BINARY))"),
            };
            (row[0].clone(), shown)
        });
        let columns = columns.collect();
        read_rows(&mut seen, driver, place, "mysql", name, columns).await;
        // WHY asked: SHOW CREATE TABLE shows the default of a FLOAT with 6 digits, so two others look the same
        let floats = format!(
            "SELECT column_name FROM information_schema.columns WHERE table_schema = {of_place} AND table_name = {} AND \
             data_type = 'float' AND column_default IS NOT NULL",
            text("mysql", name)
        );
        for row in ask(driver, place, &floats).await {
            let column = quote("mysql", &row[0]);
            let table = quote("mysql", name);
            let exact = format!("SELECT DEFAULT({column}) * 1E0 FROM {table} LIMIT 1");
            let exact = ask(driver, place, &exact).await;
            seen.things
                .insert(format!("default {name}.{}", row[0]), format!("{exact:?}"));
        }
    }
    for (word, list, made_at) in [
        ("trigger", "SELECT trigger_name FROM information_schema.triggers WHERE trigger_schema = ", 2),
        ("function", "SELECT routine_name FROM information_schema.routines WHERE routine_type = 'FUNCTION' AND routine_schema = ", 2),
        ("procedure", "SELECT routine_name FROM information_schema.routines WHERE routine_type = 'PROCEDURE' AND routine_schema = ", 2),
    ] {
        for row in ask(driver, place, &format!("{list}{of_place}")).await {
            let made = show_create(driver, place, word, &row[0], made_at).await;
            seen.things.insert(format!("{word} {}", row[0]), made);
        }
    }
    seen
}

async fn show_create(
    driver: &dyn Driver,
    place: &str,
    word: &str,
    name: &str,
    made_at: usize,
) -> String {
    let sql = format!("SHOW CREATE {word} {}", quote("mysql", name));
    let made = ask(driver, place, &sql).await;
    // (a column of the character set of its table is written with and without the name of the set)
    let made = made[0][made_at].replace(" CHARACTER SET utf8mb4", "");
    made.replace(&format!("`{place}`."), "")
}

// *** SQLITE

async fn look_sqlite(driver: &dyn Driver, place: &str) -> Seen {
    let mut seen = Seen::default();
    let list = "SELECT type, name, sql FROM sqlite_master";
    for row in ask(driver, place, list).await {
        let (word, name) = (&row[0], &row[1]);
        seen.things.insert(format!("{word} {name}"), row[2].clone());
        if word != "table" {
            continue;
        }
        let columns = format!(
            "SELECT name FROM pragma_table_xinfo({})",
            text("sqlite", name)
        );
        let columns = ask(driver, place, &columns).await.into_iter().map(|row| {
            let column = quote("sqlite", &row[0]);
            // WHY the two: 1, 1.0 and '1' are three values; quote() ends a text at its first 0 character
            let shown = format!("typeof({column}) || ' ' || CASE typeof({column}) WHEN 'text' THEN hex({column}) ELSE quote({column}) END");
            (row[0].clone(), shown)
        });
        let columns = columns.collect();
        read_rows(&mut seen, driver, place, "sqlite", name, columns).await;
    }
    let version = ask(driver, place, "PRAGMA user_version").await;
    seen.things
        .insert("user_version".to_string(), version[0][0].clone());
    seen
}

// *** POSTGRESQL

/// Each answers (a kind of thing, its name, what is known of it); $P: the schema as a text
const POSTGRES_THINGS: &[&str] = &[
    "SELECT 'column', c.relname || '.' || a.attname, concat_ws(' | ', a.attnum, format_type(a.atttypid, a.atttypmod), a.attnotnull, \
     pg_get_expr(d.adbin, d.adrelid), a.attidentity, a.attgenerated, (SELECT collname FROM pg_collation WHERE oid = a.attcollation), \
     col_description(c.oid, a.attnum), a.attislocal, a.attstattarget) \
     FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid LEFT JOIN pg_attrdef d ON d.adrelid = c.oid AND d.adnum = a.attnum \
     WHERE c.relnamespace = $P AND c.relkind IN ('r', 'p', 'v', 'm', 'c') AND a.attnum > 0 AND NOT a.attisdropped",
    "SELECT 'relation', c.relname, concat_ws(' | ', c.relkind, CASE WHEN c.relkind <> 'S' THEN c.relpersistence END, c.relispopulated, c.reloptions::text, c.relrowsecurity, c.relreplident, \
     pg_get_expr(c.relpartbound, c.oid), pg_get_partkeydef(c.oid), (SELECT string_agg(i.inhparent::regclass::text, ',') FROM pg_inherits i WHERE i.inhrelid = c.oid), \
     obj_description(c.oid, 'pg_class')) FROM pg_class c WHERE c.relnamespace = $P AND c.relkind NOT IN ('i', 'I', 't')",
    "SELECT 'constraint', conrelid::regclass::text || '.' || conname, pg_get_constraintdef(oid) || ' ' || convalidated FROM pg_constraint \
     WHERE connamespace = $P AND contype <> 'n'",
    "SELECT 'index', c.relname, pg_get_indexdef(i.indexrelid) || ' ' || i.indisvalid || ' ' || i.indisclustered FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid \
     WHERE c.relnamespace = $P",
    "SELECT 'view', c.relname, pg_get_viewdef(c.oid) FROM pg_class c WHERE c.relnamespace = $P AND c.relkind IN ('v', 'm')",
    "SELECT 'trigger', t.tgrelid::regclass::text || '.' || t.tgname, pg_get_triggerdef(t.oid) || ' ' || t.tgenabled::text FROM pg_trigger t \
     JOIN pg_class c ON c.oid = t.tgrelid WHERE c.relnamespace = $P AND NOT t.tgisinternal",
    "SELECT 'function', p.proname, pg_get_functiondef(p.oid) FROM pg_proc p WHERE p.pronamespace = $P AND p.prokind IN ('f', 'p')",
    "SELECT 'statistics', stxname, pg_get_statisticsobjdef(oid) FROM pg_statistic_ext WHERE stxnamespace = $P",
    "SELECT 'enum', t.typname, string_agg(e.enumlabel, '|' ORDER BY e.enumsortorder) FROM pg_type t JOIN pg_enum e ON e.enumtypid = t.oid \
     WHERE t.typnamespace = $P GROUP BY 2",
    "SELECT 'domain', t.typname, concat_ws(' | ', format_type(t.typbasetype, t.typtypmod), t.typnotnull, t.typdefault) FROM pg_type t \
     WHERE t.typnamespace = $P AND t.typtype = 'd'",
];

async fn look_postgres(driver: &dyn Driver, place: &str) -> Seen {
    let mut seen = Seen::default();
    let of_place = format!(
        "{}::regnamespace",
        text("postgres", &quote("postgres", place))
    );
    let home = |known: &str| known.replace(&format!("{place}."), "");
    for sql in POSTGRES_THINGS {
        for row in ask(driver, place, &sql.replace("$P", &of_place)).await {
            let key = format!("{} {}", row[0], home(&row[1]));
            seen.things.insert(key, home(&row[2]));
        }
    }
    let sequences = format!(
        "SELECT c.relname FROM pg_class c WHERE c.relnamespace = {of_place} AND c.relkind = 'S'"
    );
    for row in ask(driver, place, &sequences).await {
        let state = format!(
            "SELECT last_value || ' ' || is_called FROM {}",
            quote("postgres", &row[0])
        );
        let words = format!(
            "SELECT concat_ws(' ', format_type(seqtypid, NULL), seqstart, seqincrement, seqmax, seqmin, seqcache, seqcycle) FROM pg_sequence \
             WHERE seqrelid = {}::regclass",
            text("postgres", &quote("postgres", &row[0]))
        );
        let state = ask(driver, place, &state).await[0][0].clone();
        let words = ask(driver, place, &words).await[0][0].clone();
        seen.things
            .insert(format!("sequence {}", row[0]), format!("{state} | {words}"));
    }
    let tables = format!(
        "SELECT c.relname, (SELECT json_agg(a.attname ORDER BY a.attnum) FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped) \
         FROM pg_class c WHERE c.relnamespace = {of_place} AND (c.relkind IN ('r', 'p') OR c.relkind = 'm' AND c.relispopulated)"
    );
    for row in ask(driver, place, &tables).await {
        let names: Vec<String> = serde_json::from_str(&row[1]).unwrap_or_default();
        let shown = |name: String| {
            let shown = format!("{}::text", quote("postgres", &name));
            (name, shown)
        };
        let columns = names.into_iter().map(shown).collect();
        read_rows(&mut seen, driver, place, "postgres", &row[0], columns).await;
    }
    seen
}
