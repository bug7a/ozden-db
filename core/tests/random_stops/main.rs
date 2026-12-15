// Bismillah
//
// random_stops/main.rs - Ozden DB v0.4
// A RANDOM STOP, on the three kinds: an SQL tab runs a script nobody chose (a transaction, rows added, changed and deleted,
// COMMIT, ROLLBACK, slow statements), sometimes after a run that left a transaction open, and sometimes while a second tab
// waits for a row the first one holds (in that transaction, or in a slow write that runs); at a random moment (soon after
// Run, while a slow statement runs, around its end, after the run) the script is ended in one of the ways of the app:
// Stop, the tab closed, the connection closed, the end of the app. The app reaches its server through a late wire
// (wire.rs): its cancels land in an order nobody chose. Then the table, read past the app (outside.rs), must be what the
// answers said:
//   - what is stopped writes no more: no statement after the one that ran at the stop, nothing that waited for a lock;
//   - the answer of a run tells the truth: the statements it says are done (their changes are there, or wait in the
//     transaction it says is open), the error of a run that did not do all of them;
//   - a transaction a closed tab, connection or app had open is taken back, and holds no lock;
//   - after a Stop the same tab runs again (it is not refused as stopped), after a closed tab another tab does.
// What is known and not fixed yet is counted, not failed: KNOWN_STOP_ERRORS, SILENT_TAKE_BACK.
//
// A seed plays the same acts again: OZDEN_DB_SEEDS=17 (or 1-300) OZDEN_DB_KINDS=mysql cargo test -p ozden-db-core
// --test random_stops -- --nocapture; OZDEN_DB_SHOW=1 prints the acts and the answers of each seed. The moment of a stop is
// a time, so a seed plays the same acts, not always the same instant: a race it finds shows in some of many seeds.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod acts;
#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;
#[path = "../random_database/maker.rs"]
#[allow(dead_code)]
mod maker;
mod outside;
#[path = "../dump/samples.rs"]
#[allow(dead_code)]
mod samples;
mod wire;

use acts::{Act, Moment, Plan, Rows, Session, Way};
use maker::Rng;
use outside::Outside;
use ozden_db_core::{
    connect, create_sqlite_file, CellValue, ConnectionSettings, Driver, QueryRun, Secrets, SshTrust,
};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;
use wire::LateWire;

const FIRST_SEED: u64 = 1;
const LAST_SEED: u64 = 6;
/// The sessions: the tab of the script, the tab that waits for its row, a tab opened after the first one is closed
const TAB: &str = "tab-a";
const SECOND_TAB: &str = "tab-b";
const OTHER_TAB: &str = "tab-c";
/// The time between two asks of a Stop (QUERY_STOP_WAIT of ui/query-tab.js)
const STOP_PAUSE: Duration = Duration::from_millis(100);
/// How long the end of the app waits for its connections (END_LIMIT of src-tauri/src/connections.rs)
const END_LIMIT: Duration = Duration::from_secs(3);
/// A run that has not ended this long after its stop does not end
const RUN_LIMIT: Duration = Duration::from_secs(20);
/// How often the server is asked what runs, and how long at most
const LOOK_PAUSE: Duration = Duration::from_millis(5);
const LOOK_LIMIT: Duration = Duration::from_secs(10);
/// A stop is sure to come while a slow statement runs when it is sent this long before the statement would end by
/// itself, counted from the earliest moment it may have begun (the slow statements take 400 ms at least)
const STOP_MARGIN: Duration = Duration::from_millis(200);
/// SQLite (no server to ask): a slow statement that comes first after statements of microseconds runs this long after
/// Run
const SQLITE_DURING: Duration = Duration::from_millis(150);
/// SQLite: the time the second tab gets to start waiting for the file
const SQLITE_WAITING: Duration = Duration::from_millis(150);
/// What the waiting statement of the second tab has in its text (only it adds 100)
const SECOND_WAITS_TEXT: &str = "SET v = v + 100 WHERE";
/// PostgreSQL: COMMIT of a transaction an error stopped (NOT_COMMITTED_TEXT of postgres.rs)
const SAVED_NOTHING_TEXT: &str = "saved nothing";
/// The errors of a Stop that are known and not fixed yet: counted, not failed (a fixed one leaves the list). MySQL: the KILL
/// of a Stop comes after a closed tab has ended its session, whose query had seen the mark already (its thread is gone)
const KNOWN_STOP_ERRORS: &[&str] = &[];
/// The kinds whose Stop may take back the open transaction of the tab with no notice: known and not fixed yet (counted, not
/// failed). SQLite takes back the whole transaction of an INSERT, UPDATE or DELETE that is stopped
const SILENT_TAKE_BACK: &[&str] = &[];

