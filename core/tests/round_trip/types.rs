// Bismillah
//
// types.rs - Ozden DB v0.4
// WHAT THE TABLE OF round_trip IS MADE OF: every type of a column of the three kinds, each with the values that are
// easiest to lose (the ends of its range, its last digit, a zero, an empty text, a quote, a line break, a letter out of
// ASCII), and the texts a person or a file may write into any column. A new type or a new value goes here: every path
// of main.rs takes it by itself.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

/// What a column keeps: how judge.rs compares a text with what the column holds of it
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// A whole number or a decimal one: every digit counts
    Number,
    /// The nearest FLOAT (32 bits) or DOUBLE (64 bits) is the value
    Single,
    Double,
    /// A number of SQLite in a column that turns texts into numbers: whole, or the nearest DOUBLE
    Loose,
    Date,
    DateTime,
    /// A date and a time with a zone, kept as a moment
    Moment,
    Time,
    TimeWithZone,
    Text,
    /// CHAR: the spaces at its end are not a part of it
    PaddedText,
    Json,
    /// Bytes written as 0x and their hex, or as letters; those of PostgreSQL as \\x and their hex too
    Bytes,
    Bytea,
    /// A bit field of MySQL: a number
    Bits,
    Money,
    Interval,
    /// A shape of MySQL: not written by the page
    Shape,
    Choice,
    Set,
    Bool,
    /// Another type (an array, a range, an address, no type at all): its text must be the same
    Other,
}

pub struct TypeCase {
    /// The type as CREATE TABLE writes it
    pub sql: &'static str,
    pub form: Form,
    /// Expressions of SQL
    pub values: Vec<&'static str>,
    /// What comes after the columns in CREATE TABLE ("STRICT")
    pub suffix: &'static str,
}

fn case(sql: &'static str, form: Form, values: &[&'static str]) -> TypeCase {
    TypeCase {
        sql,
        form,
        values: values.to_vec(),
        suffix: "",
    }
}

const MYSQL_TEXTS: &[&str] = &[
    "''",
    "' a '",
    "'a  '",
    "'NULL'",
    "'null'",
    "'\\\\N'",
    "'0012'",
    "'1e3'",
    "'it''s \"q\" `b` ; -- x /* y */'",
    "'a\\nb'",
    "'a\\r\\nb'",
    "'a\\rb'",
    "'a\\tb'",
    "'çĞİı😀'",
    "'a\\0b'",
    "'\\\\'",
    "'\\Z'",
    "'0x41'",
    "','",
    "'\"'",
    "'#'",
    "'$1 ? :a'",
];

