// Bismillah
//
// mysql_sessions.rs - Ozden DB v0.3
// THE SESSIONS OF THE SQL TABS: each tab keeps a connection of its own from one run to the next, so START TRANSACTION
// and COMMIT can be in two runs, and a SET or a temporary table stays for the next run. Not from the pool of the
// driver: a tab may keep its connection for hours, and the pool is small. A connection the server closed while no
// transaction was open is opened again without a word; one closed with a transaction open is said, never hidden.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::DbResult;
use mysql_async::prelude::*;
use mysql_async::{Conn, Opts};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// WHY a limit: a connection whose network is gone (a sleep, a VPN) would wait for the timeout of TCP
const PING_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const LOST_TEXT: &str = "The connection of this tab was lost (the server or the network closed it) while a \
     transaction was open: the server took it back, so its changes are not saved. Run again to start a new session.";
pub(crate) const LOST_IN_RUN_TEXT: &str =
    "The connection of this tab was lost during the run. A transaction it had \
     open is taken back by the server: its changes are not saved.";

/// The connection of a tab, and whether a transaction is open in it (read after every run)
pub(crate) struct QuerySession {
    pub conn: Conn,
    pub in_transaction: bool,
}

/// A session, locked while one of its runs goes on (None: not opened yet, or lost)
pub(crate) type SessionSlot = Arc<tokio::sync::Mutex<Option<QuerySession>>>;

#[derive(Default)]
pub(crate) struct QuerySessions {
    slots: Mutex<HashMap<String, SessionSlot>>,
}

impl QuerySessions {
    /// The session of a tab (made empty the first time)
    pub fn slot(&self, key: &str) -> SessionSlot {
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        slots.entry(key.to_string()).or_default().clone()
    }

    pub fn take(&self, key: &str) -> Option<SessionSlot> {
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        slots.remove(key)
    }

    pub fn take_all(&self) -> Vec<SessionSlot> {
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        slots.drain().map(|(_, slot)| slot).collect()
    }
}

/// Makes the connection of a session ready for a run: opened on its first run, opened again when the server closed it
/// with no transaction open. Err(LOST_TEXT): it was closed with a transaction open (the session is empty after it).
pub(crate) async fn make_ready(
    session: &mut Option<QuerySession>,
    opts: &Opts,
    connect_timeout: Duration,
) -> DbResult<()> {
    if let Some(open) = session.as_mut() {
        let answered = tokio::time::timeout(PING_TIMEOUT, open.conn.ping()).await;
        if matches!(answered, Ok(Ok(()))) {
            return Ok(());
        }
        let was_open = open.in_transaction;
        *session = None;
        if was_open {
            return Err(LOST_TEXT.to_string());
        }
    }
    let conn = match tokio::time::timeout(connect_timeout, Conn::new(opts.clone())).await {
        Ok(result) => result.map_err(crate::mysql::describe)?,
        Err(_) => {
            return Err(format!(
                "The server did not answer in {} s.",
                connect_timeout.as_secs()
            ))
        }
    };
    *session = Some(QuerySession {
        conn,
        in_transaction: false,
    });
    Ok(())
}

/// Ends a session: a transaction still open is taken back (never committed without the person), then it disconnects
pub(crate) async fn end_session(slot: SessionSlot) {
    let mut held = slot.lock().await;
    let Some(mut session) = held.take() else {
        return;
    };
    if session.in_transaction {
        let _ = session.conn.query_drop("ROLLBACK").await;
    }
    let _ = session.conn.disconnect().await;
}