/// PostgreSQL: a slow write that holds its row while it sleeps (an UPDATE locks it only after it has worked out the value)
const SLOW_WRITE: &str =
    "CREATE FUNCTION slow_write(row_id integer, by integer, ms integer) RETURNS integer \
     LANGUAGE plpgsql AS $$ BEGIN \
     UPDATE tasks SET v = v + by WHERE id = row_id; \
     PERFORM pg_sleep(ms / 1000.0); \
     RETURN 0; END $$";

/// PostgreSQL: a routine that catches the first cancel and ends 300 ms after it, as a routine of a person may: the stop
/// of the script must come from the mark of the app, between two statements
const SLOW_CATCHING: &str = "CREATE FUNCTION slow_catching(ms integer) RETURNS integer LANGUAGE plpgsql AS $$ \
     DECLARE ends timestamptz := clock_timestamp() + ms * interval '1 millisecond'; caught boolean := false; \
     BEGIN LOOP \
     BEGIN \
     WHILE clock_timestamp() < ends LOOP PERFORM pg_sleep(0.01); END LOOP; \
     RETURN 0; \
     EXCEPTION WHEN query_canceled THEN \
     IF NOT caught THEN ends := clock_timestamp() + interval '300 milliseconds'; caught := true; END IF; \
     END; \
     END LOOP; END $$";

/// "17", "1-200" or "3,9,20-30"
fn seeds() -> Vec<u64> {
    let Ok(text) = std::env::var("OZDEN_DB_SEEDS") else {
        return (FIRST_SEED..=LAST_SEED).collect();
    };
    text.split(',')
        .flat_map(|part| {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let number = |text: &str| text.trim().parse::<u64>().expect("a seed is a number");
            number(first)..=number(last)
        })
        .collect()
}

fn is_asked(kind: &str) -> bool {
    std::env::var("OZDEN_DB_KINDS").map_or(true, |kinds| kinds.split(',').any(|one| one == kind))
}

fn is_shown() -> bool {
    std::env::var("OZDEN_DB_SHOW").is_ok()
}

#[derive(Debug, Default)]
struct Counts {
    seeds: usize,
    /// Scripts that did not do all their statements
    stopped: usize,
    /// Moments seen from outside: the stop came while that statement ran
    sure: usize,
    /// The end of the app came before its connection was closed
    ended_late: usize,
    /// A Stop that took back the transaction itself (SQLite, a write stopped in it)
    taken_back: usize,
    /// A Stop that answered an error of KNOWN_STOP_ERRORS
    known_stop_errors: usize,
}