pub fn mysql_types(is_mariadb: bool) -> Vec<TypeCase> {
    use Form::*;
    let mut types = vec![
        case("tinyint", Number, &["0", "-128", "127"]),
        case("tinyint unsigned", Number, &["0", "255"]),
        case("tinyint(1)", Number, &["0", "1", "-5"]),
        case("smallint", Number, &["-32768", "32767"]),
        case("mediumint unsigned", Number, &["16777215"]),
        case("int", Number, &["-2147483648", "2147483647", "0"]),
        case("int(8) unsigned zerofill", Number, &["42", "4294967295"]),
        case(
            "bigint",
            Number,
            &[
                "-9223372036854775808",
                "9007199254740993",
                "9223372036854775807",
            ],
        ),
        case("bigint unsigned", Number, &["18446744073709551615"]),
        case(
            "decimal(10,2)",
            Number,
            &["0.00", "-0.01", "99999999.99", "12.30"],
        ),
        case(
            "decimal(65,30)",
            Number,
            &[
                "12345678901234567890123456789012345.123456789012345678901234567891",
                "-0.000000000000000000000000000001",
            ],
        ),
        case("decimal(20,0)", Number, &["99999999999999999999"]),
        case(
            "float",
            Single,
            &[
                "16777216",
                "1.17549e-38",
                "3.40282e38",
                "0.1",
                "1234567.8",
                "-0e0",
            ],
        ),
        case("float(7,3)", Single, &["1234.568", "0.001"]),
        case(
            "double",
            Double,
            &[
                "0.1",
                "1.7976931348623157e308",
                "2.2250738585072014e-308",
                "0.30000000000000004",
                "123456789.12345679",
                "1e22",
                "-0e0",
                "100000000000000000000",
            ],
        ),
        case("year", Number, &["1901", "2155", "0"]),
        case(
            "date",
            Date,
            &[
                "'1000-01-01'",
                "'9999-12-31'",
                "'2024-02-29'",
                "'0000-00-00'",
                "'2026-00-00'",
            ],
        ),
        case(
            "datetime",
            DateTime,
            &[
                "'2026-12-11 23:59:59'",
                "'1000-01-01 00:00:00'",
                "'0000-00-00 00:00:00'",
            ],
        ),
        case(
            "datetime(6)",
            DateTime,
            &[
                "'2026-12-11 23:59:59.999999'",
                "'2026-01-01 00:00:00.000001'",
            ],
        ),
        case(
            "timestamp",
            DateTime,
            &[
                "'1970-01-02 00:00:01'",
                "'2038-01-18 03:14:07'",
                "'0000-00-00 00:00:00'",
            ],
        ),
        // The same hour twice, where Turkey left the summer time in 2015 (00:30 and 01:30 UTC are not). WHY apart: the
        // file of a query refuses them, and the values above must still be judged in it
        case(
            "timestamp",
            DateTime,
            &["FROM_UNIXTIME(1446942600)", "FROM_UNIXTIME(1446946200)"],
        ),
        case("timestamp(6)", DateTime, &["'2026-12-11 23:59:59.999999'"]),
        case("time", Time, &["'-838:59:59'", "'838:59:59'", "'00:00:00'"]),
        case(
            "time(6)",
            Time,
            &["'-00:00:00.000001'", "'10:11:12.123456'"],
        ),
        case("char(5)", PaddedText, &["'a'", "''", "'çşğıö'", "'NULL'"]),
        case("varchar(60)", Text, MYSQL_TEXTS),
        case(
            "varchar(60) character set latin1",
            Text,
            &["'çé'", "''", "'a '"],
        ),
        case(
            "varchar(60) collate utf8mb4_bin",
            Text,
            &["'A'", "'a '", "'a'"],
        ),
        case("text", Text, MYSQL_TEXTS),
        case("longtext", Text, &["REPEAT('ab\\n', 50000)"]),
        case("binary(4)", Bytes, &["x'00ff0000'", "x'61620000'"]),
        case(
            "varbinary(40)",
            Bytes,
            &[
                "x''",
                "x'00'",
                "x'616263'",
                "x'ff00fe0d0a5c27'",
                "x'30783431'",
            ],
        ),
        case("blob", Bytes, &["x''", "REPEAT(x'00ff', 30000)"]),
        case("bit(1)", Bits, &["b'0'", "b'1'"]),
        case("bit(10)", Bits, &["b'1010101010'", "b'0000110101'"]),
        case("bit(64)", Bits, &["x'ffffffffffffffff'"]),
        case(
            "enum('new','done','a,b','it''s','5','')",
            Choice,
            &["'new'", "'a,b'", "'it''s'", "'5'", "''"],
        ),
        case("set('a','b','c d','7')", Set, &["''", "'a,c d'", "'7'"]),
        case(
            "json",
            Json,
            &[
                "'{\"b\": 1, \"a\": [1.5, null, true, \"x\\\\\"y\"]}'",
                "'\"text\"'",
                "'null'",
                "'123456789012345678'",
                "'1e5'",
                "'[]'",
                "'\"çĞ😀\"'",
                "'\"a\\\\nb\"'",
            ],
        ),
        case("point", Shape, &["ST_GeomFromText('POINT(1.5 -2)')"]),
        case(
            "geometry",
            Shape,
            &["ST_GeomFromText('LINESTRING(0 0,1 1)')"],
        ),
    ];
    if is_mariadb {
        types.push(case(
            "uuid",
            Other,
            &["'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'"],
        ));
        types.push(case("inet6", Other, &["'::1'", "'::ffff:10.0.0.1'"]));
    }
    types
}

const POSTGRES_TEXTS: &[&str] = &[
    "''",
    "' a '",
    "'a  '",
    "'NULL'",
    "'null'",
    "E'\\\\N'",
    "'0012'",
    "'1e3'",
    "'it''s \"q\" `b` ; -- x /* y */'",
    "E'a\\nb'",
    "E'a\\r\\nb'",
    "E'a\\rb'",
    "E'a\\tb'",
    "'çĞİı😀'",
    "E'\\\\'",
    "E'\\\\x41'",
    "'0x41'",
    "','",
    "'\"'",
    "'$1 $$ ? :a'",
];

/// The types of their own the catalog of PostgreSQL needs, made in the schema of a test
pub const POSTGRES_OWN_TYPES: &str = "
    CREATE TYPE mood AS ENUM ('sad', 'it''s ok', 'a,b', '');
    CREATE DOMAIN short_text AS varchar(8);
    CREATE DOMAIN price AS numeric(8,2);
    CREATE TYPE pair AS (n int, t text);";

