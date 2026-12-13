// Bismillah
//
// random_database/sqlite.rs - Ozden DB v0.4
// What a random file of SQLite is made of.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::{Kind, MadeColumn, MadeTable, Maker};
use crate::triggers;

const MIXED: &[&str] = &[
    "=1",
    "=1.5",
    "='1'",
    "='01'",
    "='text'",
    "=X'00FF'",
    "=''",
    "=-9223372036854775808",
    "=9007199254740993",
    "=1e300",
    "=0.1",
    "='it''s'",
    "='line' || char(10) || 'two'",
    "='a' || char(0) || 'b'",
    "='ğ😀'",
    "=9.0",
];

const KINDS: &[Kind] = &[
    Kind {
        sql: "INTEGER",
        values: &["=0", "=-5", "=9223372036854775807", "=1.5", "='text'"],
        defaults: &["7", "-1"],
        is_ordered: true,
    },
    Kind {
        sql: "TEXT",
        values: MIXED,
        defaults: &["'new'", "''", "'it''s'", "CURRENT_TIMESTAMP"],
        is_ordered: true,
    },
    Kind {
        sql: "REAL",
        values: MIXED,
        defaults: &["0.1", "1e3"],
        is_ordered: true,
    },
    Kind {
        sql: "BLOB",
        values: MIXED,
        defaults: &["X'00ff'"],
        is_ordered: true,
    },
    Kind {
        sql: "NUMERIC",
        values: MIXED,
        defaults: &["1.50"],
        is_ordered: true,
    },
    Kind {
        sql: "",
        values: MIXED,
        defaults: &["NULL", "(1 + 2)"],
        is_ordered: true,
    },
    Kind {
        sql: "VARCHAR(10) COLLATE NOCASE",
        values: &["=\'abc\'", "=\'ABC\'", "=\'longer than ten\'"],
        defaults: &["'x'"],
        is_ordered: true,
    },
    Kind {
        sql: "DECIMAL(10,2)",
        values: &["=12.5", "='12.50'", "=1e30"],
        defaults: &["0.00"],
        is_ordered: true,
    },
    Kind {
        sql: "BOOLEAN",
        values: &["=1", "=0", "='true'"],
        defaults: &["TRUE", "false"],
        is_ordered: true,
    },
    Kind {
        sql: "DATETIME",
        values: &["='2026-12-12 10:11:12'", "=1765500000", "=1765500000.5"],
        defaults: &["(datetime('now'))"],
        is_ordered: true,
    },
    Kind {
        sql: "unsigned big int",
        values: &["=1", "=18446744073709551615"],
        defaults: &["0"],
        is_ordered: true,
    },
];
const STRICT: &[Kind] = &[
    Kind {
        sql: "INTEGER",
        values: &["=0", "=-5", "=9223372036854775807"],
        defaults: &["7"],
        is_ordered: true,
    },
    Kind {
        sql: "TEXT",
        values: &["='1'", "='it''s'", "=''"],
        defaults: &["'new'"],
        is_ordered: true,
    },
    Kind {
        sql: "REAL",
        values: &["=1", "=0.1"],
        defaults: &["0.1"],
        is_ordered: true,
    },
    Kind {
        sql: "ANY",
        values: MIXED,
        defaults: &["1"],
        is_ordered: true,
    },
    Kind {
        sql: "BLOB",
        values: &["=X'00'", "=X''"],
        defaults: &[],
        is_ordered: true,
    },
];

pub async fn make(maker: &mut Maker<'_>) {
    for _ in 0..2 + maker.rng.below(5) {
        make_table(maker).await;
    }
    make_others(maker).await;
    triggers::make(maker, KINDS).await;
}

