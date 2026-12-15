// Bismillah
//
// random_stops/acts.rs - Ozden DB v0.4
// WHAT A SEED PLAYS: the statements of the scripts of two SQL tabs (each with the change it makes to the table), the way
// the first one is ended and the moment of it, and the rows the answers of the app say the table must have then. A new
// sort of statement gets its line in Act (its text in each kind and its change).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::Rng;
use std::collections::BTreeMap;

/// The rows of the table at the start: these ids, each with v = 0
pub const FIRST_IDS: [i64; 6] = [1, 2, 3, 4, 5, 6];
/// The row the run before the script holds in its transaction, which the second tab waits for
pub const HELD_ROW: i64 = 1;
/// The row only the second tab changes
pub const SECOND_ROW: i64 = 6;
/// The rows the script may delete (never the two above: the changes of the two tabs must not depend on their order)
const DELETABLE: [i64; 3] = [3, 4, 5];
/// The rows a slow write changes: never deleted. WHY: an UPDATE that finds no row never works out its value, so it would
/// not be slow
const KEPT: [i64; 2] = [HELD_ROW, 2];
/// The ids of the rows the scripts add
const FIRST_NEW_ID: i64 = 10;
/// The rows the runs after a stop add (the same tab after a Stop, another tab after a closed one)
pub const AFTER_STOP_ID: i64 = 90;
pub const OTHER_TAB_ID: i64 = 91;
/// What the second tab adds to its rows
const SECOND_ADDS: [i64; 2] = [100, 1000];

const MOST_STATEMENTS: usize = 6;
/// How long a slow statement takes. WHY 400 ms at least: a moment "while it runs" is seen from outside, and the stop must
/// come well before its end
const SLOW_MS: [u64; 4] = [400, 500, 600, 700];

pub type Rows = BTreeMap<i64, i64>;

pub fn first_rows() -> Rows {
    FIRST_IDS.iter().map(|id| (*id, 0)).collect()
}