async fn play(kind: &'static str) {
    if !is_asked(kind) {
        return;
    }
    let mut failures = Vec::new();
    let mut counts = Counts::default();
    let wire = match kind {
        "mysql" => Some(LateWire::to(server_of(common::settings())).await),
        "postgres" => Some(LateWire::to(server_of(samples::postgres_settings())).await),
        _ => None,
    };
    for seed in seeds() {
        counts.seeds += 1;
        if let Some(wire) = &wire {
            wire.reseed(seed);
        }
        if let Err(what) = play_seed(kind, seed, wire.as_ref(), &mut counts).await {
            failures.push(format!("{kind} seed {seed}: {what}"));
        }
    }
    println!("{kind}: {counts:?}");
    // WHY: stops that all come after the end would test nothing and pass
    assert!(
        counts.stopped * 3 >= counts.seeds,
        "{kind}: few scripts were stopped in their middle: {counts:?}"
    );
    assert!(
        failures.is_empty(),
        "{} failures\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

fn server_of(settings: ConnectionSettings) -> String {
    format!("{}:{}", settings.host, settings.port)
}

/// wire: the late wire the app connects through (SQLite: none)
async fn play_seed(
    kind: &'static str,
    seed: u64,
    wire: Option<&LateWire>,
    counts: &mut Counts,
) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let plan = acts::plan(kind, seed, &mut rng);
    let place = Place::make(kind, seed).await;
    let outside = Outside::open(kind, &place.name, &place.file).await;
    let mut log = Log::of(&plan, kind);
    let mut app = Some(Arc::<dyn Driver>::from(place.connect(wire).await));
    let result = play_plan(&place, &outside, &plan, &mut app, &mut log, counts).await;
    if let Some(driver) = app {
        driver.close().await;
    }
    outside.end().await;
    place.remove().await;
    if is_shown() {
        println!("--- {kind} seed {seed}\n{}", log.lines.join("\n"));
    }
    result.map_err(|what| format!("{what}\n{}", log.lines.join("\n")))
}

/// app: the connection of the app under test (None after the end of the app: the process is gone)
async fn play_plan(
    place: &Place,
    outside: &Outside,
    plan: &Plan,
    app: &mut Option<Arc<dyn Driver>>,
    log: &mut Log,
    counts: &mut Counts,
) -> Result<(), String> {
    let kind = place.kind;
    let text = |acts: &[Act]| acts::script_text(acts, kind, sqlite_steps(kind));
    let mut rows = acts::first_rows();
    let mut tab = Session::default();
    if !plan.before.is_empty() {
        let run = run_now(app_of(app), TAB, &place.name, &text(&plan.before)).await;
        log.answer("the run before", &run, plan.before.len());
        if !is_whole(&run, plan.before.len()) {
            return Err("the run before the script did not run whole".to_string());
        }
        for act in &plan.before {
            tab.did(act, &mut rows);
        }
    }
    let has_second = !plan.second.is_empty();
    let start_second = || spawn_run(app_of(app), SECOND_TAB, &place.name, text(&plan.second));
    let mut second = (has_second && plan.second_waits_for.is_none()).then(start_second);
    let mut second_waits = match &second {
        Some(run) => see_waiting(kind, outside, run).await,
        None => false,
    };
    let started = Instant::now();
    let run = spawn_run(app_of(app), TAB, &place.name, text(&plan.script));
    let running = match plan.second_waits_for {
        Some(at) if has_second => {
            let since = begun(plan, at, kind, outside, &run, started).await;
            let waiting = start_second();
            second_waits = see_waiting(kind, outside, &waiting).await;
            second = Some(waiting);
            since.map(|since| (at, since))
        }
        _ => reach(plan, kind, outside, &run, started).await,
    };
    // (sure: the stop comes while that statement runs, well before it would end by itself)
    let sure = running.and_then(|(at, since)| {
        let ends = since + Duration::from_millis(plan.script[at].ms());
        (Instant::now() + STOP_MARGIN <= ends && !run.is_finished()).then_some(at)
    });
    log.moment(sure, started);
    counts.sure += usize::from(sure.is_some());
    let ended = end_script(plan.way, kind, app_of(app), &run).await?;
    for error in &ended.known_errors {
        log.line(&format!("the Stop answered a known error: {error}"));
        counts.known_stop_errors += 1;
    }
    let ended_late = ended.is_late;
    let answer = if ended_late {
        log.line("the app ended before its connection was closed: what was not stopped goes with the process");
        counts.ended_late += 1;
        end_process(app, run, second.as_ref()).await;
        None
    } else {
        Some(finish(run, "the script").await?)
    };
    if let Some(run) = &answer {
        log.answer("the script", run, plan.script.len());
        check_said(run, plan.script.len(), "the script")?;
        counts.stopped += usize::from(run.results.len() < plan.script.len());
    }
    let script_counts = done_counts(plan, &answer, sure)?;
    let mut outcomes: Vec<(Rows, Session)> = script_counts
        .iter()
        .map(|done| {
            let (mut rows, mut tab) = (rows.clone(), tab.clone());
            for act in &plan.script[..*done] {
                tab.did(act, &mut rows);
            }
            (rows, tab)
        })
        .collect();
    match plan.way {
        Way::Stop => {
            let Some(run) = &answer else {
                return Err("no answer after a Stop".to_string());
            };
            after_stop(app_of(app), place, plan, run, &mut outcomes, log, counts).await?;
        }
        Way::ClosedTab => {
            take_back(&mut outcomes);
            after_closed_tab(app_of(app), place, &mut outcomes, log).await?;
        }
        Way::ClosedConnection | Way::EndOfApp => take_back(&mut outcomes),
    }
    let second_answer = match second {
        Some(run) if !ended_late => Some(finish(run, "the second tab").await?),
        _ => None,
    };
    let is_ordered = second_waits && place.says_its_waits;
    let expected = with_second(plan, &outcomes, &second_answer, sure, is_ordered, log)?;
    if kind != "sqlite" {
        wait_quiet(outside, plan).await?;
    }
    outside.locks_every_row().await?;
    let seen: Rows = outside.rows().await?.into_iter().collect();
    if !expected.contains(&seen) {
        return Err(format!(
            "the table is not what the answers say\n  seen:     {seen:?}\n  expected: {}",
            expected
                .iter()
                .map(|rows| format!("{rows:?}"))
                .collect::<Vec<_>>()
                .join("\n         or ")
        ));
    }
    Ok(())
}

fn app_of(app: &Option<Arc<dyn Driver>>) -> &Arc<dyn Driver> {
    app.as_ref().expect("the app runs")
}

/// The run of a tab, while the test goes on
fn spawn_run(
    driver: &Arc<dyn Driver>,
    tab: &str,
    database: &str,
    sql: String,
) -> JoinHandle<QueryRun> {
    let (driver, tab, database) = (driver.clone(), tab.to_string(), database.to_string());
    tokio::spawn(async move { run_now(&driver, &tab, &database, &sql).await })
}

/// A run of a tab (an error before its first statement: the error of the run)
async fn run_now(driver: &Arc<dyn Driver>, tab: &str, database: &str, sql: &str) -> QueryRun {
    match driver.run_in_session(tab, database, sql, true).await {
        Ok(run) => run,
        Err(error) => QueryRun {
            error: Some(error),
            ..QueryRun::default()
        },
    }
}

async fn finish(run: JoinHandle<QueryRun>, what: &str) -> Result<QueryRun, String> {
    match tokio::time::timeout(RUN_LIMIT, run).await {
        Ok(Ok(run)) => Ok(run),
        Ok(Err(error)) => Err(format!("{what}: {error}")),
        Err(_) => Err(format!(
            "{what} did not end {} s after its stop",
            RUN_LIMIT.as_secs()
        )),
    }
}

fn is_whole(run: &QueryRun, count: usize) -> bool {
    run.error.is_none() && run.results.len() == count && !run.answer_lost
}

/// The second tab starts to wait for the held row; true when it is seen waiting
async fn see_waiting(kind: &str, outside: &Outside, run: &JoinHandle<QueryRun>) -> bool {
    if kind == "sqlite" {
        tokio::time::sleep(SQLITE_WAITING).await;
        return !run.is_finished();
    }
    see_running(outside, SECOND_WAITS_TEXT, run, Instant::now())
        .await
        .is_some()
}

/// Waits until a statement with text runs on the server; the earliest moment it may have begun (since: not before it).
/// None: it was not seen
async fn see_running(
    outside: &Outside,
    text: &str,
    run: &JoinHandle<QueryRun>,
    since: Instant,
) -> Option<Instant> {
    let limit = Instant::now() + LOOK_LIMIT;
    let mut asked = since;
    loop {
        let asking = Instant::now();
        if outside.runs(text).await {
            return Some(asked);
        }
        if run.is_finished() || Instant::now() > limit {
            return None;
        }
        asked = asking;
        tokio::time::sleep(LOOK_PAUSE).await;
    }
}

/// Waits until the slow statement at that place of the script runs; the earliest moment it may have begun
async fn begun(
    plan: &Plan,
    at: usize,
    kind: &str,
    outside: &Outside,
    run: &JoinHandle<QueryRun>,
    started: Instant,
) -> Option<Instant> {
    if kind == "sqlite" {
        // (the first slow statement of the script: the ones before it take microseconds)
        tokio::time::sleep_until((started + SQLITE_DURING).into()).await;
        return (!run.is_finished()).then_some(started);
    }
    let mark = plan.script[at].mark().unwrap_or_default();
    see_running(outside, mark, run, started).await
}

/// Waits for the moment of the plan. Some: the slow statement that runs at that moment, and the earliest it may have begun
async fn reach(
    plan: &Plan,
    kind: &str,
    outside: &Outside,
    run: &JoinHandle<QueryRun>,
    started: Instant,
) -> Option<(usize, Instant)> {
    match plan.moment {
        Moment::Soon { ms } => {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            None
        }
        Moment::AfterEnd => {
            let limit = Instant::now() + RUN_LIMIT;
            while !run.is_finished() && Instant::now() < limit {
                tokio::time::sleep(LOOK_PAUSE).await;
            }
            None
        }
        Moment::During { at } => {
            let since = begun(plan, at, kind, outside, run, started).await;
            since.map(|since| (at, since))
        }
        Moment::NearEnd { at, shift } if kind == "sqlite" => {
            let slows = plan.script[..=at].iter().map(Act::ms).sum::<u64>();
            let end = (slows as i64 + shift).max(0) as u64;
            tokio::time::sleep_until((started + Duration::from_millis(end)).into()).await;
            None
        }
        Moment::NearEnd { at, shift } => {
            let mark = plan.script[at].mark().unwrap_or_default();
            if see_running(outside, mark, run, started).await.is_some() {
                let rest = (plan.script[at].ms() as i64 + shift).max(0) as u64;
                tokio::time::sleep(Duration::from_millis(rest)).await;
            }
            None
        }
    }
}

/// Ends the script in the way of the plan. true: the app ended before its connection was closed
async fn end_script(
    way: Way,
    kind: &str,
    driver: &Arc<dyn Driver>,
    run: &JoinHandle<QueryRun>,
) -> Result<Ended, String> {
    let mut ended = Ended::default();
    match way {
        Way::Stop => press_stop(driver, run, &mut ended).await?,
        // (the page asks to stop and ends the session at once: view.close of query-tab.js)
        Way::ClosedTab => {
            let pressed = press_stop(driver, run, &mut ended);
            tokio::join!(pressed, driver.close_session(TAB)).0?;
        }
        Way::EndOfApp if kind != "sqlite" => {
            ended.is_late = tokio::time::timeout(END_LIMIT, driver.close())
                .await
                .is_err();
        }
        // WHY SQLite closes as a connection at the end of the app: no server runs on after the process, and its threads
        // can not be ended here
        Way::ClosedConnection | Way::EndOfApp => driver.close().await,
    }
    Ok(ended)
}

/// How the script was ended
#[derive(Default)]
struct Ended {
    /// The end of the app came before its connection was closed
    is_late: bool,
    /// The errors of KNOWN_STOP_ERRORS a Stop answered
    known_errors: Vec<String>,
}

/// Stop as the page presses it: asked again every 100 ms until the run takes it or ends (QueryTab.stop; an error is
/// shown and it asks no more)
async fn press_stop(
    driver: &Arc<dyn Driver>,
    run: &JoinHandle<QueryRun>,
    ended: &mut Ended,
) -> Result<(), String> {
    while !run.is_finished() {
        match driver.cancel_query(TAB).await {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) if KNOWN_STOP_ERRORS.iter().any(|known| error.contains(known)) => {
                ended.known_errors.push(error);
                return Ok(());
            }
            Err(error) => return Err(format!("Stop: {error}")),
        }
        tokio::time::sleep(STOP_PAUSE).await;
    }
    Ok(())
}

