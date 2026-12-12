// Bismillah
//
// doubt.rs - Ozden DB v0.4
// A SAVE WITHOUT AN ANSWER: the server was lost after the COMMIT was sent, so the rows may be written or not. WHY it can
// not be an error like the others: the person would save again, and every new row would be in the table twice. The driver
// asks the server on a new connection whether the transaction was committed (each driver with a witness of its own);
// while the server does not answer, the Save stays in doubt, and the next Save of the same changes asks first.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;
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
    "The connection was lost at the very end of the Save: the changes may be written or not. Look at the table in an \
     SQL tab before you save again, else a new row may be there twice.";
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

/// What the last Save in doubt of each table left
pub(crate) struct Doubts<W>(Mutex<HashMap<String, W>>);

impl<W> Default for Doubts<W> {
    fn default() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
}

impl<W> Doubts<W> {
    // WHY into_inner: a panic in another thread must not stop every later Save
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, W>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The doubt of a table, which is over for the map: a Save of other changes does not ask for an older one
    pub(crate) fn take(&self, database: &str, table: &str) -> Option<W> {
        self.map().remove(&name_of(database, table))
    }

    /// Asks until the server says whether the Save was written: true (it was), false (it was not). Err: it does not
    /// answer (the doubt is kept), or nothing can tell
    pub(crate) async fn settle<F>(
        &self,
        database: &str,
        table: &str,
        witness: Option<W>,
        ask: impl Fn(W) -> F,
    ) -> Result<bool, String>
    where
        W: Clone,
        F: Future<Output = Option<bool>>,
    {
        let Some(witness) = witness else {
            return Err(NOT_KNOWN_TEXT.to_string());
        };
        if let Some(is_written) = ask_again(|| ask(witness.clone())).await {
            return Ok(is_written);
        }
        self.map().insert(name_of(database, table), witness);
        Err(format!("{SAVE_IN_DOUBT}{IN_DOUBT_TEXT}"))
    }
}

/// WHY more than once: the server may be starting again, or may not have seen yet that the old connection is gone
async fn ask_again<F>(ask: impl Fn() -> F) -> Option<bool>
where
    F: Future<Output = Option<bool>>,
{
    for attempt in 0..ASKS {
        if attempt > 0 {
            tokio::time::sleep(ASK_PAUSE).await;
        }
        let answer = tokio::time::timeout(ASK_TIME, ask()).await;
        if let Ok(Some(is_written)) = answer {
            return Some(is_written);
        }
    }
    None
}

fn name_of(database: &str, table: &str) -> String {
    format!("{database}\u{0}{table}")
}