/// A statement of a script
#[derive(Clone, Debug)]
pub enum Act {
    Begin,
    Commit,
    Rollback,
    Insert {
        id: i64,
        v: i64,
    },
    Add {
        id: i64,
        by: i64,
    },
    Delete {
        id: i64,
    },
    /// A statement of ms; mark: a word in its text, which the server shows while it runs
    Slow {
        mark: String,
        ms: u64,
        how: Slowness,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum Slowness {
    /// It reads (MySQL: a SLEEP alone, which a KILL ends with no error)
    Read,
    /// It adds by to the row id
    Write { id: i64, by: i64 },
    /// PostgreSQL: a routine that catches the first cancel and ends 300 ms later with no error, as a routine of a person may
    Catching,
}

/// The change a statement makes to the rows
#[derive(Clone, Copy, Debug)]
enum Change {
    Insert(i64, i64),
    Add(i64, i64),
    Delete(i64),
}

impl Act {
    /// sqlite_steps: the steps of the counting of SQLite that take a millisecond here
    pub fn sql(&self, kind: &str, sqlite_steps: u64) -> String {
        match self {
            Act::Begin if kind == "mysql" => "START TRANSACTION".to_string(),
            Act::Begin => "BEGIN".to_string(),
            Act::Commit => "COMMIT".to_string(),
            Act::Rollback => "ROLLBACK".to_string(),
            Act::Insert { id, v } => format!("INSERT INTO tasks VALUES ({id}, {v})"),
            Act::Add { id, by } => format!("UPDATE tasks SET v = v + {by} WHERE id = {id}"),
            Act::Delete { id } => format!("DELETE FROM tasks WHERE id = {id}"),
            Act::Slow { mark, ms, how } => slow_sql(kind, mark, *ms, *how, sqlite_steps),
        }
    }

    /// true: it changes no row (a slow statement that only reads)
    pub fn is_read(&self) -> bool {
        matches!(
            self,
            Act::Slow {
                how: Slowness::Read | Slowness::Catching,
                ..
            }
        )
    }

    pub fn is_slow(&self) -> bool {
        matches!(self, Act::Slow { .. })
    }

    /// It changes the held row (the statement of the second tab that waits for it)
    pub fn changes_held_row(&self) -> bool {
        matches!(self, Act::Add { id: HELD_ROW, .. })
    }

    /// Makes a slow statement a slow write of the held row (it holds the row while it runs)
    pub fn hold_row(&mut self, by: i64) {
        if let Act::Slow { how, .. } = self {
            *how = Slowness::Write { id: HELD_ROW, by };
        }
    }

    pub fn ends_transaction(&self) -> bool {
        matches!(self, Act::Commit | Act::Rollback)
    }

    pub fn mark(&self) -> Option<&str> {
        match self {
            Act::Slow { mark, .. } => Some(mark),
            _ => None,
        }
    }

    pub fn ms(&self) -> u64 {
        match self {
            Act::Slow { ms, .. } => *ms,
            _ => 0,
        }
    }

    fn change(&self) -> Option<Change> {
        match self {
            Act::Insert { id, v } => Some(Change::Insert(*id, *v)),
            Act::Add { id, by } => Some(Change::Add(*id, *by)),
            Act::Delete { id } => Some(Change::Delete(*id)),
            Act::Slow {
                how: Slowness::Write { id, by },
                ..
            } => Some(Change::Add(*id, *by)),
            _ => None,
        }
    }
}

fn slow_sql(kind: &str, mark: &str, ms: u64, how: Slowness, sqlite_steps: u64) -> String {
    let seconds = ms as f64 / 1000.0;
    // WHY a counting of SQLite: it has no sleep, and its steps are what an interrupt stops
    let counting = |end: &str| {
        let steps = ms * sqlite_steps;
        format!("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {steps}) {end}")
    };
    match (kind, how) {
        ("mysql", Slowness::Read) => format!("SELECT SLEEP({seconds}) AS {mark}"),
        ("postgres", Slowness::Read) => format!("SELECT pg_sleep({seconds}) AS {mark}"),
        (_, Slowness::Read) => counting(&format!("SELECT count(*) AS {mark} FROM n")),
        (_, Slowness::Catching) => format!("SELECT slow_catching({ms}) AS {mark}"),
        // WHY a routine: an UPDATE of PostgreSQL locks its row after it has worked out the value (after a sleep in it)
        ("postgres", Slowness::Write { id, by }) => {
            format!("SELECT slow_write({id}, {by}, {ms}) AS {mark}")
        }
        (_, Slowness::Write { id, by }) => {
            let zero = match kind {
                "mysql" => format!("SLEEP({seconds})"),
                _ => format!("({})", counting("SELECT count(*) * 0 FROM n")),
            };
            format!("UPDATE tasks SET v = v + {by} + {zero} WHERE id = {id} AND '{mark}' <> ''")
        }
    }
}

/// The text of a run: its statements one after the other
pub fn script_text(acts: &[Act], kind: &str, sqlite_steps: u64) -> String {
    let texts: Vec<String> = acts.iter().map(|act| act.sql(kind, sqlite_steps)).collect();
    texts.join(";\n")
}

/// What a tab has done to the table: a change outside a transaction is committed at once, one in it waits for its COMMIT
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub in_transaction: bool,
    waiting: Vec<Change>,
}

impl Session {
    /// A statement the app says is done
    pub fn did(&mut self, act: &Act, rows: &mut Rows) {
        match act {
            Act::Begin => self.in_transaction = true,
            Act::Commit => self.commit(rows),
            Act::Rollback => self.take_back(),
            _ => {
                let Some(change) = act.change() else {
                    return;
                };
                if self.in_transaction {
                    self.waiting.push(change);
                } else {
                    apply(change, rows);
                }
            }
        }
    }

