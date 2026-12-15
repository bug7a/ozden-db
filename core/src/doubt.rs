// Bismillah
//
// doubt.rs - Ozden DB v0.4
// A SAVE WITHOUT AN ANSWER: the server was lost after the COMMIT was sent, so the rows may be written or not. WHY it can
// not be an error like the others: the person would save again, and every new row would be in the table twice. The driver
// asks the server on a new connection whether the transaction was committed (each driver with a witness of its own);
// while the server does not answer, or when nothing can tell any more, the Save stays in doubt, and the next Save of the
// same changes asks first.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{DbResult, TableEdits};
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

/// The start of the error the page knows a Save in doubt by (ui/table-tab.js)
const SAVE_IN_DOUBT: &str = "SAVE_IN_DOUBT ";
const IN_DOUBT_TEXT: &str =
    "The connection was lost at the very end of the Save, and the server does not answer yet: the changes may be \
     written or not. They stay here. Press Save again when the server is back: it asks first, so nothing is written \
     twice.";
const NOT_KNOWN_TEXT: &str =
    "The connection was lost at the very end of the Save, and nothing can tell any more whether it was done: the \
     changes may be written or not. They stay here, and Save does not write them a second time: Discard reads the \
     rows as they are in the table, then make again what is missing.";
pub(crate) const NOT_SAVED_TEXT: &str =
    "The connection was lost during the Save: nothing is saved. Save again.";
pub(crate) const IMPORT_IN_DOUBT_TEXT: &str =
    "The connection was lost at the very end of the import: the rows may be in the table or not. Look at the table \
     before you import the file again, else the rows may be there twice.";

const ASKS: usize = 6;
const ASK_PAUSE: Duration = Duration::from_secs(1);
/// WHY a limit of its own: a connection that opens to nowhere would hold the Save for minutes
const ASK_TIME: Duration = Duration::from_secs(5);

/// Why a Save is not done
pub(crate) enum SaveError<W> {
    /// Nothing of it is in the table (or the text says what is)
    Failed(String),
    /// The COMMIT had no answer; what tells later whether it was done (None: nothing can)
    NoAnswer(Option<W>),
}

impl<W> From<String> for SaveError<W> {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// What the server says of a Save whose answer was lost
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Answer {
    Written,
    NotWritten,
    /// Nothing can tell any more (another session changed the row since)
    NotKnown,
}

impl From<bool> for Answer {
    fn from(is_written: bool) -> Self {
        match is_written {
            true => Self::Written,
            false => Self::NotWritten,
        }
    }
}

/// A Save in doubt: its changes, and what tells whether they were written
struct Doubt<W> {
    database: String,
    table: String,
    edits: TableEdits,
    witness: W,
}

/// The Saves in doubt of a connection. WHY each with its changes: a table may be open in two tabs, and a Save of one
/// says nothing of the changes of the other
pub(crate) struct Doubts<W>(Mutex<Vec<Doubt<W>>>);

impl<W> Default for Doubts<W> {
    fn default() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

impl<W: Clone> Doubts<W> {
    // WHY into_inner: a panic in another thread must not stop every later Save
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<Doubt<W>>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// true: edits are the same changes again (TableEdits::is_again), and the server says they are written. Err: it
    /// does not answer, or nothing is known of them: they are not written a second time
    pub(crate) async fn is_written_already<F>(
        &self,
        database: &str,
        table: &str,
        edits: &TableEdits,
        ask: impl Fn(W) -> F,
    ) -> DbResult<bool>
    where
        F: Future<Output = Option<Answer>>,
    {
        if !edits.is_again {
            return Ok(false);
        }
        let witness = self.take(database, table, edits);
        self.settle(database, table, edits, witness, ask).await
    }

    /// WHY the last one: the same changes may have been in doubt before, and let go by the person
    fn take(&self, database: &str, table: &str, edits: &TableEdits) -> Option<W> {
        let mut list = self.list();
        let place = list.iter().rposition(|doubt| {
            doubt.database == database
                && doubt.table == table
                && doubt.edits.has_same_changes(edits)
        })?;
        Some(list.remove(place).witness)
    }

    /// Asks until the server says whether the Save was written: true (it was), false (it was not). Err: it does not
    /// answer (the doubt is kept), or nothing can tell
    pub(crate) async fn settle<F>(
        &self,
        database: &str,
        table: &str,
        edits: &TableEdits,
        witness: Option<W>,
        ask: impl Fn(W) -> F,
    ) -> DbResult<bool>
    where
        F: Future<Output = Option<Answer>>,
    {
        let Some(witness) = witness else {
            return Err(not_known());
        };
        match ask_again(|| ask(witness.clone())).await {
            Some(Answer::Written) => return Ok(true),
            Some(Answer::NotWritten) => return Ok(false),
            Some(Answer::NotKnown) => return Err(not_known()),
            None => {}
        }
        self.list().push(Doubt {
            database: database.to_string(),
            table: table.to_string(),
            edits: edits.clone(),
            witness,
        });
        Err(format!("{SAVE_IN_DOUBT}{IN_DOUBT_TEXT}"))
    }
}

/// WHY in doubt too: a plain error would let the page call the changes unsaved, and its next Save write them again
fn not_known() -> String {
    format!("{SAVE_IN_DOUBT}{NOT_KNOWN_TEXT}")
}

/// WHY more than once: the server may be starting again, or may not have seen yet that the old connection is gone
async fn ask_again<F>(ask: impl Fn() -> F) -> Option<Answer>
where
    F: Future<Output = Option<Answer>>,
{
    for attempt in 0..ASKS {
        if attempt > 0 {
            tokio::time::sleep(ASK_PAUSE).await;
        }
        let answer = tokio::time::timeout(ASK_TIME, ask()).await;
        if let Ok(Some(answer)) = answer {
            return Some(answer);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Save that nothing can tell stays in doubt on the page too: its tab is not called unsaved, and the same changes
    /// are not written a second time without a word
    #[tokio::test]
    async fn a_save_nobody_can_tell_stays_in_doubt() {
        let doubts = Doubts::<u8>::default();
        let edits = TableEdits {
            is_again: true,
            ..Default::default()
        };
        let not_known = |_| async { Some(Answer::NotKnown) };
        let without_witness = doubts.settle("db", "t", &edits, None, not_known).await;
        let asked = doubts.settle("db", "t", &edits, Some(1), not_known).await;
        for error in [without_witness, asked] {
            let error = error.unwrap_err();
            assert!(error.starts_with(SAVE_IN_DOUBT), "{error}");
            assert!(error.contains("may be written or not"), "{error}");
        }
    }
}