async fn make_table(maker: &mut Maker<'_>) {
    let name = maker.name();
    let is_strict = maker.rng.chance(15);
    let kinds = if is_strict { STRICT } else { KINDS };
    let mut columns = Vec::new();
    let mut parts = Vec::new();
    let mut lasts = Vec::new();
    let mut key = String::new();
    let mut key_type = "INTEGER";
    let mut has_rowid = true;
    let way = maker.rng.below(6);
    if way > 0 {
        key = maker.name();
        let quoted = maker.quote(&key);
        let (is_given, place) = match way {
            1 => {
                key_type = "TEXT";
                parts.push(format!("{quoted} TEXT NOT NULL PRIMARY KEY"));
                has_rowid = maker.rng.chance(40);
                (false, 1)
            }
            2 => {
                parts.push(format!("{quoted} INTEGER PRIMARY KEY AUTOINCREMENT"));
                (true, 0)
            }
            // (an INT key is not the rowid: it takes NULL and any value)
            3 if !is_strict => {
                parts.push(format!("{quoted} INT PRIMARY KEY"));
                (false, 0)
            }
            _ => {
                parts.push(format!("{quoted} INTEGER PRIMARY KEY"));
                (true, 0)
            }
        };
        columns.push(MadeColumn {
            name: key.clone(),
            kind: &kinds[place],
            is_nullable: false,
            is_given,
        });
    }
    for _ in 0..1 + maker.rng.below(6) {
        let column = maker.name();
        let kind = maker.rng.pick(kinds);
        let is_nullable = maker.rng.chance(65);
        let mut words = String::new();
        if !is_nullable {
            words.push_str(" NOT NULL");
        }
        if !kind.defaults.is_empty() && maker.rng.chance(40) {
            words.push_str(&format!(" DEFAULT {}", maker.rng.pick(kind.defaults)));
        }
        if maker.rng.chance(8) {
            words.push_str(&format!(" CHECK ({} IS NOT 'never')", maker.quote(&column)));
        }
        if maker.rng.chance(6) {
            words.push_str(" UNIQUE ON CONFLICT IGNORE");
        }
        if maker.rng.chance(8) {
            words.push_str(" /* a comment, with ) and ' */");
        }
        parts.push(format!("{} {}{words}", maker.quote(&column), kind.sql));
        columns.push(MadeColumn {
            name: column,
            kind,
            is_nullable,
            is_given: false,
        });
    }
    if maker.rng.chance(30) {
        let of = maker.quote(&columns[columns.len() - 1].name);
        let generated = maker.name();
        let kept = if maker.rng.chance(50) {
            "STORED"
        } else {
            "VIRTUAL"
        };
        let sql_type = if is_strict { "TEXT" } else { "" };
        parts.push(format!(
            "{} {sql_type} AS (typeof({of}) || ' it''s') {kept}",
            maker.quote(&generated)
        ));
        columns.push(MadeColumn {
            name: generated,
            kind: &kinds[1],
            is_nullable: true,
            is_given: true,
        });
    }
    if maker.rng.chance(45) {
        let (other, other_key, other_type) = match maker.rng.chance(60) && !maker.tables.is_empty()
        {
            true => {
                let place = maker.rng.below(maker.tables.len());
                let table = &maker.tables[place];
                (table.name.clone(), table.key.clone(), table.key_type)
            }
            false => (name.clone(), key.clone(), key_type),
        };
        if !other_key.is_empty() {
            let column = maker.name();
            let rule = *maker.rng.pick(&[
                "",
                " ON DELETE CASCADE",
                " ON DELETE SET NULL ON UPDATE CASCADE",
                " DEFERRABLE INITIALLY DEFERRED",
            ]);
            parts.push(format!(
                "{} {other_type} REFERENCES {} ({}){rule}",
                maker.quote(&column),
                maker.quote(&other),
                maker.quote(&other_key)
            ));
            let kind = &kinds[usize::from(other_type == "TEXT")];
            columns.push(MadeColumn {
                name: column,
                kind,
                is_nullable: true,
                is_given: false,
            });
        }
    }
    if maker.rng.chance(15) {
        let of = maker.rng.below(columns.len());
        let one = maker.quote(&columns[of].name);
        let constraint = maker.name();
        lasts.push(format!(
            "CONSTRAINT {} UNIQUE ({one})",
            maker.quote(&constraint)
        ));
    }
    parts.extend(lasts);
    let mut options = Vec::new();
    if !has_rowid {
        options.push("WITHOUT ROWID");
    }
    if is_strict {
        options.push("STRICT");
    }
    let sql = format!(
        "CREATE TABLE {} (\n  {}\n) {}",
        maker.quote(&name),
        parts.join(",\n  "),
        options.join(", ")
    );
    if !maker.run(&sql).await {
        return;
    }
    let table = MadeTable {
        name,
        columns,
        key,
        key_type,
        has_trigger: false,
        can_roll_back: true,
    };
    maker.fill(&table).await;
    maker.tables.push(table);
}

async fn make_others(maker: &mut Maker<'_>) {
    if maker.tables.is_empty() {
        return;
    }
    for _ in 0..maker.rng.below(5) {
        let place = maker.rng.below(maker.tables.len());
        let (table, column, second) = {
            let table = &maker.tables[place];
            let column = &table.columns[maker.rng.below(table.columns.len())];
            let second = &table.columns[maker.rng.below(table.columns.len())];
            (
                maker.quote(&table.name),
                maker.quote(&column.name),
                maker.quote(&second.name),
            )
        };
        let name = maker.name();
        let name = maker.quote(&name);
        let sql = match maker.rng.below(6) {
            0 => format!("CREATE INDEX {name} ON {table} ({column} DESC, {second} COLLATE NOCASE)"),
            1 => format!("CREATE INDEX {name} ON {table} (lower({column})) WHERE {second} IS NOT NULL"),
            2 => format!("CREATE UNIQUE INDEX {name} ON {table} ({column}, {second})"),
            3 => format!("CREATE VIEW {name} (\"the value\") AS SELECT {column} FROM {table} -- a view"),
            4 => format!("CREATE VIEW {name} AS SELECT a.{column} AS x, count(*) AS n FROM {table} a GROUP BY 1"),
            _ => {
                if !maker.run("CREATE TABLE IF NOT EXISTS \"the log\" (\nid INTEGER PRIMARY KEY,\nwhat TEXT\n)").await {
                    continue;
                }
                maker.has_log = true;
                let when = *maker.rng.pick(&["AFTER INSERT", "AFTER UPDATE", "BEFORE DELETE"]);
                maker.tables[place].has_trigger = true;
                format!("CREATE TRIGGER {name} {when} ON {table} BEGIN INSERT INTO \"the log\" (what) VALUES ('it''s; done'); END")
            }
        };
        maker.run(&sql).await;
    }
}