    pub fn commit(&mut self, rows: &mut Rows) {
        for change in self.waiting.drain(..) {
            apply(change, rows);
        }
        self.in_transaction = false;
    }

    /// The transaction is taken back: its changes go
    pub fn take_back(&mut self) {
        self.waiting.clear();
        self.in_transaction = false;
    }
}

// WHY the changes of the two tabs may be applied in any order: the second tab only adds to rows the script never adds or
// deletes, and adding is the same in any order
fn apply(change: Change, rows: &mut Rows) {
    match change {
        Change::Insert(id, v) => {
            rows.insert(id, v);
        }
        Change::Add(id, by) => {
            if let Some(v) = rows.get_mut(&id) {
                *v += by;
            }
        }
        Change::Delete(id) => {
            rows.remove(&id);
        }
    }
}

/// How the script is ended
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// Stop: cancel_query, asked again every 100 ms while the run goes on, as the page does
    Stop,
    /// The tab is closed: the page asks to stop and ends the session at once
    ClosedTab,
    /// The connection is closed: Driver::close
    ClosedConnection,
    /// The end of the app: Driver::close, and what is not done in 3 s goes with the process
    EndOfApp,
}

/// When the script is ended
#[derive(Clone, Copy, Debug)]
pub enum Moment {
    /// ms after the run is sent
    Soon { ms: u64 },
    /// While the slow statement at this place runs (seen from outside; SQLite: by its time)
    During { at: usize },
    /// Around the end of the slow statement at this place, shift ms after it
    NearEnd { at: usize, shift: i64 },
    /// After the run has ended
    AfterEnd,
}

pub struct Plan {
    /// The run before the script: it opens the session, and may leave a transaction open (empty: none)
    pub before: Vec<Act>,
    /// The script of a second tab that waits for the held row (empty: none)
    pub second: Vec<Act>,
    /// None: the second tab starts before the script and waits for the transaction of the run before; Some(at): it starts
    /// while the slow write at that place of the script runs, and waits for that statement
    pub second_waits_for: Option<usize>,
    pub script: Vec<Act>,
    pub way: Way,
    pub moment: Moment,
    /// After a Stop that leaves a transaction open: it is committed, else rolled back
    pub commits_after: bool,
}

/// The plan of a seed
pub fn plan(kind: &str, seed: u64, rng: &mut Rng) -> Plan {
    let before = match rng.below(100) {
        0..=24 => Vec::new(),
        25..=54 => vec![Act::Add { id: 2, by: 1 }],
        _ => vec![
            Act::Begin,
            Act::Add {
                id: HELD_ROW,
                by: 1,
            },
        ],
    };
    let holds = matches!(before.first(), Some(Act::Begin));
    let second = match rng.chance(60) {
        false => Vec::new(),
        true if rng.chance(50) => vec![Act::Add {
            id: HELD_ROW,
            by: SECOND_ADDS[0],
        }],
        true => vec![
            Act::Begin,
            Act::Add {
                id: HELD_ROW,
                by: SECOND_ADDS[0],
            },
            Act::Add {
                id: SECOND_ROW,
                by: SECOND_ADDS[1],
            },
            Act::Commit,
        ],
    };
    let mut script = Writer::new(kind, seed, holds, rng).script();
    let slows: Vec<usize> = (0..script.len())
        .filter(|at| script[*at].is_slow())
        .collect();
    let way = match rng.below(100) {
        0..=34 => Way::Stop,
        35..=59 => Way::ClosedTab,
        60..=84 => Way::ClosedConnection,
        _ => Way::EndOfApp,
    };
    // WHY the first slow statement for SQLite: its moment is found by its time, and the time of one before it is not known
    let during = if kind == "sqlite" {
        slows[0]
    } else {
        *rng.pick(&slows)
    };
    let mut moment = match rng.below(100) {
        0..=19 => Moment::Soon {
            ms: 2 + rng.below(25) as u64,
        },
        20..=64 => Moment::During { at: during },
        65..=89 => Moment::NearEnd {
            at: *rng.pick(&slows),
            shift: rng.below(45) as i64 - 20,
        },
        _ => Moment::AfterEnd,
    };
    // The row the second tab waits for: the one the run before holds, else the one a slow write holds while it runs (the
    // stop comes then: what the cancel of that statement frees must not let the second tab go on)
    let second_waits_for = (!holds && !second.is_empty()).then(|| {
        script[during].hold_row(1 + rng.below(9) as i64);
        moment = Moment::During { at: during };
        during
    });
    Plan {
        before,
        second,
        second_waits_for,
        script,
        way,
        moment,
        commits_after: rng.chance(70),
    }
}

