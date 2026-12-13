// Bismillah
//
// random_database/mysql.rs - Ozden DB v0.4
// What a random database of MySQL is made of.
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
    "0x41",
    "a;b -- c",
    "\t",
    "%_",
];

const KINDS: &[Kind] = &[
    Kind {
        sql: "INT",
        values: &["0", "-5", "2147483647", "42"],
        defaults: &["7", "'-1'"],
        is_ordered: true,
    },
    Kind {
        sql: "INT UNSIGNED",
        values: &["0", "4294967295"],
        defaults: &["1"],
        is_ordered: true,
    },
    Kind {
        sql: "TINYINT(1)",
        values: &["0", "1", "-128"],
        defaults: &["0"],
        is_ordered: true,
    },
    Kind {
        sql: "BIGINT",
        values: &["-9223372036854775808", "9007199254740993"],
        defaults: &["9007199254740993"],
        is_ordered: true,
    },
    Kind {
        sql: "BIGINT UNSIGNED",
        values: &["18446744073709551615"],
        defaults: &["18446744073709551615"],
        is_ordered: true,
    },
    Kind {
        sql: "DECIMAL(12,3)",
        values: &["0.1", "-123456789.123", "5"],
        defaults: &["1.250"],
        is_ordered: true,
    },
    Kind {
        sql: "DECIMAL(60,30)",
        values: &["123456789012345678901234567890.123456789012345678901234567891"],
        defaults: &["0.000000000000000000000000000001"],
        is_ordered: true,
    },
    Kind {
        sql: "FLOAT",
        values: &["1.2345679", "16777216", "3.4e38", "-0.1"],
        defaults: &["1.2345679", "0.1"],
        is_ordered: false,
    },
    Kind {
        sql: "DOUBLE",
        values: &[
            "0.1",
            "1.7976931348623157e308",
            "2.5e-10",
            "123456.789012345",
        ],
        defaults: &["0.1", "1e100"],
        is_ordered: false,
    },
    Kind {
        sql: "VARCHAR(40)",
        values: TEXTS,
        defaults: &["''", "'new'", "'it''s \\\\ \\\"q\\\"'", "'ğ'"],
        is_ordered: true,
    },
    Kind {
        sql: "VARCHAR(60) COLLATE utf8mb4_bin",
        values: TEXTS,
        defaults: &["'A'"],
        is_ordered: true,
    },
    Kind {
        sql: "VARCHAR(30) CHARACTER SET latin1",
        values: &["café", "ß", ""],
        defaults: &["'é'"],
        is_ordered: true,
    },
    Kind {
        sql: "VARCHAR(30) CHARACTER SET utf8mb3",
        values: &["日本", "ğ"],
        defaults: &["'x'"],
        is_ordered: true,
    },
    Kind {
        sql: "CHAR(6)",
        values: &["ab", "", "123456"],
        defaults: &["'a'"],
        is_ordered: true,
    },
    Kind {
        sql: "TEXT",
        values: TEXTS,
        defaults: &["('a (b')", "(concat('a', 'b'))"],
        is_ordered: false,
    },
    Kind {
        sql: "LONGTEXT",
        values: &["=REPEAT('uzun metin ', 9000)", "kısa"],
        defaults: &[],
        is_ordered: false,
    },
    Kind {
        sql: "ENUM('new','It''s','a,b','Ğ')",
        values: &["new", "It's", "a,b", "Ğ"],
        defaults: &["'new'", "'a,b'"],
        is_ordered: true,
    },
    Kind {
        sql: "SET('x','y','z z')",
        values: &["", "x,z z", "y"],
        defaults: &["'x,y'"],
        is_ordered: true,
    },
    Kind {
        sql: "DATE",
        values: &["2026-12-12", "1000-01-01", "9999-12-31"],
        defaults: &["'2026-01-31'", "(curdate())"],
        is_ordered: true,
    },
    Kind {
        sql: "DATETIME(3)",
        values: &["2026-12-12 10:11:12.123", "1000-01-01 00:00:00"],
        defaults: &[
            "CURRENT_TIMESTAMP(3)",
            "CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3)",
            "'2026-01-01 00:00:00.500'",
        ],
        is_ordered: true,
    },
    Kind {
        sql: "DATETIME",
        values: &["2026-03-29 03:30:00"],
        defaults: &["CURRENT_TIMESTAMP"],
        is_ordered: true,
    },
    Kind {
        sql: "TIMESTAMP",
        values: &["2026-12-12 10:11:12", "1970-01-02 00:00:01"],
        defaults: &["CURRENT_TIMESTAMP", "'2026-01-01 00:00:00'"],
        is_ordered: true,
    },
    Kind {
        sql: "TIME(6)",
        values: &["-838:59:59", "10:11:12.000001"],
        defaults: &["'00:00:01'"],
        is_ordered: true,
    },
    Kind {
        sql: "YEAR",
        values: &["2026", "1901"],
        defaults: &["2026"],
        is_ordered: true,
    },
    Kind {
        sql: "JSON",
        values: &[
            "{\"a\": [1, 2.5, null], \"ğ\": \"\\\"q\\\"\"}",
            "[]",
            "\"text\"",
            "12",
            "{\"n\": 9007199254740993}",
        ],
        defaults: &["(json_array())"],
        is_ordered: false,
    },
    Kind {
        sql: "BLOB",
        values: &["=X'00FF10'", "=X''", "=REPEAT(X'AB', 70000)"],
        defaults: &["(X'4142')"],
        is_ordered: false,
    },
    Kind {
        sql: "BINARY(4)",
        values: &["=X'00000000'", "=X'41'", "=X'FFFFFFFF'"],
        defaults: &["'ab'", "0x00FF"],
        is_ordered: true,
    },
    Kind {
        sql: "VARBINARY(20)",
        values: &["=X'00FF'", "=X'C3'", "=X''"],
        defaults: &["'\\\\'", "0xC3"],
        is_ordered: true,
    },
    Kind {
        sql: "BIT(5)",
        values: &["=b'10101'", "=b'0'"],
        defaults: &["b'101'"],
        is_ordered: true,
    },
    Kind {
        sql: "POINT",
        values: &["=ST_GeomFromText('POINT(1 2.5)')"],
        defaults: &[],
        is_ordered: false,
    },
    Kind {
        sql: "GEOMETRY SRID 4326",
        values: &["=ST_GeomFromText('LINESTRING(1 2,3 4)', 4326)"],
        defaults: &[],
        is_ordered: false,
    },
];