pub fn postgres_types() -> Vec<TypeCase> {
    use Form::*;
    vec![
        case("smallint", Number, &["-32768", "32767"]),
        case("integer", Number, &["-2147483648", "2147483647", "0"]),
        case(
            "bigint",
            Number,
            &[
                "-9223372036854775808",
                "9007199254740993",
                "9223372036854775807",
            ],
        ),
        case(
            "numeric",
            Number,
            &[
                "1.50",
                "0.000",
                "12345678901234567890123456789012345678901234567890.0123456789",
                "1e-30",
                "'NaN'",
                "'Infinity'",
            ],
        ),
        case(
            "numeric(10,2)",
            Number,
            &["0.00", "-0.01", "99999999.99", "12.30"],
        ),
        case(
            "real",
            Single,
            &[
                "16777216",
                "1.17549435e-38",
                "3.4028235e38",
                "0.1",
                "1234567.9",
                "'-0'",
                "'NaN'",
                "'-Infinity'",
            ],
        ),
        case(
            "double precision",
            Double,
            &[
                "0.1",
                "1.7976931348623157e308",
                "5e-324",
                "0.30000000000000004",
                "123456789.12345679",
                "1e22",
                "'-0'",
                "'NaN'",
                "'Infinity'",
            ],
        ),
        case("money", Money, &["'1234.56'", "'-0.01'"]),
        case("boolean", Bool, &["true", "false"]),
        case("char(5)", PaddedText, &["'a'", "''", "'çşğıö'", "'NULL'"]),
        case("\"char\"", Text, &["'a'", "''"]),
        case("name", Text, &["'a b'", "'ç'"]),
        case("varchar(60)", Text, POSTGRES_TEXTS),
        case("text", Text, POSTGRES_TEXTS),
        case(
            "bytea",
            Bytea,
            &[
                "''",
                "'\\x00'",
                "'\\x616263'",
                "'\\xff00fe0d0a5c27'",
                "decode(repeat('00ff', 30000), 'hex')",
            ],
        ),
        case("bit(4)", Other, &["B'1010'", "B'0000'"]),
        case("bit varying(8)", Other, &["B''", "B'101'"]),
        case(
            "date",
            Date,
            &[
                "'0001-01-01'",
                "'9999-12-31'",
                "'2024-02-29'",
                "'infinity'",
                "'0044-03-15 BC'",
                "'12026-01-01'",
            ],
        ),
        case(
            "time",
            Time,
            &["'00:00:00'", "'24:00:00'", "'10:11:12.123456'"],
        ),
        case("time(0)", Time, &["'10:11:12'"]),
        case(
            "time with time zone",
            TimeWithZone,
            &["'10:11:12.5+03'", "'00:00:00-11:30'"],
        ),
        case(
            "timestamp",
            DateTime,
            &[
                "'2026-12-11 23:59:59.999999'",
                "'0001-01-01 00:00:00'",
                "'-infinity'",
                "'0044-03-15 10:00:00 BC'",
            ],
        ),
        case("timestamp(3)", DateTime, &["'2026-12-11 23:59:59.999'"]),
        case(
            "timestamp with time zone",
            Moment,
            &[
                "'2026-12-11 23:59:59.999999+00'",
                "'1900-01-01 00:00:00+00'",
                "'infinity'",
            ],
        ),
        case(
            "interval",
            Interval,
            &[
                "'1 year 2 mons -3 days 04:05:06.789'",
                "'0'",
                "'-00:00:00.000001'",
            ],
        ),
        case("uuid", Other, &["'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'"]),
        case(
            "inet",
            Other,
            &["'192.168.0.1/24'", "'192.168.0.1'", "'::1'"],
        ),
        case("cidr", Other, &["'192.168.0.0/24'", "'::/0'"]),
        case("macaddr", Other, &["'08:00:2b:01:02:03'"]),
        case("macaddr8", Other, &["'08:00:2b:01:02:03:04:05'"]),
        case(
            "json",
            Json,
            &[
                "'{\"b\": 1,   \"a\": [1.50, null]}'",
                "'{\"a\":1,\"a\":2}'",
                "'\"x\\u0041\"'",
                "'null'",
            ],
        ),
        case(
            "jsonb",
            Json,
            &[
                "'{\"b\": 1, \"a\": [1.50, null, \"x\\\"y\"]}'",
                "'\"text\"'",
                "'null'",
                "'12345678901234567890.12345678901234567890'",
            ],
        ),
        case("xml", Other, &["'<a b=\"1\">x &amp; y</a>'"]),
        case(
            "integer[]",
            Other,
            &["'{1,NULL,-3}'", "'{}'", "'[2:3]={5,6}'"],
        ),
        case(
            "text[]",
            Other,
            &[
                "ARRAY['a,b', '\"q\"', NULL, 'NULL', '', E'x\\\\y', E'l\\nm']",
                "'{{a,b},{c,d}}'",
            ],
        ),
        case("numeric[]", Other, &["'{1.50,NaN}'"]),
        case(
            "timestamp with time zone[]",
            Other,
            &["'{2026-12-11 23:59:59.999999+00}'"],
        ),
        case("bytea[]", Other, &["ARRAY['\\x00ff'::bytea]"]),
        case("mood", Choice, &["'sad'", "'it''s ok'", "'a,b'", "''"]),
        case("short_text", Text, &["'abc'", "'a '"]),
        case("price", Number, &["1.50"]),
        case("pair", Other, &["ROW(1, 'a \"b\", c')", "ROW(NULL, '')"]),
        case("int4range", Other, &["'[1,5)'", "'empty'", "'(,)'"]),
        case("numrange", Other, &["'[1.50,2.5]'"]),
        case(
            "tstzrange",
            Other,
            &["'[2026-12-11 10:00:00.000001+00,infinity)'"],
        ),
        case("int4multirange", Other, &["'{[1,3),[7,9)}'"]),
        case("point", Other, &["'(0.1,-2)'"]),
        case("box", Other, &["'((2,3),(0.30000000000000004,1))'"]),
        case("path", Other, &["'[(0,0),(1,1)]'", "'((0,0),(1,1),(2,0))'"]),
        case("circle", Other, &["'<(1,2),3.5>'"]),
        case("tsvector", Other, &["'''a b'':1A c:2,3'"]),
        case("tsquery", Other, &["'a & !b | ''c d'''"]),
        case("oid", Number, &["0", "4294967295"]),
        case("pg_lsn", Other, &["'16/B374D848'"]),
        case("jsonpath", Other, &["'$.a[*] ? (@ > 1.50)'"]),
    ]
}

