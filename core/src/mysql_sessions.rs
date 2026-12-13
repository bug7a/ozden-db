// Bismillah
//
// mysql_sessions.rs - Ozden DB v0.3
// THE SESSIONS OF THE SQL TABS: each tab keeps a connection of its own from one run to the next, so START TRANSACTION
// and COMMIT can be in two runs, and a SET or a temporary table stays for the next run. Not from the pool of the
// driver: a tab may keep its connection for hours, and the pool is small. A connection the server closed is opened
// again, and that is always said: by the run that goes on in the new one (NEW_SESSION_TEXT), or, when a transaction was
// open or autocommit was off, by an error before anything runs.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{DbResult, QueryRun};
use mysql_async::consts::StatusFlags;
use mysql_async::prelude::*;
use mysql_async::{Conn, Opts};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// WHY a limit: a connection whose network is gone (a sleep, a VPN) would wait for the timeout of TCP
const PING_TIMEOUT: Duration = Duration::from_secs(5);
/// ER_QUERY_INTERRUPTED: KILL QUERY stopped the statement
const INTERRUPTED_ERROR: u16 = 1317;
pub(crate) const LOST_TEXT: &str = "The connection of this tab was lost (the server or the network closed it) while a \
     transaction was open: the server took it back, so its changes are not saved. Run again to start a new session: \
     the SETs, the variables and the temporary tables of this one are gone too.";
// WHY "may be done": the server may have done the statement (a COMMIT, an INSERT) whose answer did not come
pub(crate) const LOST_IN_RUN_TEXT: &str =
    "The connection of this tab was lost during the run. The last statement may be done or not, a COMMIT too: look at \
     the data before you run it again. The server takes back a transaction that got no COMMIT. The next run starts a \
     new session: the SETs, the variables and the temporary tables of this one are gone.";
/// A run that went on in a new session (QueryRun::session_note)
pub(crate) const NEW_SESSION_TEXT: &str =
    "New session: the connection of this tab was lost since its last run. Its SETs, \
     variables and temporary tables are gone.";

const LOST_IDLE_TEXT: &str =
    "The connection of this tab was lost (the server or the network closed it). Nothing ran, and the SETs, the \
     variables and the temporary tables of its session are gone.";
// WHY said: the next run opens a new session, and what it changes would be saved at once, with no ROLLBACK for it
pub(crate) const AUTOCOMMIT_WAS_OFF_TEXT: &str =
    " This tab had autocommit off: a new session starts as the server is set (most save each statement at once). Run \
     SET autocommit = 0 again before your changes.";

/// What the server says of a session after a run
#[derive(Clone, Copy, Debug)]
pub(crate) struct SessionState {
    pub in_transaction: bool,
    /// false: SET autocommit = 0 was run in it (its changes wait for a COMMIT)
    pub has_autocommit: bool,
}

impl SessionState {
    /// text, and that its autocommit was off
    pub fn lost_text(&self, text: &str) -> String {
        if self.has_autocommit {
            return text.to_string();
        }
        format!("{text}{AUTOCOMMIT_WAS_OFF_TEXT}")
    }
}

/// The connection of a tab, and its state after its last run
pub(crate) struct QuerySession {
    pub conn: Conn,
    pub state: SessionState,
}

/// A session of an SQL tab
#[derive(Default)]
pub(crate) struct TabSession {
    /// None: not opened yet, or lost
    pub open: Option<QuerySession>,
    /// The state of a connection that was lost, until it is said. WHY kept: the new one may not open at the first try
    /// (a network that comes back late), and the run that opens it must still know
    pub lost: Option<SessionState>,
}

/// A session, locked while one of its runs goes on
pub(crate) type SessionSlot = Arc<tokio::sync::Mutex<TabSession>>;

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
/// with no transaction open (session.lost: the run still has to say it). Err(LOST_TEXT): it was closed with a
/// transaction open, or with its autocommit off (the session is empty, or a new one, after it).
pub(crate) async fn make_ready(
    session: &mut TabSession,
    opts: &Opts,
    connect_timeout: Duration,
) -> DbResult<()> {
    if let Some(open) = session.open.as_mut() {
        if answers(&mut open.conn).await {
            return Ok(());
        }
        let state = open.state;
        session.open = None;
        if state.in_transaction {
            session.lost = None;
            return Err(state.lost_text(LOST_TEXT));
        }
        session.lost = Some(state);
    }
    let mut conn = match tokio::time::timeout(connect_timeout, Conn::new(opts.clone())).await {
        Ok(result) => result.map_err(crate::mysql::describe)?,
        Err(_) => {
            return Err(format!(
                "The server did not answer in {} s.",
                connect_timeout.as_secs()
            ))
        }
    };
    // WHY the new session is asked too: a server may start every session with its autocommit off, and nothing changed
    let state = read_state(&mut conn).await.unwrap_or(SessionState {
        in_transaction: false,
        has_autocommit: true,
    });
    session.open = Some(QuerySession { conn, state });
    match session.lost {
        Some(lost) if !lost.has_autocommit && state.has_autocommit => {
            session.lost = None;
            Err(lost.lost_text(LOST_IDLE_TEXT))
        }
        _ => Ok(()),
    }
}

/// Says in run that it went on in a new session. false: the run after it says it again: this one only asked about an
/// UPDATE of every row, and the answer to a yes takes its place on the page
pub(crate) fn say_new_session(run: &mut QueryRun) -> bool {
    run.session_note = Some(NEW_SESSION_TEXT.to_string());
    !run.every_row
}

/// true: the server still answers on conn
pub(crate) async fn answers(conn: &mut Conn) -> bool {
    let answered = tokio::time::timeout(PING_TIMEOUT, conn.ping()).await;
    matches!(answered, Ok(Ok(())))
}

/// The state of the session of conn (None: the connection does not answer)
pub(crate) async fn read_state(conn: &mut Conn) -> Option<SessionState> {
    // WHY DO 0: a statement that only answers OK, whose flags say the state
    let mut answer = conn.query_drop("DO 0").await;
    // WHY again: a Stop that reaches the server after its statement ended stops this one
    if matches!(&answer, Err(mysql_async::Error::Server(error)) if error.code == INTERRUPTED_ERROR)
    {
        answer = conn.query_drop("DO 0").await;
    }
    answer.ok()?;
    Some(told_state(conn))
}

/// The state the last OK of the server told
pub(crate) fn told_state(conn: &Conn) -> SessionState {
    let flags = conn
        .last_ok_packet()
        .map(|ok| ok.status_flags())
        .unwrap_or(StatusFlags::SERVER_STATUS_AUTOCOMMIT);
    SessionState {
        in_transaction: flags.contains(StatusFlags::SERVER_STATUS_IN_TRANS),
        has_autocommit: flags.contains(StatusFlags::SERVER_STATUS_AUTOCOMMIT),
    }
}

/// Ends a session: a transaction still open is taken back (never committed without the person), then it disconnects
pub(crate) async fn end_session(slot: SessionSlot) {
    let mut held = slot.lock().await;
    let Some(mut session) = held.open.take() else {
        return;
    };
    if session.state.in_transaction {
        let _ = session.conn.query_drop("ROLLBACK").await;
    }
    let _ = session.conn.disconnect().await;
}