/// The process of the app is gone: its runs and its connections with it
async fn end_process(
    app: &mut Option<Arc<dyn Driver>>,
    run: JoinHandle<QueryRun>,
    second: Option<&JoinHandle<QueryRun>>,
) {
    run.abort();
    let _ = run.await;
    if let Some(second) = second {
        second.abort();
        while !second.is_finished() {
            tokio::time::sleep(LOOK_PAUSE).await;
        }
    }
    *app = None;
}

/// The answer must say an error when it did not do all its statements, and none when it did
fn check_said(run: &QueryRun, count: usize, what: &str) -> Result<(), String> {
    let done = run.results.len();
    if done > count {
        return Err(format!("{what}: {done} results of {count} statements"));
    }
    if done < count && run.error.is_none() && run.notice.is_none() {
        return Err(format!(
            "{what} did {done} of its {count} statements and says no error"
        ));
    }
    if done == count && run.error.is_some() {
        return Err(format!(
            "{what} did all its {count} statements and says an error: {:?}",
            run.error
        ));
    }
    Ok(())
}

/// The counts of statements of the script that may be done: the one of its answer (and the next one when the answer was
/// lost), else what the moment tells
fn done_counts(
    plan: &Plan,
    answer: &Option<QueryRun>,
    sure: Option<usize>,
) -> Result<Vec<usize>, String> {
    let count = plan.script.len();
    // (a slow statement that only reads may end with no error when it is stopped: it changes nothing)
    let allowed = |at: usize| match plan.script[at].is_read() {
        true => vec![at, at + 1],
        false => vec![at],
    };
    let Some(run) = answer else {
        return Ok(match sure {
            Some(at) => allowed(at),
            None => (0..=count).collect(),
        });
    };
    let done = run.results.len();
    if let Some(at) = sure {
        if !allowed(at).contains(&done) {
            return Err(format!(
                "the stop came while statement {} ran (seen from outside), and the script says it did {done} statements",
                at + 1
            ));
        }
    }
    if run.answer_lost && done < count {
        return Ok(vec![done, done + 1]);
    }
    Ok(vec![done])
}

