// Bismillah
//
// random_database/alive.rs - Ozden DB v0.4
// THE DATABASE STILL WORKS: what a person could write before a change of the structure can be written after it. A view or a
// trigger that names a column that is gone says nothing at the change: the next new row does not go in.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::{literal, quote, MadeTable, Rng};
use crate::Place;
use ozden_db_core::SchemaChange;

/// How often a row of chance is tried: it meets a unique key or a check often
const ROW_TRIES: usize = 4;

/// A statement that worked before the change, without the names the change may take
pub struct Act {
    table: String,
    what: What,
}

enum What {
    /// The columns and their values as SQL
    Insert(Vec<(String, String)>),
    Update(String),
    Delete,
}

impl Act {
    fn sql(&self, kind: &str) -> String {
        let table = quote(kind, &self.table);
        match &self.what {
            What::Insert(cells) => {
                let names: Vec<String> = cells.iter().map(|one| quote(kind, &one.0)).collect();
                let values: Vec<&str> = cells.iter().map(|one| one.1.as_str()).collect();
                let (names, values) = (names.join(", "), values.join(", "));
                format!("INSERT INTO {table} ({names}) VALUES ({values})")
            }
            What::Update(column) => {
                let column = quote(kind, column);
                format!("UPDATE {table} SET {column} = {column}")
            }
            What::Delete => format!("DELETE FROM {table}"),
        }
    }

    /// The same with the names of after the change. None: it was only of the column or of the table that is gone
    fn after(&self, changed: &str, change: &SchemaChange) -> Option<Self> {
        if self.table == changed && matches!(change, SchemaChange::DropTable) {
            return None;
        }
        if self.table != changed {
            return Some(Self {
                table: self.table.clone(),
                what: self.what.renamed(&|name| Some(name.to_string()))?,
            });
        }
        let table = match change {
            SchemaChange::RenameTable { new_name } => new_name,
            _ => &self.table,
        };
        let new_name = |name: &str| match change {
            SchemaChange::ChangeColumn { name: old, column } if old == name => {
                Some(column.name.clone())
            }
            SchemaChange::DropColumn { name: old } if old == name => None,
            _ => Some(name.to_string()),
        };
        Some(Self {
            table: table.clone(),
            what: self.what.renamed(&new_name)?,
        })
    }
}

impl What {
    fn renamed(&self, new_name: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        Some(match self {
            Self::Insert(cells) => {
                let cells = cells.iter();
                let cells: Vec<(String, String)> = cells
                    .filter_map(|(name, value)| Some((new_name(name)?, value.clone())))
                    .collect();
                if cells.is_empty() {
                    return None;
                }
                Self::Insert(cells)
            }
            Self::Update(column) => Self::Update(new_name(column)?),
            Self::Delete => Self::Delete,
        })
    }
}

/// The error of a statement whose changes are taken back (None: it works)
async fn try_out(place: &Place, act: &Act) -> Option<String> {
    let sql = format!("BEGIN; {}; ROLLBACK", act.sql(place.kind));
    let run = place.driver.run_query(&place.name, &sql, true).await;
    match run {
        Ok(run) => run.error,
        Err(error) => Some(error),
    }
}

/// What works now: a new row, a change of the rows and their delete, of each table
pub async fn acts(place: &Place, tables: &[MadeTable], rng: &mut Rng) -> Vec<Act> {
    let mut found = Vec::new();
    for table in tables.iter().filter(|table| table.can_roll_back) {
        for _ in 0..ROW_TRIES {
            let Some(what) = row_of(place.kind, table, rng) else {
                break;
            };
            if add_when_works(place, table, what, &mut found).await {
                break;
            }
        }
        if let Some(column) = table.columns.iter().find(|one| !one.is_given) {
            let what = What::Update(column.name.clone());
            add_when_works(place, table, what, &mut found).await;
        }
        add_when_works(place, table, What::Delete, &mut found).await;
    }
    found
}

async fn add_when_works(place: &Place, table: &MadeTable, what: What, acts: &mut Vec<Act>) -> bool {
    let act = Act {
        table: table.name.clone(),
        what,
    };
    let works = try_out(place, &act).await.is_none();
    if works {
        acts.push(act);
    }
    works
}

fn row_of(kind: &str, table: &MadeTable, rng: &mut Rng) -> Option<What> {
    let writable = table.columns.iter().filter(|one| !one.is_given);
    let cells: Vec<(String, String)> = writable
        .map(|one| (one.name.clone(), literal(kind, rng.pick(one.kind.values))))
        .collect();
    (!cells.is_empty()).then_some(What::Insert(cells))
}

/// What worked before the change and does not now
pub async fn broken(
    place: &Place,
    acts: &[Act],
    changed: &str,
    change: &SchemaChange,
) -> Vec<String> {
    let mut found = Vec::new();
    for act in acts {
        let Some(act) = act.after(changed, change) else {
            continue;
        };
        if let Some(error) = try_out(place, &act).await {
            if is_fault(change, &error) {
                found.push(format!("{} fails now: {error}", act.sql(place.kind)));
            }
        }
    }
    found
}

/// A new rule of the person (NOT NULL, a unique key) may refuse the row; a name that is gone is never their wish
fn is_fault(change: &SchemaChange, error: &str) -> bool {
    const GONE: &[&str] = &[
        "Unknown column",
        "doesn't exist",
        "Column count",
        "does not exist",
        "has no field",
        "more expressions",
        "more target columns",
        "no such",
        "has no column",
        "values were supplied",
        // (a value went into the column of another one)
        "is of type",
    ];
    // (a new row of chance that points at itself: the counter that gives its key moved)
    if error.to_lowercase().contains("foreign key") {
        return false;
    }
    let is_new_rule = match change {
        SchemaChange::AddColumn { .. } | SchemaChange::AddIndex { .. } => true,
        SchemaChange::DropColumn { .. } => true,
        SchemaChange::ChangeColumn { name, column } => *name == column.name,
        _ => false,
    };
    !is_new_rule || GONE.iter().any(|words| error.contains(words))
}
