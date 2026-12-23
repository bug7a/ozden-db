/* Bismillah */

/*

query-tab.js - Ozden DB v0.4

A TAB OF A QUERY: SQL in a CodeEditor over its result. Run (⌘↵, Ctrl+Enter) sends the selected text, or all of it
when nothing is selected; Stop asks the server to end it. A query of more statements gives a result for each: the
ones with rows can be switched over the table, the others are counted (the rows they changed). An error stops at its
statement and is shown with the results before it. The rows of a result are only read here (QUERY_ROW_LIMIT of
ozden-db-core are kept, the others are counted).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const QUERY_EDITOR_HEIGHT = 190;
const QUERY_MIN_HEIGHT = 60;
const RESULT_MIN_HEIGHT = 80;
const RESULT_HEAD = { height: 32, padding: [10, 0], gap: 8 };
const RESULT_COLUMN_WIDTHS = { number: 110, date: 160 };
const QUERY_STOP_WAIT = 100; // ms between two asks to stop
const EXPORT_BUSY_MS = 5000; // a run and an export that wait for each other: how long the status says so

// The functions the editor offers for each kind of database (after the tables and the columns; the keywords come from
// CodeEditor)
const SQL_FUNCTIONS = {
    mysql: [
        "COUNT", "SUM", "AVG", "MIN", "MAX", "GROUP_CONCAT", "COALESCE", "IFNULL", "NULLIF", "IF", "CAST", "CONVERT",
        "CONCAT", "CONCAT_WS", "LENGTH", "CHAR_LENGTH", "LOWER", "UPPER", "TRIM", "SUBSTRING", "REPLACE", "LEFT", "RIGHT",
        "LOCATE", "LPAD", "RPAD", "ROUND", "FLOOR", "CEIL", "ABS", "MOD", "RAND", "NOW", "CURDATE", "CURTIME", "DATE",
        "TIME", "YEAR", "MONTH", "DAY", "HOUR", "MINUTE", "DATE_FORMAT", "DATE_ADD", "DATE_SUB", "DATEDIFF",
        "TIMESTAMPDIFF", "UNIX_TIMESTAMP", "FROM_UNIXTIME", "JSON_EXTRACT", "JSON_OBJECT", "JSON_ARRAY", "UUID",
        "ROW_NUMBER", "RANK", "LAG", "LEAD",
    ],
    postgres: [
        "COUNT", "SUM", "AVG", "MIN", "MAX", "STRING_AGG", "ARRAY_AGG", "JSON_AGG", "JSONB_AGG", "BOOL_AND", "BOOL_OR",
        "COALESCE", "NULLIF", "GREATEST", "LEAST", "CAST", "CONCAT", "CONCAT_WS", "LENGTH", "LOWER", "UPPER", "INITCAP",
        "TRIM", "SUBSTRING", "REPLACE", "LEFT", "RIGHT", "POSITION", "SPLIT_PART", "REGEXP_REPLACE", "LPAD", "RPAD",
        "FORMAT", "TO_CHAR", "TO_DATE", "TO_TIMESTAMP", "TO_NUMBER", "ROUND", "FLOOR", "CEIL", "ABS", "MOD", "RANDOM",
        "NOW", "CURRENT_DATE", "CURRENT_TIMESTAMP", "DATE_TRUNC", "DATE_PART", "EXTRACT", "AGE", "MAKE_DATE",
        "GENERATE_SERIES", "UNNEST", "ARRAY_LENGTH", "JSONB_BUILD_OBJECT", "JSONB_EXTRACT_PATH_TEXT", "JSONB_SET",
        "GEN_RANDOM_UUID", "ROW_NUMBER", "RANK", "DENSE_RANK", "LAG", "LEAD",
    ],
    sqlite: [
        "COUNT", "SUM", "TOTAL", "AVG", "MIN", "MAX", "GROUP_CONCAT", "COALESCE", "IFNULL", "NULLIF", "IIF", "CAST",
        "LENGTH", "LOWER", "UPPER", "TRIM", "LTRIM", "RTRIM", "SUBSTR", "REPLACE", "INSTR", "PRINTF", "FORMAT", "CHAR",
        "UNICODE", "HEX", "QUOTE", "TYPEOF", "ROUND", "ABS", "RANDOM", "DATE", "TIME", "DATETIME", "JULIANDAY",
        "STRFTIME", "UNIXEPOCH", "JSON", "JSON_EXTRACT", "JSON_OBJECT", "JSON_ARRAY", "JSON_EACH", "LAST_INSERT_ROWID",
        "CHANGES", "ROW_NUMBER", "RANK", "LAG", "LEAD",
    ],
};
// A column name offered alone (not after "table.") names at most these tables in its description
const COLUMN_TABLES_SHOWN = 3;
// "JOIN customers c ON " (a partial word after ON): the table joined and its alias. A name of the person written
// with quotes or with letters out of ASCII is not matched (the suggestion would have to quote it)
const JOIN_ON_END = /\bJOIN\s+([A-Za-z_][\w$]*(?:\.[A-Za-z_][\w$]*)?)(?:\s+(?:AS\s+)?(?!ON\b)([A-Za-z_][\w$]*))?\s+ON\s+[\w$]*$/i;
// A table of the FROM or of a JOIN before it, with its alias
const TABLE_REFERENCE = /\b(?:FROM|JOIN)\s+([A-Za-z_][\w$]*(?:\.[A-Za-z_][\w$]*)?)(?:\s+(?:AS\s+)?([A-Za-z_][\w$]*))?/gi;
const RIGHT_AFTER_ON = /\bON\s$/i;
// A column name that goes into a suggestion as it is: no quotes are needed for it
const PLAIN_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
const JOIN_ITEMS_MAX = 20;
const TRANSACTION_DONE_MS = 5000;
const ENDING_TEXT = "The transaction is ending: wait for the answer of the server.";
const STILL_RUNNING_TEXT = "The tab is running a query: stop it or wait for it first.";
// WHY "may still finish": a statement the server has started is not always stopped in time (a KILL comes late, a lock
// it waited for goes), and only its answer tells what it did
const STOP_AND_CLOSE_TEXT = "The query is asked to stop: what it has committed stays saved, the rest is taken back. A statement the server has already started may still finish and be saved: to see what it did, press Stop and wait for its answer first.";
const STOP_IN_TRANSACTION_TEXT = "The query is asked to stop, and the transaction this tab has open is taken back with it unless the query has ended it already (a COMMIT, or a statement that commits by itself, as CREATE TABLE in MySQL). A statement the server has already started may still finish: what is committed stays saved.";
const NOT_SAVED_TEXT = "Not saved: the transaction was taken back";
const ANSWER_LOST_TEXT = "The connection was lost: the changes may be saved or not";
const COMMIT_NOT_KNOWN_TEXT = "The answer of the COMMIT was lost: it may be saved or not. Look at the data before you run it again";

const QueryTab = function (database) {

    const view = {
        database: database, // "": the default database of the connection
        // WHY a session of its own: START TRANSACTION and COMMIT can be in two runs, a SET stays for the next run
        sessionId: "query-" + (++QueryTab.sessionCount),
        inTransaction: false,
        isRunning: false,
        isClosing: false, // the × was pressed, and its question has no answer yet
        ending: null, // its COMMIT or ROLLBACK that has no answer yet (a Promise of endTransaction's answer)
        isExporting: false, // its rows are being written to a file, in its session
        isClosed: false,
        runNumber: 0,
        lastRun: null,
        lastSql: "", // the text of the last run (an export runs it again)
        completionDatabase: "", // the database whose names the editor offers
        completionBase: [], // its tables, columns and functions
        foreignKeys: [], // its foreign keys: the JOIN ... ON offered
        joinKey: "", // the JOIN ... ON items in the editor now ("": none)
        editorLength: 0, // the length of the text at the last change (a longer one: the person typed)
        shownResult: null, // the result in the table
        resultTable: null,
        resultButtonList: [],
        numbersText: "",
    };

    // BOX: The view of the tab
    view.box = startBox(0, 0, "100%", "100%", { color: "transparent" });
        view.split = Splitter({ direction: "vertical", firstSize: QUERY_EDITOR_HEIGHT, minFirst: QUERY_MIN_HEIGHT, minSecond: RESULT_MIN_HEIGHT, styleName: STYLE_NAME });
    endBox();

    createIn(view.split.first, function () {
        view.editor = CodeEditor({
            width: "100%",
            height: "100%",
            language: "sql",
            styleName: STYLE_NAME,
            style: { box: { border: 0, round: 0 } },
            placeholder: "SELECT * FROM a_table LIMIT 100;   (" + MOD_KEY_NAME + "↵ runs it)",
            ariaLabel: "SQL",
            onChange: function () {
                rememberTabs();
                QueryTab.offerJoins(view, 1);
            },
            onCursorChange: function () { QueryTab.offerJoins(view, 0); },
        });
    });
    createIn(view.split.second, function () { QueryTab.createResultArea(view); });

    // *** WHAT app.js CALLS

    view.onShow = function () {
        setNumbers(view.numbersText);
        view.editor.focusEditor();
    };
    // WHY only the names: a query runs again only when the person runs it
    view.refresh = function () {
        QueryTab.loadCompletion(view);
    };
    // WHY an open transaction counts: its changes are lost when the tab, the connection or the window closes. WHY a run too:
    // its script may have opened one, and that is told only with its answer (a read-only connection changes nothing)
    view.hasChanges = function () {
        return view.inTransaction || (view.isRunning && !isReadOnlyConnection());
    };
    view.getUnsavedCount = function () {
        return 0;
    };
    view.confirmClose = async function () {
        // (the × pressed twice while a COMMIT is on its way: one question comes after it)
        if (view.isClosing) return false;
        view.isClosing = true;
        const mayClose = await QueryTab.askToClose(view);
        view.isClosing = false;
        return mayClose;
    };
    view.save = function () { };
    view.close = function () {
        view.isClosed = true;
        // WHY not when the connection closes: it stops all its queries itself, the holder of a lock after the ones that
        // wait for it, and a Stop of each tab sent first would let a waiting DELETE through
        if (view.isRunning && !App.isClosingTabs) QueryTab.stop(view);
        QueryTab.endSession(view);
    };
    view.run = function () {
        return QueryTab.run(view);
    };
    view.stop = function () {
        return QueryTab.stop(view);
    };

    QueryTab.showIdle(view);
    QueryTab.loadCompletion(view);
    return view;

};

// The database of its next runs (the old one is dropped)
QueryTab.useDatabase = function (view, database) {
    view.database = database;
    QueryTab.loadCompletion(view);
};

// *** THE NAMES THE EDITOR OFFERS: the tables and the columns of the database of the tab, then the functions; right
// after "JOIN table alias ON ", the conditions of its foreign keys first

QueryTab.loadCompletion = async function (view) {
    const handle = App.open.handle;
    const database = view.database || getDefaultDatabase();
    let columns = [];
    let foreignKeys = [];
    if (database) {
        [columns, foreignKeys] = await Promise.all([
            QueryTab.listOrEmpty(Backend.databaseColumns(handle, database)),
            QueryTab.listOrEmpty(Backend.databaseForeignKeys(handle, database)),
        ]);
    }
    if (view.isClosed || !isOpenHandle(handle)) return;
    view.completionDatabase = database;
    view.completionBase = QueryTab.makeCompletionItems(columns);
    view.foreignKeys = foreignKeys;
    view.joinKey = "";
    view.editor.setCompletionItems(view.completionBase);
    QueryTab.offerJoins(view, 0);
};

// WHY quiet: the editor works without the names, and a run shows the error of the server
QueryTab.listOrEmpty = async function (answer) {
    try {
        return await answer;
    } catch (error) {
        return [];
    }
};

// The items of the editor follow the caret: the JOIN ... ON items while it is right after "JOIN table alias ON".
// canOpen: a change of the text; a space typed right after ON opens the list by itself.
QueryTab.offerJoins = function (view, canOpen) {
    const value = view.editor.getValue();
    const isTyping = (value.length > view.editorLength);
    if (canOpen) view.editorLength = value.length;
    const before = QueryTab.statementBeforeCaret(view.editor, value);
    const joinItems = QueryTab.makeJoinItems(view, before);
    const joinKey = joinItems.map(function (item) { return item.text; }).join("\n");
    if (joinKey != view.joinKey) {
        view.joinKey = joinKey;
        view.editor.setCompletionItems(joinItems.concat(view.completionBase));
    }
    const shouldOpen = canOpen && isTyping && joinItems.length > 0 && RIGHT_AFTER_ON.test(before);
    if (shouldOpen && !view.editor.isCompletionOpen()) view.editor.openCompletion();
};

// The text of the statement of the caret, up to the caret (from the ";" before it)
QueryTab.statementBeforeCaret = function (editor, value) {
    let lineStart = 0;
    for (let line = 1; line < editor.cursorLine && lineStart >= 0; line++) {
        lineStart = value.indexOf("\n", lineStart) + 1;
    }
    const before = value.slice(0, lineStart + editor.cursorColumn - 1);
    return before.slice(before.lastIndexOf(";") + 1);
};

// { table, database, qualifier } of "name alias": qualifier is the alias, or the name as it is written
QueryTab.tableReferenceOf = function (name, alias) {
    const parts = name.split(".");
    const table = parts[parts.length - 1];
    const database = (parts.length > 1) ? parts[0] : "";
    return { table: table, database: database, qualifier: alias || name };
};

// The tables of the FROM and the JOINs of a text (a keyword after a table is not its alias)
QueryTab.tableReferencesOf = function (text) {
    const keywords = new Set(CodeEditor.languages.sql.keywords.concat(["cross", "full", "natural", "using", "straight_join", "window"]));
    const references = [];
    for (const match of text.matchAll(TABLE_REFERENCE)) {
        const alias = (match[2] && !keywords.has(match[2].toLowerCase())) ? match[2] : "";
        references.push(QueryTab.tableReferenceOf(match[1], alias));
    }
    return references;
};

// Whether a table of a foreign key (its database, its name) is the table of a reference
QueryTab.isTableOf = function (reference, database, table) {
    if (reference.table.toLowerCase() != table.toLowerCase()) return false;
    return reference.database == "" || reference.database.toLowerCase() == database.toLowerCase();
};

// A column name the suggestion can write without quotes (PostgreSQL reads a name without quotes in small letters)
QueryTab.isPlainColumn = function (name) {
    if (!PLAIN_NAME.test(name)) return false;
    if (CodeEditor.languages.sql.keywords.includes(name.toLowerCase())) return false;
    const isPostgres = (App.open && App.open.connection.kind == "postgres");
    return !isPostgres || name == name.toLowerCase();
};

// "c.id = o.customer_id": the columns of the joined table first; null when a name would need quotes
QueryTab.joinConditionOf = function (joined, joinedColumns, other, otherColumns) {
    const names = joinedColumns.concat(otherColumns);
    if (names.length == 0 || !names.every(QueryTab.isPlainColumn)) return null;
    return joinedColumns.map(function (column, place) {
        return joined.qualifier + "." + column + " = " + other.qualifier + "." + otherColumns[place];
    }).join(" AND ");
};

// The JOIN ... ON items of the statement before the caret: each foreign key between the joined table and a table
// before it (both ways), [] when the caret is not right after "JOIN table alias ON"
QueryTab.makeJoinItems = function (view, before) {
    const match = JOIN_ON_END.exec(before);
    if (!match || view.foreignKeys.length == 0) return [];
    const joined = QueryTab.tableReferenceOf(match[1], match[2] || "");
    const others = QueryTab.tableReferencesOf(before.slice(0, match.index)).filter(function (other) {
        return other.qualifier.toLowerCase() != joined.qualifier.toLowerCase();
    });
    const items = [];
    const add = function (condition, key) {
        if (!condition || items.some(function (item) { return item.text == condition; })) return;
        items.push({ text: condition, kind: "join", description: key.table + " → " + key.referencedTable });
    };
    view.foreignKeys.forEach(function (key) {
        others.forEach(function (other) {
            if (QueryTab.isTableOf(joined, key.database, key.table) && QueryTab.isTableOf(other, key.referencedDatabase, key.referencedTable)) {
                add(QueryTab.joinConditionOf(joined, key.columns, other, key.referencedColumns), key);
            }
            if (QueryTab.isTableOf(other, key.database, key.table) && QueryTab.isTableOf(joined, key.referencedDatabase, key.referencedTable)) {
                add(QueryTab.joinConditionOf(joined, key.referencedColumns, other, key.columns), key);
            }
        });
    });
    return items.slice(0, JOIN_ITEMS_MAX);
};

// columns: [{ table, tableSql, name, nameSql, typeName }] (...Sql: the name as a query must write it, in quotes when it
// needs them). A column comes twice: after "table." with its type, and alone (in a WHERE) with the tables that have it
QueryTab.makeCompletionItems = function (columns) {
    const tableItems = [];
    const columnItems = [];
    const plainColumns = new Map(); // name -> { nameSql, tables }
    columns.forEach(function (column) {
        if (!plainColumns.has(column.name)) plainColumns.set(column.name, { nameSql: column.nameSql, tables: [] });
        plainColumns.get(column.name).tables.push(column.table);
        const isNewTable = !tableItems.length || tableItems[tableItems.length - 1].text != column.table;
        if (isNewTable) tableItems.push({ text: column.table, insertText: column.tableSql, kind: "table" });
        columnItems.push({ text: column.name, insertText: column.nameSql, kind: "column", description: column.typeName, parent: column.table });
    });
    const plainItems = [...plainColumns].map(function ([name, { nameSql, tables }]) {
        const shown = tables.slice(0, COLUMN_TABLES_SHOWN).join(", ") + (tables.length > COLUMN_TABLES_SHOWN ? "…" : "");
        return { text: name, insertText: nameSql, kind: "column", description: shown };
    });
    const kind = App.open ? App.open.connection.kind : "";
    const functions = (SQL_FUNCTIONS[kind] || SQL_FUNCTIONS.mysql).map(function (name) { return { text: name, kind: "function" }; });
    return tableItems.concat(plainItems, columnItems, functions);
};

// GROUP: The head of the result (what happened) over the place of its table
QueryTab.createResultArea = function (view) {

    VGroup({ width: "100%", height: "100%", align: "left top", gap: 0 });

        const head = HGroup({ width: "100%", height: RESULT_HEAD.height, align: "left center", gap: RESULT_HEAD.gap, padding: RESULT_HEAD.padding, shrink: 0, clipContent: 0 });
        head.css = { borderBottom: LINE };
            view.icnResult = Icon({ width: SIZE.iconSize, height: SIZE.iconSize, shrink: 0, visible: 0 });
            view.lblSummary = Label({ text: "", fontSize: SIZE.small, fontFamily: "opensans-bold", textColor: COLORS.text, shrink: 0, css: { whiteSpace: "nowrap" } });
            view.lblDetail = Label({ text: "", fontSize: SIZE.small, textColor: COLORS.softText, ellipsis: 1, grow: 1, css: { minWidth: "0px" } });
            // GROUP: The buttons of the results with rows (when there are more of them)
            view.resultButtons = HGroup({ hug: 1, align: "right center", gap: 4, shrink: 0, clipContent: 0 });
            endGroup();
            view.btnExport = createExportButton(view.box, function (format) { QueryTab.exportRows(view, format); });
            view.btnExport.visible = 0;
            // GROUP: The open transaction of the session of the tab (seen while there is one)
            view.transactionGroup = HGroup({ hug: 1, align: "left center", gap: RESULT_HEAD.gap, visible: 0, shrink: 0, clipContent: 0 });
                Box({ width: SIZE.dot, height: SIZE.dot, round: SIZE.dot / 2, color: COLORS.changedDot });
                Label({ text: "Transaction open", fontSize: SIZE.small, textColor: COLORS.text, css: { whiteSpace: "nowrap" } });
                createQuietButton("Roll back", "", function () { QueryTab.endTransaction(view, "ROLLBACK"); });
                SmartButton({ styleName: STYLE_NAME, tone: INK_TONE, labelText: "Commit", onClick: function () { QueryTab.endTransaction(view, "COMMIT"); } });
            endGroup();
        endGroup();

        // LABEL: The error of the server
        view.lblError = Label({ width: "100%", padding: [12, 10], fontSize: SIZE.small, fontFamily: CODE_FONT, textColor: COLORS.text, visible: 0, selectable: 1 });
        view.lblError.css = { whiteSpace: "pre-wrap", flexShrink: "0" };

        // BOX: The place of the table of a result
        view.resultHolder = Box({ width: "100%", height: "auto", grow: 1, color: "transparent" });
        view.resultHolder.css = { flexBasis: "0px", minHeight: "0px" };

    endGroup();

};

// *** RUN AND STOP

// allowEveryRow, sqlToRun: the run again of an UPDATE or a DELETE that may change every row, after the person said yes
QueryTab.run = async function (view, allowEveryRow = false, sqlToRun = "") {

    if (view.isRunning || !App.open) return;
    if (view.ending) {
        setStatus(ENDING_TEXT, "warn", EXPORT_BUSY_MS);
        return;
    }
    // WHY: a run would wait for the session without a word, until the last row is written
    if (view.isExporting) {
        setStatus("This tab is writing its rows to a file: wait for it, or run the query in another SQL tab.", "warn", EXPORT_BUSY_MS);
        return;
    }
    const sql = sqlToRun || (view.editor.getSelectedText() || view.editor.getValue()).trim();
    if (!sql) {
        setStatus("Write a query first.", "warn", 3000);
        view.editor.focusEditor();
        return;
    }

    const handle = App.open.handle;
    const runNumber = ++view.runNumber;
    view.isRunning = true;
    paintRunButton();
    endStatusError();
    QueryTab.showSummary(view, "", "Running...", "");

    let run;
    try {
        run = await Backend.runQuery(handle, view.database, sql, allowEveryRow, view.sessionId);
    } catch (error) {
        run = { results: [], error: String(error), millis: 0, everyRow: false, warnings: [], notice: null, answerLost: false, sessionNote: null, inTransaction: view.inTransaction };
    }

    if (view.isClosed || runNumber != view.runNumber || !isOpenHandle(handle)) return;
    QueryTab.setTransaction(view, run.inTransaction);
    view.isRunning = false;
    paintRunButton();
    view.lastSql = sql;
    QueryTab.showRun(view, run);
    if (run.everyRow) {
        QueryTab.askEveryRow(view, sql);
        return;
    }
    QueryTab.keepInHistory(view, sql);

};

// WHY a question: the server stopped the statement before it ran (sql_safe_updates); a yes runs it as it is written
QueryTab.askEveryRow = async function (view, sql) {
    const isSure = await Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Change every row?",
        messageText: "This UPDATE or DELETE has no WHERE on a key or an indexed column, so it may change every row of its table at once. It can not be taken back.",
        confirmText: "Run it",
        danger: 1,
    });
    if (!isSure || view.isClosed) return;
    QueryTab.run(view, true, sql);
};

// The run of the tab, or its COMMIT (one that waits for a row of another session may wait without end).
// WHY again, until it ends: a Stop that comes before the run began in Rust finds nothing to stop (cancel_query:
// false), and the run must not go on after it
QueryTab.stop = async function (view) {
    const runNumber = view.runNumber;
    while ((view.isRunning || view.ending) && view.runNumber == runNumber && App.open) {
        let isStopped = false;
        try {
            isStopped = await Backend.cancelQuery(App.open.handle, view.sessionId);
        } catch (error) {
            showError(error);
            return;
        }
        if (isStopped) return;
        await new Promise(function (resolve) { setTimeout(resolve, QUERY_STOP_WAIT); });
    }
};

// *** THE SESSION OF THE TAB: a transaction opened in one run stays open until COMMIT or ROLLBACK

QueryTab.sessionCount = 0;

QueryTab.setTransaction = function (view, isOpen) {
    view.inTransaction = Boolean(isOpen);
    view.transactionGroup.visible = view.inTransaction ? 1 : 0;
};

// sql: "COMMIT" or "ROLLBACK", run in the session of the tab. Returns true when it is done. An error that leaves the
// transaction open is said in the status bar; when the server took the transaction back instead, the result of the tab
// says it.
QueryTab.endTransaction = async function (view, sql) {
    if (!App.open) return false;
    if (view.isRunning) {
        showError(STILL_RUNNING_TEXT);
        return false;
    }
    // WHY one at a time: when the first one is lost, the second one ends nothing in a new session, and would say it is done
    if (view.ending) {
        setStatus(ENDING_TEXT, "warn", EXPORT_BUSY_MS);
        return false;
    }
    view.ending = QueryTab.sendEnd(view, sql);
    paintRunButton();
    const isDone = await view.ending;
    view.ending = null;
    paintRunButton();
    return isDone;
};

QueryTab.sendEnd = async function (view, sql) {
    const handle = App.open.handle;
    let run = null;
    try {
        run = await Backend.runQuery(handle, view.database, sql, false, view.sessionId);
    } catch (error) {
        showError(error);
        return false;
    }
    if (!isOpenHandle(handle)) return false;
    QueryTab.setTransaction(view, run.inTransaction);
    if (run.error && view.inTransaction) {
        showError(run.error);
        return false;
    }
    // WHY the notice too: PostgreSQL answers the COMMIT of a failed transaction with no error, and saves nothing
    if (run.error || run.notice) {
        QueryTab.showRun(view, run);
        // WHY: the server may have done the COMMIT, and a person who reads "Not saved" runs the changes a second time
        const isNotKnown = (run.answerLost && sql == "COMMIT");
        setStatus(isNotKnown ? COMMIT_NOT_KNOWN_TEXT : NOT_SAVED_TEXT, "error");
        return false;
    }
    const doneText = (sql == "COMMIT") ? "Committed: the changes of the transaction are saved" : "Rolled back: the changes of the transaction are taken back";
    setStatus(doneText, "success", TRANSACTION_DONE_MS);
    return true;
};

// A tab is closed while it runs a query, or with its transaction open. Returns true when it may close
QueryTab.askToClose = async function (view) {
    if (view.isRunning) {
        const isLeft = await QueryTab.askToStop(view);
        if (!isLeft || view.isRunning) return isLeft;
    }
    // (the run that ended under the question may have left a transaction open)
    return !view.inTransaction || QueryTab.askToEndTransaction(view);
};

// WHY not Commit or Roll back under a run: its script may end the transaction itself, and an answer given before that would
// be said of changes that are saved already. WHY the transaction: one opened by an earlier run goes with the stopped query
QueryTab.askToStop = function (view) {
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Stop the running query?",
        messageText: view.inTransaction ? STOP_IN_TRANSACTION_TEXT : STOP_AND_CLOSE_TEXT,
        confirmText: "Stop and close",
        danger: 1,
    });
};

// Commit, Roll back, or keep the tab
QueryTab.askToEndTransaction = async function (view) {
    // WHY first: a Roll back chosen after the COMMIT was done would say that it took back what is saved
    if (view.ending) {
        setStatus(ENDING_TEXT, "warn", EXPORT_BUSY_MS);
        const isEnded = await view.ending;
        if (isEnded || !view.inTransaction) return isEnded;
    }
    const sql = await QueryTab.askHowToEnd();
    if (!sql) return false;
    // WHY the dialog does not wait for the answer: Stop is in the window under it, and an error is said in the tab
    bringTab(App.tabs.find(function (tab) { return tab.view == view; }));
    return QueryTab.endTransaction(view, sql);
};

// A Promise of "COMMIT", "ROLLBACK" or "" (the tab stays)
QueryTab.askHowToEnd = function () {
    return new Promise(function (resolve) {
        let sql = "";
        Dialog({
            styleName: STYLE_NAME,
            titleText: "Commit the open transaction?",
            messageText: "This tab has a transaction open: its changes are not saved until COMMIT, and closing the tab takes them back.",
            buttons: [
                { key: "cancel", text: "Cancel", type: "secondary" },
                { key: "rollback", text: "Roll back", type: "secondary", onClick: function () { sql = "ROLLBACK"; } },
                { key: "commit", text: "Commit", type: "primary", onClick: function () { sql = "COMMIT"; } },
            ],
            onClose: function () { resolve(sql); },
        });
    });
};

// WHY not when the connection closes: it ends all its sessions itself
QueryTab.endSession = function (view) {
    if (!App.open || App.isClosingTabs) return;
    Backend.closeQuerySession(App.open.handle, view.sessionId).catch(function (error) {
        console.warn("The session of " + view.sessionId + ": " + error);
    });
};

// *** THE RESULT

QueryTab.showIdle = function (view) {
    const where = view.database ? "in " + view.database : "in the default database of the connection";
    QueryTab.showSummary(view, "", "No result yet", "The query runs " + where + ".");
};

// iconName: "", "done", "alert"
QueryTab.showSummary = function (view, iconName, summary, detail, isError = 0) {
    view.icnResult.visible = iconName ? 1 : 0;
    if (iconName) view.icnResult.load(lineIcon(iconName, isError ? COLORS.danger : COLORS.ok));
    view.lblSummary.plainText = summary;
    view.lblSummary.textColor = isError ? COLORS.danger : COLORS.text;
    view.lblDetail.plainText = detail;
};

QueryTab.showRun = function (view, run) {

    view.lastRun = run;
    const rowResults = run.results.filter(function (result) { return result.hasRows; });
    const changedRows = run.results.reduce(function (sum, result) { return sum + result.affectedRows; }, 0);

    QueryTab.fillResultButtons(view, rowResults);
    view.btnExport.visible = QueryTab.canExport(run) ? 1 : 0;
    QueryTab.showResultTable(view, rowResults.length ? rowResults[rowResults.length - 1] : null);
    const notes = QueryTab.makeNotes(run);
    view.lblError.visible = (run.error || notes) ? 1 : 0;
    view.lblError.plainText = notes;

    if (run.error) {
        const parts = QueryTab.splitError(run.error);
        const before = run.results.length ? "after " + QueryTab.countText(run.results.length, "statement") + " that ran" : "";
        QueryTab.showSummary(view, "alert", parts.title, before, 1);
        view.lblError.plainText = [parts.message, notes].filter(Boolean).join("\n\n");
        view.numbersText = parts.title;
    } else if (run.notice) {
        const title = run.answerLost ? ANSWER_LOST_TEXT : NOT_SAVED_TEXT;
        QueryTab.showSummary(view, "alert", title, QueryTab.countText(run.results.length, "statement") + " ran", 1);
        view.numbersText = run.answerLost ? "Saved or not" : "Not saved";
    } else if (rowResults.length) {
        QueryTab.showRowsSummary(view, run, view.shownResult);
    } else {
        const insertId = run.results.length ? run.results[run.results.length - 1].lastInsertId : null;
        const detail = run.millis + " ms" + (insertId ? " · the new id: " + insertId : "");
        QueryTab.showSummary(view, "done", QueryTab.countText(changedRows, "row") + " changed", detail);
        view.numbersText = QueryTab.countText(changedRows, "row") + " changed · " + run.millis + " ms";
    }

    if (App.activeTab && App.activeTab.view == view) setNumbers(view.numbersText);

};

// The notice of the run, its new session and the warnings, one under the other ("" when there is none)
QueryTab.makeNotes = function (run) {
    const lines = [];
    if (run.notice) lines.push(run.notice);
    if (run.sessionNote) lines.push(run.sessionNote);
    const warningCount = run.results.reduce(function (sum, result) { return sum + (result.warnings || 0); }, 0);
    if (!warningCount) return lines.join("\n");
    const header = QueryTab.countText(warningCount, "warning");
    // WHY only the last: the server keeps the text of the warnings of the last statement only
    if (!run.warnings.length) {
        lines.push(header + " (the server tells the text of the last statement's only)");
        return lines.join("\n");
    }
    lines.push(header + ":");
    run.warnings.forEach(function (warning) { lines.push(warning); });
    return lines.join("\n");
};

QueryTab.showRowsSummary = function (view, run, result) {
    const shownText = (result.rows.length < result.rowCount) ? " (the first " + formatCount(result.rows.length) + " shown)" : "";
    QueryTab.showSummary(view, "done", QueryTab.countText(result.rowCount, "row") + shownText, run.millis + " ms");
    view.numbersText = QueryTab.countText(result.rowCount, "row") + " · " + run.millis + " ms";
};

// WHY no error on the screen: the history is a help, and a file that can not be written must not cover the result
QueryTab.keepInHistory = function (view, sql) {
    Backend.addHistory(App.open.connection.id, view.database, sql).catch(function (error) {
        console.warn("The history: " + error);
    });
};

// *** EXPORT

// WHY one result: an export runs the query again, so it must be one statement that only reads (Rust checks it too)
QueryTab.canExport = function (run) {
    return !run.error && run.results.length == 1 && run.results[0].hasRows;
};

// All the rows of the query (not only the first QUERY_ROW_LIMIT shown): the server runs it again in the session of the
// tab (the query may use its variables and its temporary tables), in a transaction that can not change data
QueryTab.exportRows = function (view, format) {
    // WHY: a transaction can not begin in the open one
    if (view.inTransaction) {
        showError("Commit or roll back first: an export reads the rows again in a transaction of its own that can not change data.");
        return;
    }
    if (view.isRunning) {
        setStatus("The tab is running a query: stop it or wait for it first.", "warn", EXPORT_BUSY_MS);
        return;
    }
    const handle = App.open.handle;
    const sql = view.lastSql;
    exportToFile("result", format, async function (path) {
        view.isExporting = true;
        try {
            return await Backend.exportQuery(handle, view.database, sql, format, path, view.sessionId);
        } finally {
            view.isExporting = false;
        }
    });
};

// "Error 1054 (42S22): Unknown column ..." -> { title: "Error 1054 (42S22)", message: "Unknown column ..." }
QueryTab.splitError = function (text) {
    const match = /^(Error \d+ \([0-9A-Z]+\)): ([\s\S]*)$/.exec(text);
    if (!match) return { title: "Error", message: text };
    return { title: match[1], message: match[2] };
};

QueryTab.countText = function (count, word) {
    return formatCount(count) + " " + word + (count == 1 ? "" : "s");
};

// A button for each result with rows, when there are more than one
QueryTab.fillResultButtons = function (view, rowResults) {
    view.resultButtonList.forEach(function (button) { button.remove(); });
    view.resultButtonList = [];
    if (rowResults.length < 2) return;
    createIn(view.resultButtons, function () {
        rowResults.forEach(function (result, index) {
            const button = createQuietButton("Result " + (index + 1), "", function () {
                QueryTab.showResultTable(view, result);
                QueryTab.showRowsSummary(view, view.lastRun, result);
                QueryTab.paintResultButtons(view);
            });
            button.result = result;
            view.resultButtonList.push(button);
        });
    });
    QueryTab.paintResultButtons(view);
};

QueryTab.paintResultButtons = function (view) {
    view.resultButtonList.forEach(function (button) {
        const isShown = (button.result == view.shownResult);
        button.setStyle({ box: { borderColor: isShown ? COLORS.ink : "transparent" } });
    });
};

QueryTab.showResultTable = function (view, result) {
    view.shownResult = result;
    if (view.resultTable) view.resultTable.remove();
    view.resultTable = null;
    if (!result) return;
    const columns = result.columns.map(QueryTab.makeColumn);
    view.resultTable = createIn(view.resultHolder, function () {
        return DataTable({
            left: 0,
            top: 0,
            width: "100%",
            height: "100%",
            columns: columns,
            rows: result.rows.map(function (cells, rowIndex) { return cells.map(TableTab.toShownText).concat([rowIndex]); }),
            idIndex: columns.length,
            rowHeight: TABLE_ROW_HEIGHT,
            multiple: 1,
            canSelectCell: 1,
            emptyText: "No rows.",
            styleName: STYLE_NAME,
            style: { box: { border: 0, round: 0 } },
            paintCell: function (cell, value, row, self) { QueryTab.paintCell(result, cell, row, self); },
            onCopy: function (self, text, copied) {
                const valueAt = function (rowIndex, columnIndex) { return result.rows[rowIndex][columnIndex]; };
                TableTab.rememberCopy(text, copied, {
                    columns: self.columns,
                    textAt: function (rowIndex, columnIndex) { return TableTab.toShownText(valueAt(rowIndex, columnIndex)); },
                    valueAt: valueAt,
                    // (a result does not say it)
                    isTextAt: function () { return undefined; },
                });
            },
            onRowDoubleClick: function (self, row, column) {
                if (column) QueryTab.openValue(view, row.id, self.columns.indexOf(column));
            },
        });
    });
    view.resultTable.listenTo(view.resultTable.elem, "keydown", function (self, event) { QueryTab.onResultKey(view, event); });
};

// The whole value of a cell of the result in a window, to read (value-dialog.js)
QueryTab.openValue = function (view, rowIndex, columnIndex) {
    const result = view.shownResult;
    const column = result.columns[columnIndex];
    ValueDialog.open({ titleText: column.name, value: result.rows[rowIndex][columnIndex], isJson: (column.kind == "json") });
};

// Enter (or F2, as in the rows of a table) opens the selected cell
QueryTab.onResultKey = function (view, event) {
    // WHY the table itself: Enter on the title of a column sorts by it
    if (event.target != view.resultTable.elem) return;
    if (event.key != "Enter" && event.key != "F2") return;
    if (event.metaKey || event.ctrlKey) return; // (⌘↵ runs the query)
    const rowIndex = view.resultTable.getSelectedId();
    if (rowIndex === null) return;
    event.preventDefault();
    const selected = view.resultTable.selectedColumn;
    const columnIndex = selected ? view.resultTable.columns.indexOf(selected) : 0;
    QueryTab.openValue(view, rowIndex, Math.max(0, columnIndex));
};

// WHY a key of its own: two columns of a result can have the same name (SELECT 1, 1)
QueryTab.makeColumn = function (column, index) {
    const isNumber = (column.kind == "number");
    return {
        key: "c" + index,
        title: column.name,
        valueIndex: index,
        type: isNumber ? "number" : "text",
        align: isNumber ? "right" : "left",
        width: RESULT_COLUMN_WIDTHS[column.kind] || "auto",
        minWidth: COLUMN_MIN_WIDTH,
        sortable: 1,
        resizable: 1,
    };
};

// NULL and a binary value are faint (NULL also italic); the colored themes give a value the color of its kind. WHY
// the value of the result: the cell shows its text
QueryTab.paintCell = function (result, cell, row, dataTable) {
    const columnIndex = dataTable.columns.indexOf(cell.column);
    const value = result.rows[row.id][columnIndex];
    const isFaint = (value === null || typeof value == "object");
    cell.label.textColor = isFaint ? COLORS.faintText : getMeaningColor(result.columns[columnIndex].kind, COLORS.text);
    cell.label.italic = (value === null) ? 1 : 0;
};