fn take_back(outcomes: &mut [(Rows, Session)]) {
    for (_, tab) in outcomes.iter_mut() {
        tab.take_back();
    }
}

/// After a Stop the tab is still open: the transaction it says is open is committed or rolled back, and a row is added;
/// each must run (not be refused as stopped), and the row is seen from outside (no transaction is open unknown)
async fn after_stop(
    driver: &Arc<dyn Driver>,
    place: &Place,
    plan: &Plan,
    run: &QueryRun,
    outcomes: &mut [(Rows, Session)],
    log: &mut Log,
    counts: &mut Counts,
) -> Result<(), String> {
    let is_open = outcomes.iter().any(|(_, tab)| tab.in_transaction);
    if run.in_transaction && !is_open {
        return Err(
            "the tab says a transaction is open after the Stop, and no statement it says it did opened one"
                .to_string(),
        );
    }
    if run.in_transaction {
        let sql = if plan.commits_after {
            "COMMIT"
        } else {
            "ROLLBACK"
        };
        let ended = run_now(driver, TAB, &place.name, sql).await;
        log.answer(&format!("{sql} after the Stop"), &ended, 1);
        if !is_whole(&ended, 1) || ended.in_transaction {
            return Err(format!("{sql} after the Stop did not run as it should"));
        }
        let saves = plan.commits_after
            && !ended
                .notice
                .as_ref()
                .is_some_and(|notice| notice.contains(SAVED_NOTHING_TEXT));
        for (rows, tab) in outcomes.iter_mut() {
            match saves {
                true => tab.commit(rows),
                false => tab.take_back(),
            }
        }
    } else if is_open {
        // (SQLite takes back the whole transaction of a write that is stopped)
        if run.notice.is_none() && !SILENT_TAKE_BACK.contains(&place.kind) {
            return Err(
                "the Stop took back the open transaction, and the answer does not say it (its statements are among the \
                 done ones)"
                    .to_string(),
            );
        }
        log.line("the Stop took back the transaction of the tab");
        counts.taken_back += 1;
        take_back(outcomes);
    }
    let added = format!("INSERT INTO tasks VALUES ({}, 0)", acts::AFTER_STOP_ID);
    let after = run_now(driver, TAB, &place.name, &added).await;
    log.answer("the run after the Stop", &after, 1);
    if !is_whole(&after, 1) || after.in_transaction {
        return Err("the run after the Stop did not run as it should".to_string());
    }
    for (rows, _) in outcomes.iter_mut() {
        rows.insert(acts::AFTER_STOP_ID, 0);
    }
    Ok(())
}

