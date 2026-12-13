// Bismillah
//
// random_database/postgres.rs - Ozden DB v0.4
// What a random schema of PostgreSQL is made of.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::{text, Kind, MadeColumn, MadeTable, Maker};
use crate::triggers;

const TEXTS: &[&str] = &[
    "Ada",
    "",
    " spaces ",
    "it's",
    "back\\slash \\n",
    "line\nbreak\r\n",
    "ÇĞİŞ 日本 😀",
    "NULL",
    "\\N",
    "a;b -- c",
    "$$",
    "\t",
];

const KINDS: &[Kind] = &[
    Kind {
        sql: "integer",
        values: &["0", "-5", "2147483647"],
        defaults: &["7", "(1 + 2)"],
        is_ordered: true,
    },
    Kind {
        sql: "smallint",
        values: &["1", "-32768"],
        defaults: &["1"],
        is_ordered: true,
    },
    Kind {
        sql: "bigint",
        values: &["-9223372036854775808", "9007199254740993"],
        defaults: &["9007199254740993"],
        is_ordered: true,
    },
    Kind {
        sql: "numeric",
        values: &["0.10", "123456789012345678901234567890.123456789", "NaN"],
        defaults: &["1.50"],
        is_ordered: true,
    },
    Kind {
        sql: "numeric(12,3)",
        values: &["0.1", "-123456789.123"],
        defaults: &["1.250"],
        is_ordered: true,
    },
    Kind {
        sql: "real",
        values: &["1.2345679", "16777216", "3.4e38"],
        defaults: &["0.1"],
        is_ordered: true,
    },
    Kind {
        sql: "double precision",
        values: &["0.1", "-0", "Infinity", "2.5e-10"],
        defaults: &["0.1"],
        is_ordered: true,
    },
    Kind {
        sql: "text",
        values: TEXTS,
        defaults: &[
            "''",
            "'new'",
            "'it''s \\ \"q\"'",
            "E'line\\nbreak'",
            "now()::text",
            "CURRENT_USER",
        ],
        is_ordered: true,
    },
    Kind {
        sql: "text COLLATE \"C\"",
        values: TEXTS,
        defaults: &["'A'"],
        is_ordered: true,
    },
    Kind {
        sql: "varchar(40)",
        values: &["Ada", "it's", "ğ"],
        defaults: &["'new'"],
        is_ordered: true,
    },
    Kind {
        sql: "character(6)",
        values: &["ab", "123456"],
        defaults: &["'a'"],
        is_ordered: true,
    },
    Kind {
        sql: "boolean",
        values: &["true", "f"],
        defaults: &["false"],
        is_ordered: true,
    },
    Kind {
        sql: "date",
        values: &["2026-12-12", "infinity", "0044-03-15 BC"],
        defaults: &["'2026-01-31'", "CURRENT_DATE"],
        is_ordered: true,
    },
    Kind {
        sql: "time(3) without time zone",
        values: &["10:11:12.123", "24:00:00"],
        defaults: &["'00:00:01'"],
        is_ordered: true,
    },
    Kind {
        sql: "time with time zone",
        values: &["10:11:12+03"],
        defaults: &["'00:00:01+00'"],
        is_ordered: true,
    },
    Kind {
        sql: "timestamp without time zone",
        values: &["2026-12-12 10:11:12.123456", "-infinity"],
        defaults: &["'2026-01-01 00:00:00'"],
        is_ordered: true,
    },
    Kind {
        sql: "timestamp with time zone",
        values: &["2026-12-12 10:11:12+03", "1900-01-01 00:00:00+01:56"],
        defaults: &["now()", "'2026-01-01 00:00:00+00'"],
        is_ordered: true,
    },
    Kind {
        sql: "interval",
        values: &["1 year 2 mons 3 days 04:05:06", "-00:00:01"],
        defaults: &["'1 day'"],
        is_ordered: true,
    },
    Kind {
        sql: "uuid",
        values: &["a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"],
        defaults: &["gen_random_uuid()"],
        is_ordered: true,
    },
    Kind {
        sql: "json",
        values: &["{\"a\" : [1, 2.50], \"a\": 1}", "[]"],
        defaults: &["'{}'"],
        is_ordered: false,
    },
    Kind {
        sql: "jsonb",
        values: &["{\"n\": 123456789012345678901234567890.5}", "\"it's\""],
        defaults: &["'[]'"],
        is_ordered: true,
    },
    Kind {
        sql: "bytea",
        values: &["\\x00ff10", "\\x"],
        defaults: &["'\\x41'"],
        is_ordered: true,
    },
    Kind {
        sql: "integer[]",
        values: &["{1,NULL,3}", "{}", "{{1,2},{3,4}}", "[0:1]={5,6}"],
        defaults: &["'{}'", "ARRAY[1, 2]"],
        is_ordered: true,
    },
    Kind {
        sql: "text[]",
        values: &["{\"a,b\",\"q\\\"q\",NULL,\"NULL\",\"\"}"],
        defaults: &["'{new}'"],
        is_ordered: true,
    },
    Kind {
        sql: "inet",
        values: &["10.0.0.1/8", "::1"],
        defaults: &["'127.0.0.1'"],
        is_ordered: true,
    },
    Kind {
        sql: "macaddr",
        values: &["08:00:2b:01:02:03"],
        defaults: &[],
        is_ordered: true,
    },
    Kind {
        sql: "bit(4)",
        values: &["1010"],
        defaults: &["B'0001'"],
        is_ordered: true,
    },
    Kind {
        sql: "bit varying(9)",
        values: &["10101", ""],
        defaults: &["B'1'"],
        is_ordered: true,
    },
    Kind {
        sql: "int4range",
        values: &["[1,5)", "empty", "(,3)"],
        defaults: &["'[1,2)'"],
        is_ordered: true,
    },
    Kind {
        sql: "tsvector",
        values: &["'a b':1 c:2A"],
        defaults: &[],
        is_ordered: true,
    },
    Kind {
        sql: "point",
        values: &["(1.5,-2)"],
        defaults: &["'(0,0)'"],
        is_ordered: false,
    },
    Kind {
        sql: "oid",
        values: &["4294967295"],
        defaults: &[],
        is_ordered: true,
    },
    Kind {
        sql: "\"the mood\"",
        values: &["new", "It's", "a,b"],
        defaults: &["'new'"],
        is_ordered: true,
    },
    Kind {
        sql: "\"the mood\"[]",
        values: &["{new,\"a,b\"}"],
        defaults: &["'{new}'"],
        is_ordered: true,
    },
    Kind {
        sql: "\"short text\"",
        values: &["ab", "it's"],
        defaults: &["'x'"],
        is_ordered: true,
    },
    Kind {
        sql: "\"the pair\"",
        values: &["(1,\"a,b\")", "(,)"],
        defaults: &[],
        is_ordered: true,
    },
];
/// What the types of the schema need before the tables
const OWN_TYPES: &[&str] = &[
    "CREATE TYPE \"the mood\" AS ENUM ('new', 'It''s', 'a,b')",
    "CREATE DOMAIN \"short text\" AS varchar(8) DEFAULT 'dom' CHECK (VALUE <> 'never')",
    "CREATE TYPE \"the pair\" AS (n integer, \"the t\" text)",
];
const COMMENTS: &[&str] = &["it's", "back\\slash", "a \"b\"", "two\nlines", "ğ; -- no"];

