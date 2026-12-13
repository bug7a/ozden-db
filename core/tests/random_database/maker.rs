// Bismillah
//
// random_database/maker.rs - Ozden DB v0.4
// The hands that make a random database: chance from a seed, names, the statements run one by one. A statement the server
// refuses is left out, and what it would have made is not used by the next ones.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::Driver;

/// splitmix64: the same numbers for a seed on every computer
pub struct Rng(u64);

const STEP: u64 = 0x9E37_79B9_7F4A_7C15;

fn mixed(number: u64) -> u64 {
    let mut z = number;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    // WHY mixed: the numbers of a seed that only went up would be the ones of the seed before it, one later
    pub fn new(seed: u64) -> Self {
        Self(mixed(seed.wrapping_add(1).wrapping_mul(STEP)))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(STEP);
        mixed(self.0)
    }

    /// 0 ... count - 1
    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    /// true in percent of the tries
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    pub fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

/// A type a column may get
pub struct Kind {
    pub sql: &'static str,
    /// Texts a person would write, or "=" and an expression. Ex: "12.50", "=X'00FF'"
    pub values: &'static [&'static str],
    /// The defaults it takes, as SQL
    pub defaults: &'static [&'static str],
    /// true: it can stand in a key or an index as it is
    pub is_ordered: bool,
}

pub struct MadeColumn {
    pub name: String,
    pub kind: &'static Kind,
    pub is_nullable: bool,
    /// Its value is made by the server (generated, or a number it counts)
    pub is_given: bool,
}

pub struct MadeTable {
    pub name: String,
    pub columns: Vec<MadeColumn>,
    /// The key another table can point at: its column and its type ("": none)
    pub key: String,
    pub key_type: &'static str,
    /// A trigger of it writes somewhere, so a change in it changes other things too
    pub has_trigger: bool,
    /// false: MyISAM, where a try leaves its rows
    pub can_roll_back: bool,
}

/// Names with something in them that a careless statement breaks on
const NAMES: &[&str] = &[
    "people",
    "order",
    "Müşteri",
    "a b",
    "quo\"te",
    "back`tick",
    "it's",
    "semi;colon",
    "per%cent",
    "Upper",
    "dash-ed",
    "dot.ted",
    "1st",
    "back\\slash",
    "select",
    "日本",
    "group",
    "under_score",
    "dollar$1",
    "[brackets]",
    "two--dashes",
    "/*star*/",
    "question?",
    "a:colon",
];

pub struct Maker<'a> {
    pub kind: &'static str,
    pub driver: &'a dyn Driver,
    pub place: &'a str,
    pub rng: &'a mut Rng,
    pub tables: Vec<MadeTable>,
    pub done: usize,
    pub refused: usize,
    /// The table "the log" is there (the first trigger makes it)
    pub has_log: bool,
    count: usize,
}

impl<'a> Maker<'a> {
    pub fn new(
        kind: &'static str,
        driver: &'a dyn Driver,
        place: &'a str,
        rng: &'a mut Rng,
    ) -> Self {
        Self {
            kind,
            driver,
            place,
            rng,
            tables: Vec::new(),
            done: 0,
            refused: 0,
            has_log: false,
            count: 0,
        }
    }

    /// Runs a statement; false: the server refuses it
    pub async fn run(&mut self, sql: &str) -> bool {
        let run = self.driver.run_query(self.place, sql, true).await;
        let error = match run {
            Ok(run) => run.error,
            Err(error) => Some(error),
        };
        let is_done = error.is_none();
        if is_done {
            self.done += 1;
        } else {
            self.refused += 1;
        }
        if std::env::var("OZDEN_DB_SHOW").is_ok() {
            println!(
                "{sql};{}",
                error.map_or(String::new(), |e| format!("   -- {e}"))
            );
        }
        is_done
    }

    /// A name nothing else of the database has (a number makes it one of its own)
    pub fn name(&mut self) -> String {
        self.count += 1;
        format!("{} {}", self.rng.pick(NAMES), self.count)
    }

    pub fn quote(&self, name: &str) -> String {
        quote(self.kind, name)
    }

    /// The values of a new row as SQL: the columns it names and a literal for each
    pub fn row_of(&mut self, table: &MadeTable) -> (Vec<String>, Vec<String>) {
        let mut names = Vec::new();
        let mut values = Vec::new();
        for column in &table.columns {
            if column.is_given || self.rng.chance(12) {
                continue;
            }
            names.push(self.quote(&column.name));
            values.push(if column.is_nullable && self.rng.chance(15) {
                "NULL".to_string()
            } else {
                literal(self.kind, self.rng.pick(column.kind.values))
            });
        }
        (names, values)
    }

    pub async fn fill(&mut self, table: &MadeTable) {
        for _ in 0..self.rng.below(25) {
            let (names, values) = self.row_of(table);
            if names.is_empty() {
                continue;
            }
            let sql = format!(
                "INSERT INTO {} ({}) VALUES ({})",
                self.quote(&table.name),
                names.join(", "),
                values.join(", ")
            );
            // WHY not run(): a row of chance meets a unique key or a check often, and that is no fault of the maker
            let _ = self.driver.run_query(self.place, &sql, true).await;
        }
    }
}

pub fn quote(kind: &str, name: &str) -> String {
    match kind {
        "mysql" => format!("`{}`", name.replace('`', "``")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

/// A value as SQL: "=..." is an expression, the rest a text
pub fn literal(kind: &str, value: &str) -> String {
    match value.strip_prefix('=') {
        Some(expression) => expression.to_string(),
        None => text(kind, value),
    }
}

pub fn text(kind: &str, value: &str) -> String {
    let doubled = value.replace('\'', "''");
    match kind {
        "mysql" => format!("'{}'", doubled.replace('\\', "\\\\")),
        _ => format!("'{doubled}'"),
    }
}