const COMMENTS: &[&str] = &[
    "it's",
    "back\\slash",
    "a \"b\" `c`",
    "two\nlines",
    "ğ; -- no",
];

pub async fn make(maker: &mut Maker<'_>) {
    for _ in 0..2 + maker.rng.below(4) {
        make_table(maker).await;
    }
    make_others(maker).await;
    triggers::make(maker, KINDS).await;
}

/// The words after the type of a column; what it can not have at once is refused by the server
fn words_of(maker: &mut Maker<'_>, kind: &Kind, is_nullable: bool) -> String {
    let mut words = String::new();
    if !is_nullable {
        words.push_str(" NOT NULL");
    } else if kind.sql == "TIMESTAMP" {
        words.push_str(" NULL");
    }
    if !kind.defaults.is_empty() && maker.rng.chance(45) {
        words.push_str(&format!(" DEFAULT {}", maker.rng.pick(kind.defaults)));
    }
    if maker.rng.chance(6) {
        words.push_str(" INVISIBLE");
    }
    if maker.rng.chance(20) {
        let comment = text("mysql", maker.rng.pick(COMMENTS));
        words.push_str(&format!(" COMMENT {comment}"));
    }
    words
}

async fn make_table(maker: &mut Maker<'_>) {
    let name = maker.name();
    let mut columns = Vec::new();
    let mut parts = Vec::new();
    let mut key = String::new();
    let mut key_type = "INT";
    match maker.rng.below(5) {
        0 => {}
        1 => {
            key = maker.name();
            key_type = "VARCHAR(40)";
            parts.push(format!("{} VARCHAR(40) NOT NULL", maker.quote(&key)));
            parts.push(format!("PRIMARY KEY ({})", maker.quote(&key)));
            let kind = KINDS.iter().find(|kind| kind.sql == key_type).unwrap();
            columns.push(MadeColumn {
                name: key.clone(),
                kind,
                is_nullable: false,
                is_given: false,
            });
        }
        _ => {
            key = maker.name();
            parts.push(format!(
                "{} INT NOT NULL AUTO_INCREMENT PRIMARY KEY",
                maker.quote(&key)
            ));
            columns.push(MadeColumn {
                name: key.clone(),
                kind: &KINDS[0],
                is_nullable: false,
                is_given: true,
            });
        }
    }
    for _ in 0..1 + maker.rng.below(7) {
        let column = maker.name();
        let kind = maker.rng.pick(KINDS);
        let is_nullable = maker.rng.chance(60);
        let words = words_of(maker, kind, is_nullable);
        parts.push(format!("{} {}{words}", maker.quote(&column), kind.sql));
        columns.push(MadeColumn {
            name: column,
            kind,
            is_nullable,
            is_given: false,
        });
    }
    add_generated(maker, &mut columns, &mut parts);
    add_keys(maker, &columns, &mut parts);
    let parent = (!maker.tables.is_empty() && maker.rng.chance(55))
        .then(|| maker.rng.below(maker.tables.len()));
    let mut points_at = None;
    if let Some(parent) = parent.map(|place| &maker.tables[place]) {
        points_at = (!parent.key.is_empty())
            .then(|| (parent.name.clone(), parent.key.clone(), parent.key_type));
    } else if !key.is_empty() && maker.rng.chance(40) {
        points_at = Some((name.clone(), key.clone(), key_type));
    }
    let is_inner = points_at.is_some();
    if let Some((other, other_key, other_type)) = points_at {
        let column = maker.name();
        let rule = *maker.rng.pick(&[
            "",
            " ON DELETE CASCADE",
            " ON DELETE SET NULL ON UPDATE CASCADE",
            " ON DELETE RESTRICT",
        ]);
        let quoted = maker.quote(&column);
        parts.push(format!("{quoted} {other_type}"));
        parts.push(format!(
            "FOREIGN KEY ({quoted}) REFERENCES {} ({}){rule}",
            maker.quote(&other),
            maker.quote(&other_key)
        ));
        let kind = KINDS.iter().find(|kind| kind.sql == other_type).unwrap();
        columns.push(MadeColumn {
            name: column,
            kind,
            is_nullable: true,
            is_given: false,
        });
    }
    let mut options = String::new();
    if !is_inner && maker.rng.chance(12) {
        options.push_str(" ENGINE=MyISAM");
    }
    if maker.rng.chance(20) {
        options.push_str(" AUTO_INCREMENT=1000");
    }
    if maker.rng.chance(20) {
        options.push_str(" DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_turkish_ci");
    }
    if maker.rng.chance(20) {
        options.push_str(&format!(
            " COMMENT={}",
            text("mysql", maker.rng.pick(COMMENTS))
        ));
    }
    if !is_inner && key_type == "INT" && !key.is_empty() && maker.rng.chance(12) {
        options.push_str(&format!(
            " PARTITION BY HASH ({}) PARTITIONS 3",
            maker.quote(&key)
        ));
    }
    let sql = format!(
        "CREATE TABLE {} (\n  {}\n){options}",
        maker.quote(&name),
        parts.join(",\n  ")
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
        can_roll_back: !options.contains("MyISAM"),
    };
    maker.fill(&table).await;
    maker.tables.push(table);
}

