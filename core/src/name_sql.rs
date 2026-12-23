// Bismillah
//
// name_sql.rs - Ozden DB v0.4
// A NAME AS A QUERY MUST WRITE IT, for the list of the SQL editor: as it is when the server reads it so, else in the
// quotes of its kind. A name in quotes is never wrong, so a doubt ends in quotes. (PostgreSQL: its own quote_ident)
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{mysql, sqlite};
use rusqlite::ffi::sqlite3_keyword_check;

/// The reserved words of MySQL 8.4 / 9 and of MariaDB 11, in small letters and in order (core/tests/mysql.rs asks the
/// server for its own)
const MYSQL_RESERVED: &[&str] = &[
    "accessible",
    "add",
    "all",
    "alter",
    "analyze",
    "and",
    "as",
    "asc",
    "asensitive",
    "before",
    "between",
    "bigint",
    "binary",
    "blob",
    "both",
    "by",
    "call",
    "cascade",
    "case",
    "change",
    "char",
    "character",
    "check",
    "collate",
    "column",
    "condition",
    "constraint",
    "continue",
    "convert",
    "create",
    "cross",
    "cube",
    "cume_dist",
    "current_date",
    "current_role",
    "current_time",
    "current_timestamp",
    "current_user",
    "cursor",
    "database",
    "databases",
    "day_hour",
    "day_microsecond",
    "day_minute",
    "day_second",
    "dec",
    "decimal",
    "declare",
    "default",
    "delayed",
    "delete",
    "delete_domain_id",
    "dense_rank",
    "desc",
    "describe",
    "deterministic",
    "distinct",
    "distinctrow",
    "div",
    "do_domain_ids",
    "double",
    "drop",
    "dual",
    "each",
    "else",
    "elseif",
    "empty",
    "enclosed",
    "escaped",
    "except",
    "exists",
    "exit",
    "explain",
    "false",
    "fetch",
    "first_value",
    "float",
    "float4",
    "float8",
    "for",
    "force",
    "foreign",
    "from",
    "fulltext",
    "function",
    "general",
    "generated",
    "get",
    "grant",
    "group",
    "grouping",
    "groups",
    "having",
    "high_priority",
    "hour_microsecond",
    "hour_minute",
    "hour_second",
    "if",
    "ignore",
    "ignore_domain_ids",
    "ignore_server_ids",
    "in",
    "index",
    "infile",
    "inner",
    "inout",
    "insensitive",
    "insert",
    "int",
    "int1",
    "int2",
    "int3",
    "int4",
    "int8",
    "integer",
    "intersect",
    "interval",
    "into",
    "io_after_gtids",
    "io_before_gtids",
    "is",
    "iterate",
    "join",
    "json_table",
    "key",
    "keys",
    "kill",
    "lag",
    "last_value",
    "lateral",
    "lead",
    "leading",
    "leave",
    "left",
    "like",
    "limit",
    "linear",
    "lines",
    "load",
    "localtime",
    "localtimestamp",
    "lock",
    "long",
    "longblob",
    "longtext",
    "loop",
    "low_priority",
    "manual",
    "master_bind",
    "master_heartbeat_period",
    "master_ssl_verify_server_cert",
    "match",
    "maxvalue",
    "mediumblob",
    "mediumint",
    "mediumtext",
    "middleint",
    "minute_microsecond",
    "minute_second",
    "mod",
    "modifies",
    "natural",
    "no_write_to_binlog",
    "not",
    "nth_value",
    "ntile",
    "null",
    "numeric",
    "of",
    "offset",
    "on",
    "optimize",
    "optimizer_costs",
    "option",
    "optionally",
    "or",
    "order",
    "out",
    "outer",
    "outfile",
    "over",
    "page_checksum",
    "parallel",
    "parse_vcol_expr",
    "partition",
    "percent_rank",
    "precision",
    "primary",
    "procedure",
    "purge",
    "qualify",
    "range",
    "rank",
    "read",
    "read_write",
    "reads",
    "real",
    "recursive",
    "ref_system_id",
    "references",
    "regexp",
    "release",
    "rename",
    "repeat",
    "replace",
    "require",
    "resignal",
    "restrict",
    "return",
    "returning",
    "revoke",
    "right",
    "rlike",
    "row",
    "row_number",
    "rows",
    "schema",
    "schemas",
    "second_microsecond",
    "select",
    "sensitive",
    "separator",
    "set",
    "show",
    "signal",
    "slow",
    "smallint",
    "spatial",
    "specific",
    "sql",
    "sql_big_result",
    "sql_calc_found_rows",
    "sql_small_result",
    "sqlexception",
    "sqlstate",
    "sqlwarning",
    "ssl",
    "starting",
    "stats_auto_recalc",
    "stats_persistent",
    "stats_sample_pages",
    "stored",
    "straight_join",
    "system",
    "table",
    "tablesample",
    "terminated",
    "then",
    "tinyblob",
    "tinyint",
    "tinytext",
    "to",
    "trailing",
    "trigger",
    "true",
    "undo",
    "union",
    "unique",
    "unlock",
    "unsigned",
    "update",
    "usage",
    "use",
    "using",
    "utc_date",
    "utc_time",
    "utc_timestamp",
    "values",
    "varbinary",
    "varchar",
    "varcharacter",
    "varying",
    "virtual",
    "when",
    "where",
    "while",
    "window",
    "with",
    "write",
    "xor",
    "year_month",
    "zerofill",
];

pub(crate) fn of_mysql(name: &str) -> String {
    let is_reserved = MYSQL_RESERVED
        .binary_search(&name.to_lowercase().as_str())
        .is_ok();
    if is_plain(name) && !is_reserved {
        return name.to_string();
    }
    mysql::quote(name)
}

pub(crate) fn of_sqlite(name: &str) -> String {
    if is_plain(name) && !is_sqlite_keyword(name) {
        return name.to_string();
    }
    sqlite::quote(name)
}

/// Letters, digits and "_", not a digit first
fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|letter: char| letter.is_ascii_digit())
        && name.chars().all(is_name_letter)
}

/// WHY not all of Unicode: MySQL takes a letter over U+FFFF in no name without quotes
fn is_name_letter(letter: char) -> bool {
    let is_other_letter = !letter.is_ascii() && letter.is_alphabetic() && letter <= '\u{FFFF}';
    letter.is_ascii_alphanumeric() || letter == '_' || is_other_letter
}

fn is_sqlite_keyword(name: &str) -> bool {
    let Ok(length) = i32::try_from(name.len()) else {
        return true;
    };
    // SAFETY: SQLite reads only length bytes of the name, and keeps no pointer to it
    unsafe { sqlite3_keyword_check(name.as_ptr().cast(), length) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_name_that_needs_quotes_gets_them() {
        for (name, in_mysql, in_sqlite) in [
            ("customers", "customers", "customers"),
            ("createdAt", "createdAt", "createdAt"),
            ("_id2", "_id2", "_id2"),
            ("order", "`order`", "\"order\""),
            ("Group", "`Group`", "\"Group\""),
            ("rank", "`rank`", "rank"),
            ("my table", "`my table`", "\"my table\""),
            ("2024", "`2024`", "\"2024\""),
            ("a`b\"c", "`a``b\"c`", "\"a`b\"\"c\""),
            ("ürün", "ürün", "ürün"),
            ("", "``", "\"\""),
        ] {
            assert_eq!(of_mysql(name), in_mysql);
            assert_eq!(of_sqlite(name), in_sqlite);
        }
    }

    #[test]
    fn the_reserved_words_are_in_order() {
        assert!(MYSQL_RESERVED.is_sorted());
    }
}