/// After a closed tab, another tab of the same connection runs
async fn after_closed_tab(
    driver: &Arc<dyn Driver>,
    place: &Place,
    outcomes: &mut [(Rows, Session)],
    log: &mut Log,
) -> Result<(), String> {
    let added = format!("INSERT INTO tasks VALUES ({}, 0)", acts::OTHER_TAB_ID);
    let other = run_now(driver, OTHER_TAB, &place.name, &added).await;
    log.answer("another tab after the closed one", &other, 1);
    if !is_whole(&other, 1) || other.in_transaction {
        return Err("another tab did not run after the closed one".to_string());
    }
    for (rows, _) in outcomes.iter_mut() {
        rows.insert(acts::OTHER_TAB_ID, 0);
    }
    Ok(())
}

/// The tables the answers allow, with what the second tab did. It is not stopped by a Stop or a closed tab: its run
/// must be whole then (SQLite may give up a file held over 5 s). waits_in_order: it was seen waiting, on a server that
/// says its waits, so a close stops it first
fn with_second(
    plan: &Plan,
    outcomes: &[(Rows, Session)],
    answer: &Option<QueryRun>,
    sure: Option<usize>,
    waits_in_order: bool,
    log: &mut Log,
) -> Result<Vec<Rows>, String> {
    let count = plan.second.len();
    let is_stopped = matches!(plan.way, Way::ClosedConnection | Way::EndOfApp);
    // Stopped while it waited for the row the script held until the stop: its waiting statement and the ones after it
    // must not be done (only a BEGIN before it may be)
    let held_until_stop = sure.is_some_and(|at| match plan.second_waits_for {
        Some(holder) => holder == at,
        None => !plan.script[..at].iter().any(Act::ends_transaction),
    });
    let waiting_at = plan.second.iter().position(Act::changes_held_row);
    let most_done = match (is_stopped && waits_in_order && held_until_stop, waiting_at) {
        (true, Some(at)) => at,
        _ => count,
    };
    let counts: Vec<usize> = match answer {
        _ if count == 0 => vec![0],
        Some(run) => {
            log.answer("the second tab", run, count);
            check_said(run, count, "the second tab")?;
            let gave_up = run
                .error
                .as_ref()
                .is_some_and(|error| error.contains("locked"));
            if !is_stopped && !is_whole(run, count) && !gave_up {
                return Err(
                    "the second tab was not stopped, and its run did not end whole".to_string(),
                );
            }
            if run.results.len() > most_done {
                return Err(format!(
                    "the second tab waited for row 1 at the stop, and its run says it did {} statements: statement {} \
                     was done after the stop",
                    run.results.len(),
                    most_done + 1
                ));
            }
            match run.answer_lost {
                true => vec![run.results.len(), (run.results.len() + 1).min(count)],
                false => vec![run.results.len()],
            }
        }
        // The end of the app: nobody knows how far it went, but not past the statement it waited with
        None => (0..=most_done).collect(),
    };
    let mut expected: Vec<Rows> = Vec::new();
    for (rows, _) in outcomes {
        for done in &counts {
            let (mut rows, mut second) = (rows.clone(), Session::default());
            for act in &plan.second[..*done] {
                second.did(act, &mut rows);
            }
            second.take_back();
            if !expected.contains(&rows) {
                expected.push(rows);
            }
        }
    }
    Ok(expected)
}

