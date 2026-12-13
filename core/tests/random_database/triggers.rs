// Bismillah
//
// random_database/triggers.rs - Ozden DB v0.4
// The triggers of a random database that know the names of others: each names a column of its own row, and often a column of
// another table. A change that takes such a name away stops every new row of the table of the trigger.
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
    let written = (other != place).then(|| write_of(maker, other)).flatten();
    let written = written.unwrap_or_default();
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
    Some((place, statements))
}

/// What a trigger writes into another table. WHY no row of it: the rows are compared after each change
fn write_of(maker: &mut Maker<'_>, other: usize) -> Option<String> {
    let table = &maker.tables[other];
    let quoted = maker.quote(&table.name);
    if table.name == LOG && maker.rng.chance(40) {
        // (an INSERT that names no column counts them)
        let next = if maker.kind == "postgres" {
            "DEFAULT"
        } else {
            "NULL"
        };
        return Some(format!("INSERT INTO {quoted} VALUES ({next}, 'whole');"));
    }
    let writable: Vec<&MadeColumn> = table.columns.iter().filter(|one| !one.is_given).collect();
    if writable.is_empty() {
        return None;
    }
    let column = maker.rng.pick(&writable).name.clone();
    let column = maker.quote(&column);
    Some(format!(
        "UPDATE {quoted} SET {column} = {column} WHERE 1 = 0;"
    ))
}