fn add_generated(maker: &mut Maker<'_>, columns: &mut Vec<MadeColumn>, parts: &mut Vec<String>) {
    if !maker.rng.chance(35) {
        return;
    }
    let of = maker.rng.below(columns.len());
    if columns[of].name.is_empty() || parts[0].contains("AUTO_INCREMENT") && of == 0 {
        return;
    }
    let source = maker.quote(&columns[of].name);
    let expression = match columns[of].kind.sql {
        sql if sql.contains("CHAR") => format!("concat({source}, ' it''s \\\\')"),
        sql if sql.contains("INT") || sql.starts_with("DECIMAL") => format!("{source} / 3"),
        _ => format!("ifnull(length({source}), 0)"),
    };
    let kept = if maker.rng.chance(50) {
        "STORED"
    } else {
        "VIRTUAL"
    };
    let name = maker.name();
    parts.push(format!(
        "{} VARCHAR(80) GENERATED ALWAYS AS ({expression}) {kept}",
        maker.quote(&name)
    ));
    columns.push(MadeColumn {
        name,
        kind: &KINDS[9],
        is_nullable: true,
        is_given: true,
    });
}

fn add_keys(maker: &mut Maker<'_>, columns: &[MadeColumn], parts: &mut Vec<String>) {
    for _ in 0..maker.rng.below(3) {
        let column = &columns[maker.rng.below(columns.len())];
        let quoted = maker.quote(&column.name);
        let name = maker.name();
        let name = maker.quote(&name);
        let is_text = column.kind.sql.contains("TEXT") || column.kind.sql.contains("CHAR");
        parts.push(match maker.rng.below(6) {
            0 if column.kind.is_ordered => format!("UNIQUE KEY {name} ({quoted})"),
            1 if is_text => format!("KEY {name} ({quoted}(3) DESC)"),
            2 if is_text => format!("FULLTEXT KEY {name} ({quoted})"),
            3 if column.kind.is_ordered => {
                format!("KEY {name} ({quoted}) INVISIBLE COMMENT 'it''s'")
            }
            4 if is_text => format!("KEY {name} ((lower(left({quoted}, 5))))"),
            5 => format!("CONSTRAINT {name} CHECK ({quoted} IS NULL OR length({quoted}) >= 0)"),
            _ if column.kind.is_ordered => {
                let second = &columns[maker.rng.below(columns.len())];
                if !second.kind.is_ordered || second.name == column.name {
                    format!("KEY {name} ({quoted})")
                } else {
                    format!("KEY {name} ({quoted}, {} DESC)", maker.quote(&second.name))
                }
            }
            _ => continue,
        });
    }
}

