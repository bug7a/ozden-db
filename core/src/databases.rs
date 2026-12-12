// Bismillah
//
// databases.rs - Ozden DB v0.4
// A NEW DATABASE AND THE END OF ONE: the shapes the drivers share. A database is the first row of the tree: a database
// of a MySQL server, a schema of PostgreSQL. A SQLite database is a file: it is made by "New file", and Ozden DB never
// deletes it. What goes with a database is counted before it is dropped (DatabaseContent), and the page asks for its
// name; what may not be dropped is refused here in Rust, not only in the page.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum DatabaseChange {
    Create,
    Drop,
}

/// What is in a database: what goes with it when it is dropped
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseContent {
    pub tables: u64,
    pub views: u64,
    pub rows: u64,
    /// The rows are more than that: they were not counted to their end (very many, or too slow)
    pub has_more_rows: bool,
    /// The other things in it, counted. Ex: ["2 functions", "1 event"]
    pub others: Vec<String>,
    /// Why it can not be dropped ("": it can)
    pub locked_reason: String,
}

/// The rows of one table are counted to this number, and the tables one after the other for this time: the window that
/// asks for the name does not wait for a count of billions
pub(crate) const COUNTED_ROWS_MAX: u64 = 5_000_000;
const COUNT_TIME: Duration = Duration::from_secs(5);

/// The count of the rows of a database, table by table
pub(crate) struct RowCount {
    started: Instant,
    rows: u64,
    has_more: bool,
}

impl RowCount {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            rows: 0,
            has_more: false,
        }
    }

    /// The SELECT of the count of a table (its name quoted by the driver)
    pub fn sql(table: &str) -> String {
        let limit = COUNTED_ROWS_MAX + 1;
        format!("SELECT COUNT(*) FROM (SELECT 1 AS one FROM {table} LIMIT {limit}) counted")
    }

    /// false: the time is over, the next table is not counted
    pub fn may_go_on(&mut self) -> bool {
        if self.started.elapsed() > COUNT_TIME {
            self.has_more = true;
        }
        !self.has_more
    }

    pub fn add(&mut self, rows: u64) {
        self.rows += rows.min(COUNTED_ROWS_MAX);
        self.has_more |= rows > COUNTED_ROWS_MAX;
    }

    pub fn write_into(self, content: &mut DatabaseContent) {
        content.rows = self.rows;
        content.has_more_rows = self.has_more;
    }
}

/// Ex: counted(2, "function") → Some("2 functions"); none of them: None
pub(crate) fn counted(count: u64, name: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {name}")),
        _ => Some(format!("{count} {name}s")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_that_is_cut_says_so() {
        let mut count = RowCount::new();
        count.add(3);
        count.add(COUNTED_ROWS_MAX);
        assert!(count.may_go_on());
        count.add(COUNTED_ROWS_MAX + 1);
        assert!(!count.may_go_on());
        let mut content = DatabaseContent::default();
        count.write_into(&mut content);
        assert_eq!(content.rows, 2 * COUNTED_ROWS_MAX + 3);
        assert!(content.has_more_rows);
    }

    #[test]
    fn the_names_of_a_count() {
        assert_eq!(counted(0, "event"), None);
        assert_eq!(counted(1, "event").unwrap(), "1 event");
        assert_eq!(counted(12, "event").unwrap(), "12 events");
    }
}