/// The script of the first tab
struct Writer<'a> {
    kind: &'a str,
    seed: u64,
    rng: &'a mut Rng,
    in_transaction: bool,
    next_id: i64,
    slows: usize,
}

impl<'a> Writer<'a> {
    fn new(kind: &'a str, seed: u64, in_transaction: bool, rng: &'a mut Rng) -> Self {
        Self {
            kind,
            seed,
            rng,
            in_transaction,
            next_id: FIRST_NEW_ID,
            slows: 0,
        }
    }

    fn script(mut self) -> Vec<Act> {
        let count = 2 + self.rng.below(MOST_STATEMENTS - 1);
        let mut acts: Vec<Act> = (0..count).map(|_| self.act()).collect();
        if !acts.iter().any(Act::is_slow) {
            let at = self.rng.below(acts.len() + 1);
            let slow = self.slow();
            acts.insert(at, slow);
        }
        // WHY: a stop must have something to keep from the table
        let first_slow = acts.iter().position(Act::is_slow).unwrap_or(0);
        let matters = |act: &Act| act.change().is_some() || matches!(act, Act::Commit);
        if !acts[first_slow + 1..].iter().any(matters) {
            let insert = self.insert();
            acts.push(insert);
        }
        acts
    }

    fn act(&mut self) -> Act {
        let roll = self.rng.below(100);
        if self.in_transaction {
            return match roll {
                0..=14 => {
                    self.in_transaction = false;
                    Act::Commit
                }
                15..=24 => {
                    self.in_transaction = false;
                    Act::Rollback
                }
                25..=69 => self.change(),
                _ => self.slow(),
            };
        }
        match roll {
            0..=24 => {
                self.in_transaction = true;
                Act::Begin
            }
            25..=74 => self.change(),
            _ => self.slow(),
        }
    }

    fn change(&mut self) -> Act {
        match self.rng.below(3) {
            0 => self.insert(),
            1 => Act::Add {
                id: self.row(),
                by: 1 + self.rng.below(9) as i64,
            },
            _ => Act::Delete {
                id: *self.rng.pick(&DELETABLE),
            },
        }
    }

    fn insert(&mut self) -> Act {
        self.next_id += 1;
        Act::Insert {
            id: self.next_id,
            v: self.rng.below(50) as i64,
        }
    }

    /// A row the script may add to: a kept one too (the second tab only adds to the held one)
    fn row(&mut self) -> i64 {
        match self.rng.below(5) {
            0 | 1 => *self.rng.pick(&KEPT),
            _ => *self.rng.pick(&DELETABLE),
        }
    }

    fn slow(&mut self) -> Act {
        self.slows += 1;
        // (no "_" in it: a LIKE would read it as any letter)
        let mark = format!("slowmark{}x{}x", self.seed, self.slows);
        let ms = *self.rng.pick(&SLOW_MS);
        let how = match self.rng.below(100) {
            0..=39 => Slowness::Read,
            40..=69 if self.kind == "postgres" => Slowness::Catching,
            _ => Slowness::Write {
                id: *self.rng.pick(&KEPT),
                by: 1 + self.rng.below(9) as i64,
            },
        };
        Act::Slow { mark, ms, how }
    }
}