async fn make_others(maker: &mut Maker<'_>) {
    if maker.tables.is_empty() {
        return;
    }
    for _ in 0..maker.rng.below(3) {
        let place = maker.rng.below(maker.tables.len());
        let (table, column) = {
            let table = &maker.tables[place];
            let column = &table.columns[maker.rng.below(table.columns.len())];
            (maker.quote(&table.name), maker.quote(&column.name))
        };
        let name = maker.name();
        let view = maker.quote(&name);
        maker.run(&format!("CREATE VIEW {view} AS SELECT {column} AS `the value`, 'it''s \\\\' AS t FROM {table} WHERE {column} IS NOT NULL")).await;
        if maker.rng.chance(40) {
            let name = maker.name();
            let upper = maker.quote(&name);
            maker
                .run(&format!(
                    "CREATE VIEW {upper} AS SELECT count(*) AS n FROM {view}"
                ))
                .await;
        }
    }
    if maker.rng.chance(40) {
        let place = maker.rng.below(maker.tables.len());
        let table = maker.quote(&maker.tables[place].name);
        let name = maker.name();
        let log = maker.quote("the log");
        let made = maker.run(&format!("CREATE TABLE IF NOT EXISTS {log} (id INT AUTO_INCREMENT PRIMARY KEY, what VARCHAR(80))")).await;
        maker.has_log |= made;
        let when = *maker
            .rng
            .pick(&["AFTER INSERT", "AFTER UPDATE", "BEFORE DELETE"]);
        let trigger = format!("CREATE TRIGGER {} {when} ON {table} FOR EACH ROW BEGIN INSERT INTO {log} (what) VALUES ('it''s; done'); SET @n = 1; END", maker.quote(&name));
        if made && maker.run(&trigger).await {
            maker.tables[place].has_trigger = true;
        }
    }
    if maker.rng.chance(30) {
        let name = maker.name();
        let name = maker.quote(&name);
        maker.run(&format!("CREATE FUNCTION {name}(a INT, b VARCHAR(20)) RETURNS VARCHAR(80) DETERMINISTIC COMMENT 'it''s' RETURN concat(a, ' \\\\ ', b)")).await;
    }
    if maker.rng.chance(30) {
        let name = maker.name();
        let name = maker.quote(&name);
        maker.run(&format!("CREATE PROCEDURE {name}(IN a INT, OUT b INT) BEGIN DECLARE c INT DEFAULT 1; IF a > c THEN SET b = a; ELSE SET b = c; END IF; END")).await;
    }
}