/// Waits until no statement of the seed runs on the server: one a stopped script left there writes when it ends
async fn wait_quiet(outside: &Outside, plan: &Plan) -> Result<(), String> {
    let marks = plan.script.iter().filter_map(Act::mark);
    let texts: Vec<&str> = marks.chain([SECOND_WAITS_TEXT]).collect();
    let limit = Instant::now() + LOOK_LIMIT;
    loop {
        let mut running = None;
        for text in &texts {
            if outside.runs(text).await {
                running = Some(*text);
                break;
            }
        }
        let Some(text) = running else {
            return Ok(());
        };
        if Instant::now() > limit {
            return Err(format!(
                "a statement with \"{text}\" still runs on the server {} s after the stop",
                LOOK_LIMIT.as_secs()
            ));
        }
        tokio::time::sleep(LOOK_PAUSE).await;
    }
}

/// SQLite: the steps of the counting of a slow statement that take a millisecond here (measured once)
fn sqlite_steps(kind: &str) -> u64 {
    static STEPS: OnceLock<u64> = OnceLock::new();
    if kind != "sqlite" {
        return 1;
    }
    *STEPS.get_or_init(|| {
        const STEPS_TRIED: u64 = 200_000;
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let sql = format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {STEPS_TRIED}) \
             SELECT count(*) FROM n"
        );
        let mut fastest = u128::MAX;
        for _ in 0..3 {
            let started = Instant::now();
            conn.query_row(&sql, [], |row| row.get::<_, i64>(0)).unwrap();
            fastest = fastest.min(started.elapsed().as_micros());
        }
        (STEPS_TRIED * 1000 / fastest.max(1) as u64).max(1)
    })
}

/// What a seed did, for its failure and OZDEN_DB_SHOW
struct Log {
    lines: Vec<String>,
}

impl Log {
    fn of(plan: &Plan, kind: &str) -> Self {
        let steps = sqlite_steps(kind);
        let mut lines = vec![format!("{:?} at the moment {:?}", plan.way, plan.moment)];
        let mut add = |what: &str, acts: &[Act]| {
            if acts.is_empty() {
                return;
            }
            lines.push(format!("{what}:"));
            for (place, act) in acts.iter().enumerate() {
                lines.push(format!("  {}. {}", place + 1, act.sql(kind, steps)));
            }
        };
        let second = match plan.second_waits_for {
            Some(at) => format!(
                "the second tab (starts while statement {} runs, waits for row 1)",
                at + 1
            ),
            None => "the second tab (waits for row 1, which the run before holds)".to_string(),
        };
        add("the run before", &plan.before);
        add(&second, &plan.second);
        add("the script", &plan.script);
        Self { lines }
    }

    fn line(&mut self, text: &str) {
        self.lines.push(text.to_string());
    }

    fn moment(&mut self, sure: Option<usize>, started: Instant) {
        let when = match sure {
            Some(at) => format!("while statement {} ran", at + 1),
            None => "at a moment not seen from outside".to_string(),
        };
        let ms = started.elapsed().as_millis();
        self.lines
            .push(format!("the stop came {ms} ms after Run, {when}"));
    }

    fn answer(&mut self, what: &str, run: &QueryRun, count: usize) {
        self.lines.push(format!(
            "{what}: {} of {count} done, error {:?}, notice {:?}, in a transaction {}, answer lost {}",
            run.results.len(),
            run.error,
            run.notice,
            run.in_transaction,
            run.answer_lost
        ));
    }
}

/// MySQL 8 says who waits for whom as it is now; MariaDB and MySQL 5.7 do not (their version says which)
async fn says_its_waits(keeper: &dyn Driver) -> bool {
    let run = keeper
        .run_query("", "SELECT VERSION()", true)
        .await
        .unwrap();
    let first = run.results.first().and_then(|result| result.rows.first());
    let version = match first.and_then(|row| row.first()) {
        Some(CellValue::Text(text)) => text.to_lowercase(),
        _ => String::new(),
    };
    !(version.contains("mariadb") || version.starts_with("5."))
}