/// Every value in every column: a cell of SQLite has a type of its own (a column may turn it into its own)
const SQLITE_VALUES: &[&str] = &[
    "0",
    "5",
    "-1",
    "9223372036854775807",
    "-9223372036854775808",
    "9007199254740993",
    "0.1",
    "5.0",
    "-0.0",
    "1e20",
    "1e15",
    "123456789.12345679",
    "0.30000000000000004",
    "5e-324",
    "1.7976931348623157e308",
    "9e999",
    "-9e999",
    "'5'",
    "'5.0'",
    "'0012'",
    "'1e3'",
    "'9223372036854775808'",
    "'12345678901234567890123'",
    "'0.12345678901234567890'",
    "' 5'",
    "'5 '",
    "'+5'",
    "'0x41'",
    "'Inf'",
    "'NaN'",
    "''",
    "' '",
    "'a '",
    "'NULL'",
    "'it''s \"q\" `b` ; -- x /* y */'",
    "'a' || char(10) || 'b'",
    "'a' || char(13, 10) || 'b'",
    "'a' || char(13) || 'b'",
    "'a' || char(9) || 'b'",
    "'a' || char(0) || 'b'",
    "char(0)",
    "'çĞİı😀'",
    "'2026-12-11'",
    "'2026-12-11 10:11:12.6'",
    "'true'",
    "'{\"a\": 1.50}'",
    "X''",
    "X'00'",
    "X'35'",
    "X'616263'",
    "X'FF00FE0D0A5C27'",
    "CAST(X'61FF' AS TEXT)",
];

pub fn sqlite_types() -> Vec<TypeCase> {
    use Form::*;
    let mut types: Vec<TypeCase> = [
        ("INTEGER", Loose),
        ("BIGINT", Loose),
        ("REAL", Loose),
        ("DOUBLE PRECISION", Loose),
        ("NUMERIC", Loose),
        ("DECIMAL(10,2)", Loose),
        ("BOOLEAN", Loose),
        ("DATE", Loose),
        ("DATETIME", Loose),
        ("JSON", Loose),
        ("TEXT", Text),
        ("VARCHAR(20)", Text),
        ("TEXT COLLATE NOCASE", Text),
        ("BLOB", Bytes),
        ("", Other),
        // WHY Loose: ANY keeps every value as it is only in a STRICT table
        ("ANY", Loose),
    ]
    .into_iter()
    .map(|(sql, form)| case(sql, form, SQLITE_VALUES))
    .collect();
    for (sql, form) in [
        ("INT", Loose),
        ("REAL", Loose),
        ("TEXT", Text),
        ("BLOB", Bytes),
        ("ANY", Other),
    ] {
        let mut strict = case(sql, form, SQLITE_VALUES);
        strict.suffix = "STRICT";
        types.push(strict);
    }
    types
}