pub async fn make(maker: &mut Maker<'_>) {
    for sql in OWN_TYPES {
        maker.run(sql).await;
    }
    for _ in 0..2 + maker.rng.below(4) {
        make_table(maker).await;
    }
    make_others(maker).await;
    triggers::make(maker, KINDS).await;
}

async fn make_table(maker: &mut Maker<'_>) {
    let name = maker.name();
    let mut columns: Vec<MadeColumn> = Vec::new();
    let mut parts = Vec::new();
    let mut key = String::new();
    let mut key_type = "integer";
    match maker.rng.below(6) {
        0 => {}
        1 => {
            key = maker.name();
            key_type = "text";
            parts.push(format!("{} text NOT NULL PRIMARY KEY", maker.quote(&key)));
            columns.push(MadeColumn {
                name: key.clone(),
                kind: &KINDS[7],
                is_nullable: false,
                is_given: false,
            });
        }
        way => {
            key = maker.name();
            let words = match way {
                2 => "integer GENERATED ALWAYS AS IDENTITY (START 10 INCREMENT 5) PRIMARY KEY",
                3 => "integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY",
                4 => "serial PRIMARY KEY",
                _ => "serial CONSTRAINT \"the key\" PRIMARY KEY DEFERRABLE",
            };
            parts.push(format!("{} {words}", maker.quote(&key)));
            columns.push(MadeColumn {
                name: key.clone(),
                kind: &KINDS[0],
                is_nullable: false,
                is_given: true,
            });
            if words.ends_with("DEFERRABLE") {
                // (no foreign key points at a key that is checked later)
                key.clear();
            }
        }
    }
    for _ in 0..1 + maker.rng.below(7) {
        let column = maker.name();
        let kind = maker.rng.pick(KINDS);
        let is_nullable = maker.rng.chance(60);
        let mut words = String::new();
        if !kind.defaults.is_empty() && maker.rng.chance(45) {
            words.push_str(&format!(" DEFAULT {}", maker.rng.pick(kind.defaults)));
        }
        if !is_nullable {
            words.push_str(" NOT NULL");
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
        let of = columns.last().unwrap();
        let source = maker.quote(&of.name);
        let expression = if of.kind.sql.contains("text") || of.kind.sql.contains("char") {
            format!("length({source}) + 1")
        } else {
            format!("CASE WHEN {source} IS NULL THEN 0 ELSE 1 END")
        };
        let generated = maker.name();
        parts.push(format!(
            "{} integer GENERATED ALWAYS AS ({expression}) STORED",
            maker.quote(&generated)
        ));
        columns.push(MadeColumn {
            name: generated,
            kind: &KINDS[0],
            is_nullable: true,
            is_given: true,
        });
    }
    for _ in 0..maker.rng.below(3) {
        let of = maker.rng.below(columns.len());
        let column = maker.quote(&columns[of].name);
        let constraint = maker.name();
        let constraint = maker.quote(&constraint);
        parts.push(match maker.rng.below(3) {
            0 => format!("CONSTRAINT {constraint} UNIQUE ({column})"),
            1 => format!("CONSTRAINT {constraint} UNIQUE ({column}) DEFERRABLE INITIALLY DEFERRED"),
            _ => format!("CONSTRAINT {constraint} CHECK ({column} IS NULL OR {column}::text <> 'it''s never')"),
        });
    }
    if maker.rng.chance(50) {
        let (other, other_key, other_type) = match maker.rng.chance(65) && !maker.tables.is_empty()
        {
            true => {
                let table = &maker.tables[maker.rng.below(maker.tables.len())];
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
            let kind = &KINDS[if other_type == "text" { 7 } else { 0 }];
            columns.push(MadeColumn {
                name: column,
                kind,
                is_nullable: true,
                is_given: false,
            });
        }
    }
    let unlogged = if maker.rng.chance(8) { "UNLOGGED " } else { "" };
    let options = if maker.rng.chance(12) {
        " WITH (fillfactor = 70)"
    } else {
        ""
    };
    let quoted = maker.quote(&name);
    if !maker
        .run(&format!(
            "CREATE {unlogged}TABLE {quoted} (\n  {}\n){options}",
            parts.join(",\n  ")
        ))
        .await
    {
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
    if maker.rng.chance(25) {
        let comment = text("postgres", maker.rng.pick(COMMENTS));
        maker
            .run(&format!("COMMENT ON TABLE {quoted} IS {comment}"))
            .await;
    }
    if maker.rng.chance(35) {
        let of = maker.rng.below(table.columns.len());
        let column = maker.quote(&table.columns[of].name);
        let comment = text("postgres", maker.rng.pick(COMMENTS));
        maker
            .run(&format!("COMMENT ON COLUMN {quoted}.{column} IS {comment}"))
            .await;
    }
    maker.tables.push(table);
}

async fn make_others(maker: &mut Maker<'_>) {
    if maker.tables.is_empty() {
        return;
    }
    for _ in 0..maker.rng.below(6) {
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
        let sql = match maker.rng.below(9) {
            0 => format!("CREATE INDEX {name} ON {table} ({column} DESC NULLS LAST) INCLUDE ({second})"),
            1 => format!("CREATE INDEX {name} ON {table} (({column}::text)) WHERE {second} IS NOT NULL"),
            2 => format!("CREATE UNIQUE INDEX {name} ON {table} ({column}, {second})"),
            3 => format!("CREATE INDEX {name} ON {table} USING hash ({column})"),
            4 => format!("CREATE VIEW {name} (\"the value\") AS SELECT {column} FROM {table} WHERE {column} IS NOT NULL"),
            5 => format!("CREATE MATERIALIZED VIEW {name} AS SELECT {column}::text AS x, count(*) AS n FROM {table} GROUP BY 1"),
            6 => format!("CREATE STATISTICS {name} ON {column}, {second} FROM {table}"),
            7 => format!("CREATE SEQUENCE {name} INCREMENT -2 MAXVALUE 100 START 50 CYCLE"),
            _ => {
                if !make_log(maker).await {
                    continue;
                }
                maker.has_log = true;
                let when = *maker.rng.pick(&["AFTER INSERT", "AFTER UPDATE", "BEFORE DELETE"]);
                maker.tables[place].has_trigger = true;
                format!("CREATE TRIGGER {name} {when} ON {table} FOR EACH ROW EXECUTE FUNCTION \"write log\"('it''s')")
            }
        };
        maker.run(&sql).await;
    }
    if maker.rng.chance(40) {
        make_partitions(maker).await;
    }
}

async fn make_log(maker: &mut Maker<'_>) -> bool {
    maker.run("CREATE TABLE IF NOT EXISTS \"the log\" (id serial PRIMARY KEY, what text)").await
        && maker
            .run("CREATE OR REPLACE FUNCTION \"write log\"() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN INSERT INTO \"the log\" (what) VALUES (TG_ARGV[0]); IF TG_OP = 'DELETE' THEN RETURN OLD; END IF; RETURN NEW; END $$")
            .await
}

async fn make_partitions(maker: &mut Maker<'_>) {
    let name = maker.name();
    let quoted = maker.quote(&name);
    let part = |word: &str| maker.quote(&format!("{name} {word}"));
    let (low, high, rest) = (part("low"), part("high"), part("rest"));
    let way = maker.rng.below(2);
    let statements = [
        format!("CREATE TABLE {quoted} (\"part id\" integer NOT NULL, \"the day\" date DEFAULT '2026-01-01', \"part note\" text) PARTITION BY RANGE (\"part id\")"),
        format!("CREATE TABLE {low} PARTITION OF {quoted} FOR VALUES FROM (MINVALUE) TO (10)"),
        if way == 0 {
            format!("CREATE TABLE {high} PARTITION OF {quoted} FOR VALUES FROM (10) TO (20) PARTITION BY LIST (\"part note\")")
        } else {
            format!("CREATE TABLE {high} (\"part note\" text DEFAULT 'own', \"part id\" integer NOT NULL, \"the day\" date)")
        },
        if way == 0 {
            format!("CREATE TABLE {rest} PARTITION OF {high} DEFAULT")
        } else {
            format!("ALTER TABLE {quoted} ATTACH PARTITION {high} FOR VALUES FROM (10) TO (20)")
        },
        format!("ALTER TABLE {quoted} ADD PRIMARY KEY (\"part id\")"),
        format!("CREATE INDEX ON {quoted} (\"the day\")"),
        // (a partition may have keys of its own)
        format!("CREATE UNIQUE INDEX ON {low} (\"part id\", \"part note\")"),
        format!("ALTER TABLE {low} ADD CHECK (\"part id\" > -100 OR \"the day\" IS NULL)"),
        format!("INSERT INTO {quoted} (\"part id\", \"part note\") VALUES (1, 'it''s'), (11, NULL), (12, 'x')"),
    ];
    for sql in statements {
        maker.run(&sql).await;
    }
    // (a key holds every column the partitions are made by: the one by its note gets none)
    let key = if way == 0 { "" } else { "part id" };
    let column = |name: &str, kind_name: &str, is_nullable| MadeColumn {
        name: name.to_string(),
        kind: KINDS.iter().find(|kind| kind.sql == kind_name).unwrap(),
        is_nullable,
        is_given: false,
    };
    maker.tables.push(MadeTable {
        name,
        columns: vec![
            column("part id", "integer", false),
            column("the day", "date", true),
            column("part note", "text", true),
        ],
        key: key.to_string(),
        key_type: "integer",
        has_trigger: false,
        can_roll_back: true,
    });
}