/// The table of a seed: a database of the test server of MySQL, a schema of the one of PostgreSQL, a SQLite file in the
/// folder for temporary files
struct Place {
    kind: &'static str,
    /// The database (MySQL), the schema (PostgreSQL) or "main"
    name: String,
    file: PathBuf,
    /// A connection of its own that makes and drops the place
    keeper: Box<dyn Driver>,
    /// Does the server say who waits for whom as it is now, so a close stops the waiting tab first? Not MariaDB and
    /// MySQL 5.7: there the cancels go at once, a limit of the app (plan.md)
    says_its_waits: bool,
}

impl Place {
    async fn make(kind: &'static str, seed: u64) -> Self {
        let name = format!("ozden_stop_{seed}");
        let values: Vec<String> = acts::FIRST_IDS
            .iter()
            .map(|id| format!("({id}, 0)"))
            .collect();
        let rows = format!("INSERT INTO tasks VALUES {}", values.join(", "));
        match kind {
            "mysql" => {
                let keeper = common::open().await;
                samples::new_mysql(keeper.as_ref(), &name).await;
                let table =
                    "CREATE TABLE tasks (id INT PRIMARY KEY, v INT NOT NULL) ENGINE = InnoDB";
                samples::run(keeper.as_ref(), &name, &format!("{table}; {rows}")).await;
                let says_its_waits = says_its_waits(keeper.as_ref()).await;
                Self {
                    kind,
                    name,
                    file: PathBuf::new(),
                    keeper,
                    says_its_waits,
                }
            }
            "postgres" => {
                let keeper = samples::open_postgres().await;
                samples::new_postgres(keeper.as_ref(), &name, &[]).await;
                let table = "CREATE TABLE tasks (id integer PRIMARY KEY, v integer NOT NULL)";
                let sql = format!("{table}; {rows}; {SLOW_CATCHING}; {SLOW_WRITE}");
                samples::run(keeper.as_ref(), &name, &sql).await;
                Self {
                    kind,
                    name,
                    file: PathBuf::new(),
                    keeper,
                    says_its_waits: true,
                }
            }
            _ => {
                let file =
                    std::env::temp_dir().join(format!("ozden-db-test-random-stop-{seed}.sqlite"));
                remove_files(&file);
                create_sqlite_file(&file.display().to_string()).unwrap();
                let keeper = samples::open_sqlite(&file).await;
                let table = "CREATE TABLE tasks (id INTEGER PRIMARY KEY, v INTEGER NOT NULL)";
                samples::run(keeper.as_ref(), "main", &format!("{table}; {rows}")).await;
                Self {
                    kind,
                    name: "main".to_string(),
                    file,
                    keeper,
                    says_its_waits: true,
                }
            }
        }
    }

    /// The connection of the app
    /// The connection of the app, through the late wire
    async fn connect(&self, wire: Option<&LateWire>) -> Box<dyn Driver> {
        let (Some(wire), "mysql" | "postgres") = (wire, self.kind) else {
            return samples::open_sqlite(&self.file).await;
        };
        let server = match self.kind {
            "mysql" => common::settings(),
            _ => ConnectionSettings {
                database: "ozden_test".to_string(),
                ..samples::postgres_settings()
            },
        };
        let settings = ConnectionSettings {
            host: "127.0.0.1".to_string(),
            port: wire.port,
            ..server
        };
        let opened = connect(&settings, &Secrets::default(), &SshTrust::default()).await;
        opened.expect("the test server answers through the late wire")
    }

    async fn remove(self) {
        let keeper = self.keeper.as_ref();
        match self.kind {
            "mysql" => samples::run(keeper, "", &format!("DROP DATABASE `{}`", self.name)).await,
            "postgres" => {
                let sql = format!("DROP SCHEMA \"{}\" CASCADE", self.name);
                samples::run(keeper, "public", &sql).await
            }
            _ => {}
        }
        keeper.close().await;
        if self.kind == "sqlite" {
            remove_files(&self.file);
        }
    }
}

/// A SQLite file and its logs
fn remove_files(file: &std::path::Path) {
    let _ = std::fs::remove_file(file);
    for log in ["-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{log}", file.display()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_tab_of_mysql_writes_what_it_says() {
    play("mysql").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_tab_of_postgresql_writes_what_it_says() {
    play("postgres").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_tab_of_sqlite_writes_what_it_says() {
    play("sqlite").await;
}