/// What a person or a file may write into a column of any type
pub const TYPED: &[&str] = &[
    // Numbers
    "0",
    "1",
    "2",
    "5",
    "-1",
    "127",
    "128",
    "255",
    "256",
    "-0",
    "007",
    "+5",
    " 5 ",
    "5.0",
    "12.5",
    "12.345",
    "12.30",
    "0.1",
    "-0.005",
    ".5",
    "5.",
    "1e3",
    "1.5e-7",
    "1E400",
    "1e-400",
    "99999999.99",
    "999999999.999",
    "9007199254740993",
    "9223372036854775808",
    "18446744073709551615",
    "16777217",
    "123456789.123456789",
    "0.30000000000000004",
    "0.1234567890123456789012345",
    "1.005",
    "1,5",
    "1 000",
    "1_000",
    "$1,234.565",
    "0x41",
    "0b101",
    "NaN",
    "Infinity",
    "inf",
    "3.14abc",
    "1010",
    "B'1010'",
    // Dates and times
    "2026",
    "99",
    "2026-12-11",
    "2026-12-11 10:11:12",
    "2026-12-11T10:11:12",
    "2026-12-11 10:11",
    "2026-12-11 10:11:12.6",
    "2026-12-11 10:11:12.1234567",
    "1999-12-31 23:59:59.9999999",
    "2026-12-11 10:11:12+03",
    "2026-12-11T10:11:12Z",
    "2026-12-11 10:11:12+05:30",
    "2026-12-11 10:11:12+00 BC",
    "2026-12-11 10:11 PM",
    "2026-12-11 10",
    "2026-12-11 10:11:12.5 +03:00",
    "2026-12-11 24:00:00",
    "2026-02-30",
    "0000-00-00",
    "20261211",
    "20261211101112",
    "261211",
    "2026/12/11",
    "2026.12.11",
    "11.12.2026",
    "12/11/2026",
    "Dec 11 2026",
    "11-Dec-2026",
    "11-Dec-26",
    "2026-1-5",
    "2026.365",
    "10:11:12",
    "10:11",
    "10:11:12.6",
    "10:11:12.1234567",
    "10:11:12+03",
    "25:00:00",
    "-10:00:00",
    "101112",
    "1 day",
    "P1D",
    "now",
    "today",
    "epoch",
    "0.5 days",
    "00:00:01.1234567",
    "infinity",
    // Yes and no
    "true",
    "false",
    "TRUE",
    "t",
    "yes",
    "on",
    "off",
    // Texts
    "",
    " ",
    "a",
    "A",
    "a ",
    " a",
    "ç",
    "NULL",
    "null",
    "\\N",
    "new",
    "NEW",
    "new ",
    "done",
    "sad",
    "SAD",
    "a,b",
    "b,a",
    "a,a",
    "a,zz",
    "it's",
    "x\"y",
    "x\\y",
    "a\nb",
    "a\r\nb",
    "a\tb",
    "a\rb",
    "😀çĞİ",
    "abcdefghijklmnop",
    "a name longer than the letters of a name of PostgreSQL, so it is cut",
    "a                                                                    ",
    "\\x41",
    "\\101",
    "0x4142",
    "0xZZ",
    "%",
    "\u{feff}a",
    "e\u{301}",
    // JSON
    "{}",
    "[1, 2]",
    "[1,2",
    "\"x\"",
    "{\"a\":1,\"a\":2}",
    "{\"b\":1,\"a\":1.50}",
    "{\"n\":123456789.123456789}",
    "{\"n\":12345678901234567890123}",
    "{\"s\":\"\\u0041\\/\"}",
    "{\"s\":\"\\u0000\"}",
    // The types of PostgreSQL
    "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
    "A0EEBC999C0B4EF8BB6D6BB9BD380A11",
    "192.168.0.1/24",
    "192.168.0.1",
    "::1",
    "08:00:2b:01:02:03",
    "{1,2}",
    "{1.5,2}",
    "{a,NULL}",
    "(1,2)",
    "[1,5)",
    "(1.5,2)",
    "<a>x</a>",
];
