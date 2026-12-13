/* Bismillah */

/*

backend.js - Ozden DB v0.3

BACKEND: the one place where the page calls the other side. The page names a command and gives its arguments
(JSON); the answer is a promise of JSON, an error rejects it with a text for the person. The commands and their
answers: docs/api.md.

- In the app: window.__TAURI__.core.invoke() runs a #[tauri::command] of src-tauri/src/ (a name of two words is
  keep_password in Rust, keepPassword here: Tauri changes it).
- In a browser (Live Server, test/screenshot.js): the answers of sample.js, so the page can be drawn and tried
  without Rust and without a server.
- A web version later: only Backend.call() changes (a fetch of /api/<command> to a server that calls the same
  functions of ozden-db-core).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const Backend = {};

Backend.isInApp = function () {
    return Boolean(window.__TAURI__);
};

Backend.call = function (command, args = {}) {
    if (!Backend.isInApp()) return Sample.answer(command, args);
    return window.__TAURI__.core.invoke(command, args);
};

// *** THE SAVED CONNECTIONS (a connection: { id, name, kind, host, port, user, file, database, useTls, keepPassword,
// ssh }; kind "mysql" or "sqlite": a SQLite database is its file, with no host, password or SSH server);
// ssh: null, or the SSH server it goes through: { host, port, user, keyFile, useAgent } (keyFile "": a password;
// useAgent: the keys of the SSH agent of the computer). The secrets: password (the database) and sshSecret (the SSH
// password, or the passphrase of the key file; none with the agent).
// acceptedHostKey: null, or the fingerprint the person accepted after the error "SSH_UNKNOWN_HOST_KEY <fingerprint> <algorithm>"

Backend.listConnections = function () {
    return Backend.call("list_connections");
};

// password, sshSecret: null keeps a kept one as it is. The answer: the saved connection (a new one gets its id).
Backend.saveConnection = function (connection, password, sshSecret) {
    return Backend.call("save_connection", { connection: connection, password: password, sshSecret: sshSecret });
};

Backend.deleteConnection = function (id) {
    return Backend.call("delete_connection", { id: id });
};

// The answer: the version of the server. id: a saved connection (its kept secrets when they are null); "": a new one.
Backend.testConnection = function (settings, password, sshSecret, id, acceptedHostKey = null) {
    return Backend.call("test_connection", { settings: settings, password: password, sshSecret: sshSecret, id: id, acceptedHostKey: acceptedHostKey });
};

// *** AN OPEN CONNECTION: its handle names it in every other command

// The answer: { handle, serverVersion }
Backend.openConnection = function (id, password, sshSecret, acceptedHostKey = null) {
    return Backend.call("open_connection", { id: id, password: password, sshSecret: sshSecret, acceptedHostKey: acceptedHostKey });
};

Backend.closeConnection = function (handle) {
    return Backend.call("close_connection", { handle: handle });
};

// *** THE WINDOW

// The version of the app (tauri.conf.json); "" in a browser
Backend.appVersion = function () {
    if (!Backend.isInApp()) return Promise.resolve("");
    return window.__TAURI__.app.getVersion();
};

// The page of url in the browser of the system: only the addresses of capabilities/default.json (opener:allow-open-url)
Backend.openLink = function (url) {
    if (!Backend.isInApp()) {
        window.open(url, "_blank", "noopener");
        return Promise.resolve();
    }
    return window.__TAURI__.opener.openUrl(url);
};

// The text of THIRD-PARTY-NOTICES.txt, a resource of the package: the open source parts of the app and their licenses
Backend.thirdPartyNotices = function () {
    return Backend.call("third_party_notices");
};

// The choices of Settings: { theme: "system" | "light" | "dark", zoom } (zoom 1 is 100 %). Rust keeps them and gives the
// window its zoom at once; the theme is taken at the next start (preferences.rs).
Backend.savePreferences = function (preferences) {
    return Backend.call("save_preferences", { preferences: preferences });
};

// The app ends and starts again (a new theme is taken). WHY the page asks first: the changes that are not saved go
Backend.restartApp = function () {
    return Backend.call("restart_app");
};

// The connection open now ("": none): it opens again at the next start (window.OZDEN_DB_PREFERENCES.openConnection)
Backend.rememberOpenConnection = function (connectionId) {
    return Backend.call("remember_open_connection", { connectionId: connectionId });
};

// isClosing(): a Promise of true when the window may close (false keeps it open). WHY closed on an error: a page that
// fails must never keep its window open for ever.
Backend.onWindowClose = function (isClosing) {
    if (!Backend.isInApp()) return;
    window.__TAURI__.window.getCurrentWindow().onCloseRequested(async function (event) {
        let isClosed = true;
        try {
            isClosed = await isClosing();
        } catch (error) {
            console.error(error);
        }
        if (!isClosed) event.preventDefault();
    });
};

// path: [] the databases, [database] its tables and views. The answer: [{ name, kind, hasChildren }]
Backend.treeChildren = function (handle, path) {
    return Backend.call("tree_children", { handle: handle, path: path });
};

// request: { database, table, filter, orderBy, descending, offset, limit, knownTotal, cancelKey, skipCount }. The
// answer: { info, rows, total, offset, millis } (skipCount: total is the rows read, no COUNT)
Backend.tablePage = function (handle, request) {
    return Backend.call("table_page", { handle: handle, request: request });
};

// The answer: { database, table, kind, columns: [{ name, typeName, isNullable, isKey, defaultValue, extra, comment }],
// createSql }
Backend.tableStructure = function (handle, database, table) {
    return Backend.call("table_structure", { handle: handle, database: database, table: table });
};

// The columns of every table and view of database: [{ table, name, typeName }] (the names the SQL editor offers)
Backend.databaseColumns = function (handle, database) {
    return Backend.call("database_columns", { handle: handle, database: database });
};

// The foreign keys of every table of database: [{ name, database, table, columns, referencedDatabase,
// referencedTable, referencedColumns, onDelete, onUpdate }] (the JOIN ... ON the SQL editor offers)
Backend.databaseForeignKeys = function (handle, database) {
    return Backend.call("database_foreign_keys", { handle: handle, database: database });
};

// The SELECT of the rows of a page (request as tablePage: its filter, its order, its offset): "Open as SQL"
Backend.pageSql = function (handle, request) {
    return Backend.call("page_sql", { handle: handle, request: request });
};

// The condition of the rows the link of a row opens: the columns of the other table and the values of this row (a text, null
// or { binary, hex }); Rust writes it, so it means the same in every sql_mode of the server. types: the type of the column
// each value is of (TableTab.findLinkType); key: a foreign key of the other table whose rows point at this one
Backend.rowFilter = function (handle, columns, values, types = [], key = null) {
    return Backend.call("row_filter", { handle: handle, link: { columns: columns, values: values, types: types, key: key } });
};

// "Filter by this value": the condition of the rows whose column has the value of a cell (null: IS NULL), after
// filter (the condition of the rows shown); filter itself when it has the condition already; Rust writes it
Backend.valueFilter = function (handle, filter, column, typeName, value) {
    return Backend.call("value_filter", { handle: handle, filter: filter, column: column, typeName: typeName, value: value });
};

// The condition of the rows whose columns hold text (a part of a value of one of them; "": every row): the list of the
// rows a foreign key can point at; Rust writes it (the % and _ of the text are letters)
Backend.searchFilter = function (handle, columns, text) {
    return Backend.call("search_filter", { handle: handle, columns: columns, text: text });
};

// The window of the WHERE (filter-dialog.js). columns: [{ name, kind, typeName, baseType }] of the table; rows: its conditions
// [{ isOr, column, ask, values: [text], withNull }]. The answer: { filter, errors: ["" or why, for each row] }; filter is
// "" while a row is wrong
Backend.filterText = function (handle, columns, rows) {
    return Backend.call("filter_text", { handle: handle, columns: columns, rows: rows });
};

// The text after WHERE as the conditions of the window: what is no condition of it is a row of SQL (ask: "sql")
Backend.filterRows = function (handle, columns, filter) {
    return Backend.call("filter_rows", { handle: handle, columns: columns, filter: filter });
};

// request: { database, table, column, search, limit, cancelKey }. The answer: { values: [text], hasMore }, each value once
Backend.columnValues = function (handle, request) {
    return Backend.call("column_values", { handle: handle, request: request });
};

// edits: { updates: [{ key: [values of info.key], values: [{ column, value }], old: [{ column, value }] }],
// inserts: [[{ column, value }]], deletes: [[values of info.key]], deletedOld: [[{ column, value }]] }. All or none;
// the answer: the count of the changed, new and deleted rows
Backend.saveChanges = function (handle, database, table, edits) {
    return Backend.call("save_changes", { handle: handle, database: database, table: table, edits: edits });
};

// What saveChanges would run for edits, as a text to read (its statements with their values written in): nothing runs
Backend.saveSql = function (handle, database, table, edits) {
    return Backend.call("save_sql", { handle: handle, database: database, table: table, edits: edits });
};

// change: a change of the structure of table ({ action: "addColumn", column, after } and the others of docs/api.md;
// createTable: table is the name of the new one). schemaSql answers the statement it would run (shown before it runs)
Backend.schemaSql = function (handle, database, table, change) {
    return Backend.call("schema_sql", { handle: handle, database: database, table: table, change: change });
};

Backend.changeSchema = function (handle, database, table, change) {
    return Backend.call("change_schema", { handle: handle, database: database, table: table, change: change });
};

// What is in a database (PostgreSQL: a schema), counted: { tables, views, rows, hasMoreRows (rows: at least), others
// (Ex: ["2 functions"]), lockedReason (why it can not be dropped; "": it can) }
Backend.databaseContent = function (handle, database) {
    return Backend.call("database_content", { handle: handle, database: database });
};

// change: "create" or "drop". databaseSql answers the statement it would run (shown before it runs)
Backend.databaseSql = function (handle, database, change) {
    return Backend.call("database_sql", { handle: handle, database: database, change: change });
};

Backend.changeDatabase = function (handle, database, change) {
    return Backend.call("change_database", { handle: handle, database: database, change: change });
};

// The answer: { results: [{ hasRows, columns, rows, rowCount, affectedRows, lastInsertId }], error, millis }
// allowEveryRow: the person said yes to an UPDATE or a DELETE that may change every row (the answer had everyRow)
// session: the key of the session of an SQL tab (its own connection, kept from one run to the next: a transaction
// stays open, inTransaction says it; a lost one is opened again, sessionNote says it); "": a connection of the pool, a
// transaction left open is taken back (notice)
Backend.runQuery = function (handle, database, sql, allowEveryRow = false, session = "") {
    return Backend.call("run_query", { handle: handle, database: database, sql: sql, allowEveryRow: allowEveryRow, session: session });
};

// The answer: true when a running query was asked to stop, false when none was running (yet)
Backend.cancelQuery = function (handle, session = "") {
    return Backend.call("cancel_query", { handle: handle, session: session });
};

// The end of the session of an SQL tab: a transaction still open is taken back
Backend.closeQuerySession = function (handle, session) {
    return Backend.call("close_query_session", { handle: handle, session: session });
};

// *** THE QUERY HISTORY (the newest first; a query that may hold a password is never kept)

// The answer: [{ connectionId, database, sql, ranAt }] (ranAt: milliseconds since 1970)
Backend.listHistory = function (connectionId) {
    return Backend.call("list_history", { connectionId: connectionId });
};

// The answer: false when the query is not kept (empty, or it may hold a password)
Backend.addHistory = function (connectionId, database, sql) {
    return Backend.call("add_history", { connectionId: connectionId, database: database, sql: sql });
};

Backend.clearHistory = function (connectionId) {
    return Backend.call("clear_history", { connectionId: connectionId });
};

// The tabs of a connection as they were when it was closed: { tabs: [{ kind, database, table, filter, sql, isLink, widths }],
// active } (Rust leaves out a text that may hold a password)
Backend.loadTabs = function (connectionId) {
    return Backend.call("load_tabs", { connectionId: connectionId });
};

// The answer: the SQL tabs whose text is not written, [{ place, reason: "password" | "long" | "many" }]
Backend.saveTabs = function (connectionId, saved) {
    return Backend.call("save_tabs", { connectionId: connectionId, saved: saved });
};

// *** EXPORT (format: "csv", "sql" or "sqlWithStructure" (a table: its CREATE first); path: a file the person chose
// with Backend.chooseSaveFile)

// Every row of the condition of request, in its order (its offset and limit are not used). The answer: { rows: their count,
// retyped: the columns of a CSV file of SQLite whose values an import of it would give another type }
Backend.exportTable = function (handle, request, format, path) {
    return Backend.call("export_table", { handle: handle, request: request, format: format, path: path });
};

// sql: one statement that reads rows; it runs again and can not change data, in the session of its SQL tab ("": in a
// connection of its own). The answer: { rows, retyped } as exportTable's (retyped is empty)
Backend.exportQuery = function (handle, database, sql, format, path, sessionId = "") {
    return Backend.call("export_query", { handle: handle, session: sessionId, database: database, sql: sql, format: format, path: path });
};

// *** A WHOLE DATABASE INTO A FILE. work: a key the page makes for a work that may take minutes: workProgress and stopWork
// find it by that

// request: { database, content: "all", "structure" or "rows", tables: [names of tables and views] (null: all) }.
// The answer: { tables: [{ name, rows }], notes: [a sentence: what is not in the file, what to know of it] }
Backend.exportDatabase = function (handle, request, path, work) {
    return Backend.call("export_database", { handle: handle, request: request, path: path, work: work });
};

// Copies the file of a SQLite database
Backend.copyDatabase = function (handle, path, work) {
    return Backend.call("copy_database", { handle: handle, path: path, work: work });
};

// *** A FILE OF A WHOLE DATABASE READ BACK (path: a file the person chose with Backend.chooseDatabaseFile)

// The open dialog of the system for a file of Backend.exportDatabase. The answer: its path, null when they closed the dialog
Backend.chooseDatabaseFile = function () {
    if (!Backend.isInApp()) return Promise.resolve("/sample/shop-2026-12-12.sql");
    return window.__TAURI__.dialog.open({ multiple: false, directory: false, filters: [EXPORT_FILTERS.sql] });
};

// What the file says of itself: { kind, content ("all", "structure" or "rows"), source (Ex: "shop (MySQL 8.4.11)"), name
// (Ex: "shop"), tables, rows }
Backend.readDatabaseFile = function (path) {
    return Backend.call("read_database_file", { path: path });
};

// The file into the new database, or (a file of only the rows) into the tables of the one that is there: all of it or
// nothing. The answer: { tables: [{ name, rows }], notes: [a sentence] }
Backend.importDatabase = function (handle, database, path, work) {
    return Backend.call("import_database", { handle: handle, database: database, path: path, work: work });
};

// The file into a new SQLite file (newPath: from Backend.chooseNewSqliteFile). The same answer
Backend.importToSqliteFile = function (path, newPath, work) {
    return Backend.call("import_to_sqlite_file", { path: path, newPath: newPath, work: work });
};

// *** THE WORKS ABOVE

// How far a work is: { step (the table), rows (so far), percent (null: not known) }, null when it does not run
Backend.workProgress = function (work) {
    return Backend.call("work_progress", { work: work });
};

// Stops a work; its command then fails. The answer: false when it does not run. handle: its connection, null for a work
// without one (importToSqliteFile)
Backend.stopWork = function (handle, work) {
    return Backend.call("stop_work", { handle: handle, work: work });
};

const EXPORT_FILTERS = {
    csv: { name: "CSV", extensions: ["csv"] },
    sql: { name: "SQL", extensions: ["sql"] },
    sqlWithStructure: { name: "SQL", extensions: ["sql"] },
    sqlite: { name: "SQLite", extensions: ["sqlite", "db"] },
};

// The open dialog of the system for a CSV file. The answer: its path, null when the person closed the dialog
Backend.chooseCsvFile = function () {
    if (!Backend.isInApp()) return Promise.resolve("/sample/customers.csv");
    return window.__TAURI__.dialog.open({ multiple: false, directory: false, filters: [{ name: "CSV", extensions: ["csv", "tsv", "txt"] }] });
};

// *** IMPORT (path: a file the person chose with Backend.chooseCsvFile)

// The first rows of the file: { delimiter, header: [names] ([] when hasHeader is false), rows: [[text or null]], stamp }.
// delimiter: "" finds it from the first line
Backend.previewCsv = function (path, delimiter, hasHeader) {
    return Backend.call("preview_csv", { path: path, delimiter: delimiter, hasHeader: hasHeader });
};

// request: { database, table, options: { delimiter, hasHeader }, columns: [the column of each value of a row, or
// null] }. All the rows or none; the answer: their count. stamp: of the preview the columns were chosen from: a file that
// changed since is refused (the error begins with CSV_CHANGED)
Backend.importCsv = function (handle, request, path, stamp) {
    return Backend.call("import_csv", { handle: handle, import: request, path: path, stamp: stamp });
};

// The open dialog of the system, in ~/.ssh. The answer: the path of the key file, null when they closed the dialog
Backend.chooseKeyFile = async function () {
    if (!Backend.isInApp()) return "~/.ssh/id_ed25519";
    const path = window.__TAURI__.path;
    const folder = await path.join(await path.homeDir(), ".ssh");
    return window.__TAURI__.dialog.open({ defaultPath: folder, multiple: false, directory: false });
};

// *** A SQLITE FILE

// The open dialog of the system for a database file. The answer: its path, null when the person closed the dialog.
// WHY no filter: a database file has many endings (.sqlite, .db, .sqlite3, .db3...); a file that is not one is said
Backend.chooseSqliteFile = function () {
    if (!Backend.isInApp()) return Promise.resolve("/sample/shop.sqlite");
    return window.__TAURI__.dialog.open({ multiple: false, directory: false });
};

// The save dialog of the system for a new database file. The answer: its path, null when the person closed the dialog
Backend.chooseNewSqliteFile = function (fileName = "database.sqlite") {
    if (!Backend.isInApp()) return Promise.resolve("/sample/" + fileName);
    return window.__TAURI__.dialog.save({ defaultPath: fileName, filters: [{ name: "SQLite", extensions: ["sqlite", "db"] }] });
};

// Makes a new empty database file (a file that is there is never written over)
Backend.newSqliteFile = function (path) {
    return Backend.call("new_sqlite_file", { path: path });
};

// The path of the sample database (a shop in a SQLite file of the app), made the first time; later the same file
Backend.sampleSqliteFile = function () {
    return Backend.call("sample_sqlite_file");
};

// *** SQLITE FILES OPENED FROM THE SYSTEM (a double-click in Finder or Explorer, Open With > Ozden DB)

// The paths of the files opened since the page asked last, the oldest first: at the start, and after onFilesOpened
Backend.takeOpenedFiles = function () {
    return Backend.call("take_opened_files");
};

// fn() when a file is opened from the system while the app runs (takeOpenedFiles then gives it)
Backend.onFilesOpened = function (fn) {
    if (!Backend.isInApp()) return;
    window.__TAURI__.event.listen("files-opened", function () { fn(); });
};

// *** A CELL OF BYTES. cell: { key: [the values of the key of its row], column, bytesStart: { binary, hex } }: the
// size and the first bytes the page shows, which must still be the ones of the cell (else the command fails)

// The open dialog of the system for a file to write into a cell. The answer: its path, null when the person closed
// the dialog
Backend.chooseCellFile = function () {
    if (!Backend.isInApp()) return Promise.resolve("/sample/photo.png");
    return window.__TAURI__.dialog.open({ multiple: false, directory: false });
};

// Reads the file and keeps it in the app until the Save (the page never holds its bytes). The answer: { token, name,
// binary, hex }: the size and the first bytes, as a value of bytes; the token goes into the edits of the Save as the
// file of the cell ({ column, value: null, file: token })
Backend.keepCellFile = function (path) {
    return Backend.call("keep_cell_file", { path: path });
};

// The save dialog of the system for the value of a cell. The answer: the path, null when the person closed the dialog
Backend.chooseCellSavePath = function (fileName) {
    if (!Backend.isInApp()) return Promise.resolve("/sample/" + fileName);
    return window.__TAURI__.dialog.save({ defaultPath: fileName });
};

// Writes the whole value of the cell to the file at path. The answer: its size
Backend.saveCellFile = function (handle, database, table, cell, path) {
    return Backend.call("save_cell_file", { handle: handle, database: database, table: table, cell: cell, path: path });
};

// The whole value of the cell as an ArrayBuffer, to be shown as a picture (at most 16 MB)
Backend.cellPicture = function (handle, database, table, cell) {
    return Backend.call("cell_picture", { handle: handle, database: database, table: table, cell: cell });
};

// The save dialog of the system. The answer: the path the person chose, null when they closed the dialog
Backend.chooseSaveFile = function (fileName, format) {
    if (!Backend.isInApp()) return Promise.resolve("/sample/" + fileName);
    return window.__TAURI__.dialog.save({ defaultPath: fileName, filters: [EXPORT_FILTERS[format]] });
};
