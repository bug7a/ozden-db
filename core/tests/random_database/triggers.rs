// Bismillah
//
// random_database/triggers.rs - Ozden DB v0.4
// The triggers of a random database that know the names of others: each names a column of its own row, and often a column of
// another table, or takes whole rows of it. A change that takes such a name away, or another count of columns, stops every
// new row of the table of the trigger.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::{Kind, MadeColumn, MadeTable, Maker};

const LOG: &str = "the log";
const EVENTS: &[(&str, &str)] = &[
    ("AFTER INSERT", "NEW"),
    ("AFTER UPDATE", "NEW"),
    ("BEFORE DELETE", "OLD"),
];

/// kinds: the types of this kind of database; the first one is the key of the log
pub async fn make(maker: &mut Maker<'_>, kinds: &'static [Kind]) {
    if maker.has_log {
        add_log(maker, kinds);
    }
    for _ in 0..maker.rng.below(4) {
        let Some((place, statements)) = trigger_of(maker) else {
            continue;
        };
        for sql in statements {
            if !maker.run(&sql).await {
                break;
            }
            // (the last one is the trigger)
            maker.tables[place].has_trigger |= sql.starts_with("CREATE TRIGGER");
        }
    }
}

/// The table the triggers write into is one of the tables too: it is changed as they are
fn add_log(maker: &mut Maker<'_>, kinds: &'static [Kind]) {
    const TEXTS: &[&str] = &["VARCHAR(40)", "text", "TEXT"];
    let texts = kinds.iter().find(|kind| TEXTS.contains(&kind.sql));
    let column = |name: &str, kind, is_given| MadeColumn {
        name: name.to_string(),
        kind,
        is_nullable: true,
        is_given,
    };
    maker.tables.push(MadeTable {
        name: LOG.to_string(),
        columns: vec![
            column("id", &kinds[0], true),
            column("what", texts.expect("a type of texts"), false),
        ],
        key: "id".to_string(),
        key_type: kinds[0].sql,
        has_trigger: false,
        can_roll_back: true,
    });
}

/// The place of its table and its statements
fn trigger_of(maker: &mut Maker<'_>) -> Option<(usize, Vec<String>)> {
    if maker.tables.is_empty() {
        return None;
    }
    let place = maker.rng.below(maker.tables.len());
    let other = maker.rng.below(maker.tables.len());
    if maker.tables[place].name == LOG {
        return None;
    }
    let (event, row) = *maker.rng.pick(EVENTS);
    let own = maker.rng.below(maker.tables[place].columns.len());
    let own = maker.quote(&maker.tables[place].columns[own].name);
    let (mut first, mut written) = (Vec::new(), String::new());
    if maker.rng.chance(30) {
        let copied = if maker.rng.chance(50) { place } else { other };
        (first, written) = copy_of(maker, copied, (copied == place).then_some(row));
    } else if other != place {
        written = write_of(maker, other).unwrap_or_default();
    }
    let table = maker.quote(&maker.tables[place].name);
    let name = maker.name();
    let trigger = maker.quote(&name);
    let statements = match maker.kind {
        "mysql" => vec![format!(
            "CREATE TRIGGER {trigger} {event} ON {table} FOR EACH ROW BEGIN SET @n = {row}.{own}; {written} END"
        )],
        "postgres" => {
            let name = maker.name();
            let function = maker.quote(&name);
            vec![
                format!(
                    "CREATE FUNCTION {function}() RETURNS trigger LANGUAGE plpgsql AS $$ DECLARE n text; \
                     BEGIN n := {row}.{own}::text; {written} RETURN {row}; END $$"
                ),
                format!("CREATE TRIGGER {trigger} {event} ON {table} FOR EACH ROW EXECUTE FUNCTION {function}()"),
            ]
        }
        _ => vec![format!(
            "CREATE TRIGGER {trigger} {event} ON {table} BEGIN SELECT {row}.{own}; {written} END"
        )],
    };
    first.extend(statements);
    Some((place, first))
}

/// A table with the columns of another one, and what copies whole rows into it: it counts the columns. row: the trigger is
/// of the table itself (PostgreSQL has its row whole)
fn copy_of(maker: &mut Maker<'_>, table: usize, row: Option<&str>) -> (Vec<String>, String) {
    let table = maker.quote(&maker.tables[table].name);
    let name = maker.name();
    let copy = maker.quote(&format!("copy of {name}"));
    let made = format!("CREATE TABLE {copy} AS SELECT * FROM {table} WHERE 1 = 0");
    let insert = match maker.kind {
        "mysql" => *maker.rng.pick(&["INSERT INTO", "INSERT", "REPLACE"]),
        _ => "INSERT INTO",
    };
    // WHY no row, where the words allow it: the rows are compared after each change
    let rows = match row.filter(|_| maker.kind == "postgres") {
        Some(row) => maker
            .rng
            .pick(&["SELECT #.*", "VALUES (#.*)", "SELECT (#).*"])
            .replace('#', row),
        None => {
            let from = *maker.rng.pick(&[
                "SELECT * FROM # WHERE 1 = 0",
                "SELECT x.* FROM # x WHERE 1 = 0",
            ]);
            from.replace('#', &table)
        }
    };
    (vec![made], format!("{insert} {copy} {rows};"))
}

/// What a trigger writes into another table. WHY no row of it: the rows are compared after each change
fn write_of(maker: &mut Maker<'_>, other: usize) -> Option<String> {
    let table = &maker.tables[other];
    let quoted = maker.quote(&table.name);
    if table.name == LOG && maker.rng.chance(40) {
        // (an INSERT that names no column counts them)
        let start = match maker.kind {
            "postgres" => "INSERT INTO # VALUES (DEFAULT",
            "mysql" => *maker.rng.pick(&[
                "INSERT INTO # VALUES (NULL",
                "INSERT # VALUES (NULL",
                "REPLACE # VALUES (NULL",
            ]),
            _ => "INSERT INTO # VALUES (NULL",
        };
        return Some(format!("{}, 'whole');", start.replace('#', &quoted)));
    }
    let writable: Vec<&MadeColumn> = table.columns.iter().filter(|one| !one.is_given).collect();
    if writable.is_empty() {
        return None;
    }
    let column = maker.rng.pick(&writable).name.clone();
    // (a partition of PostgreSQL is written by its own name too: make_partitions)
    let is_parted = maker.kind == "postgres" && column.starts_with("part ") || column == "the day";
    let quoted = match is_parted && maker.rng.chance(50) {
        true => maker.quote(&format!("{} low", table.name)),
        false => quoted,
    };
    let column = maker.quote(&column);
    if maker.has_log && maker.rng.chance(40) {
        // The column by another name of its table, beside a table whose column is not used
        let log = maker.quote(LOG);
        return Some(format!(
            "INSERT INTO {log} (what) SELECT 'x' FROM {quoted} x WHERE x.{column} IS NOT NULL AND 1 = 0;"
        ));
    }
    Some(format!(
        "UPDATE {quoted} SET {column} = {column} WHERE 1 = 0;"
    ))
}
