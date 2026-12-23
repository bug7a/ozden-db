/* Bismillah */

/*

window-check.js - Ozden DB v0.4

THE WINDOW CHECK: this script plays the page in the real window of the app, on the test server, and tells Rust
what it saw. Run it in src-tauri/ (the test servers must run: ./tools/test-mysql.sh start, ./tools/test-postgres.sh
start):
    cargo run --features window-check
Rust (src-tauri/src/check.rs) gives the list of the connections a folder of its own (the list of the person is not
touched), runs this script when the page is loaded (window.CHECK: { host, port } of the test server), prints its
lines and closes the app. The exit code is 0 when no line failed. No password is kept: the Keychain is not touched.
The errors of the page are kept by check.rs from its first line (window.CHECK_PAGE_ERRORS), also the ones of its load.

What it changes on the test servers: the name of the customer 3 (put back at the end) and nothing else. A SQLite file
is made in the folder of the check (CHECK.sqliteFile), deleted with it.

A CHECK OF YOUR OWN: add a step to WindowCheck.run() below. A step waits for what the page shows
(await WindowCheck.until(...)) and says what it saw (WindowCheck.expect(...)).
It must not open a dialog of the system: that waits for a person.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const WindowCheck = {};

WindowCheck.WAIT_LIMIT = 10000; // ms: the longest wait for one step
WindowCheck.WAIT_STEP = 50; // ms
WindowCheck.STOP_LIMIT = 4000; // ms: a stopped query of 5 s ends before it
WindowCheck.LATE_OPEN_MS = 2000; // ms: a connection that opens slowly (its answer is held in the page)
WindowCheck.CUSTOMER_COUNT = 1284; // tools/sample-shop.sql
WindowCheck.SAMPLE_CUSTOMER_COUNT = 600; // tools/sample-database.sql (Try a sample)
WindowCheck.IZMIR_COUNT = 129;
WindowCheck.MIN_WINDOW_WIDTH = 820; // px: minWidth of src-tauri/tauri.conf.json (at 100%)
WindowCheck.CITY_COUNT = 10;
WindowCheck.lines = [];
WindowCheck.failed = 0;
WindowCheck.waitingFor = ""; // the text of the until() that waits now
WindowCheck.pendingCalls = new Map(); // a number -> { command, startedAt }: the commands of Rust not answered yet
WindowCheck.startedAt = Date.now();
// WHY from check.rs: it keeps the errors of the page from its first line, also the ones while the page loaded
WindowCheck.pageErrors = window.CHECK_PAGE_ERRORS || [];

// USAGE: WindowCheck.expect(view.total == 1284, "the table has its rows")
WindowCheck.expect = function (isTrue, text) {
    const line = (isTrue ? "PASS " : "FAIL ") + text;
    WindowCheck.lines.push(line);
    if (!isTrue) WindowCheck.failed++;
    // WHY each line at once: a page that hangs never sends its report, and check.rs prints these at its time limit.
    // WHY its time: the gaps between the lines tell a slow page (a hidden one runs its timers late) from a hang
    const seconds = ((Date.now() - WindowCheck.startedAt) / 1000).toFixed(1);
    window.__TAURI__.event.emit("check-line", "[" + seconds + " s] " + line);
};

// The commands of Rust the page waits for: check.rs asks for them at its time limit ("check-time-limit")
WindowCheck.watchCalls = function () {
    const call = Backend.call;
    let number = 0;
    Backend.call = function (command, args) {
        const callNumber = ++number;
        WindowCheck.pendingCalls.set(callNumber, { command: command, startedAt: Date.now() });
        const done = function () { WindowCheck.pendingCalls.delete(callNumber); };
        const answer = call(command, args);
        answer.then(done, done);
        return answer;
    };
    window.__TAURI__.event.listen("check-time-limit", function () {
        window.__TAURI__.event.emit("check-line", "WAIT " + WindowCheck.describeWait());
    });
};

// "until: the rows of items; commands: table_page (61.2 s), cancel_query (0.4 s)"
WindowCheck.describeWait = function () {
    const now = Date.now();
    const calls = Array.from(WindowCheck.pendingCalls.values()).map(function (call) {
        return call.command + " (" + ((now - call.startedAt) / 1000).toFixed(1) + " s)";
    });
    const until = WindowCheck.waitingFor ? "until: " + WindowCheck.waitingFor : "no until";
    const ipc = window.CHECK_IPC_FALLBACK ? "; IPC by postMessage since " + window.CHECK_IPC_FALLBACK : "";
    return until + "; commands not answered: " + (calls.length ? calls.join(", ") : "none") + "; the page is " + document.visibilityState + ipc;
};

// Waits until isReady() is true. A step that never comes is a FAIL line, and the check goes on.
WindowCheck.until = function (isReady, text) {
    WindowCheck.waitingFor = text;
    return new Promise(function (resolve) {
        const started = Date.now();
        const look = function () {
            if (isReady()) {
                WindowCheck.waitingFor = "";
                return resolve(true);
            }
            if (Date.now() - started > WindowCheck.WAIT_LIMIT) {
                // WHY what waits too: a step that hangs on a runner of CI can be looked at only through this line
                const waiting = WindowCheck.describeWait();
                WindowCheck.waitingFor = "";
                WindowCheck.expect(false, "waited " + (WindowCheck.WAIT_LIMIT / 1000) + " s for: " + text + " (" + waiting + ")");
                return resolve(false);
            }
            setTimeout(look, WindowCheck.WAIT_STEP);
        };
        look();
    });
};

// A style that the code of the page makes (basic.js and the components do) must pass the security policy
WindowCheck.isCodeStyleApplied = function () {
    const style = document.createElement("style");
    style.textContent = ".window-check-probe { width: 7px; }";
    const probe = document.createElement("div");
    probe.className = "window-check-probe";
    document.head.appendChild(style);
    document.body.appendChild(probe);
    const isApplied = getComputedStyle(probe).width == "7px";
    style.remove();
    probe.remove();
    return isApplied;
};

// The security policy lets no text run as code (no 'unsafe-eval'): where it does, the policy is off
WindowCheck.canRunTextAsCode = function () {
    try {
        return new Function("return 1")() == 1;
    } catch (error) {
        return false;
    }
};

// WHY getAttribute: an icon that has no file yet is not a broken picture
WindowCheck.brokenPictureCount = function () {
    return Array.from(document.images).filter(function (image) {
        return Boolean(image.getAttribute("src")) && image.complete && image.naturalWidth == 0;
    }).length;
};

// The view of a table tab, when its first page came
WindowCheck.openTable = async function (table) {
    const tab = openTableTab("shop", table);
    await WindowCheck.until(function () { return Boolean(tab.view.info) || tab.view.lblError.visible == 1; }, "the rows of " + table);
    return tab.view;
};

// The page of a table again (a filter, an order, a save): waits for its answer
WindowCheck.reload = async function (view, change) {
    await change();
    await WindowCheck.until(function () { return !view.isLoading(); }, "the page of " + view.table + " again");
};

// A file of the folder of the check (check.rs makes it and deletes it at the end)
WindowCheck.exportPath = function (fileName) {
    return CHECK.exportFolder + "/" + fileName;
};

// The history of the open connection once it has count queries (a run keeps its query without waiting for it)
WindowCheck.historyWith = async function (count) {
    let items = [];
    for (let waited = 0; waited < WindowCheck.WAIT_LIMIT; waited += WindowCheck.WAIT_STEP) {
        items = await Backend.listHistory(App.open.connection.id);
        if (items.length >= count) break;
        await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP); });
    }
    return items;
};

// The text of the error of a promise ("" when it did not fail)
WindowCheck.errorOf = function (promise) {
    return promise.then(function () { return ""; }, String);
};

// Presses a button of the dialog on top, as a click does (the Label in it passes the click to its button)
WindowCheck.pressDialogButton = function (text) {
    const dialog = Dialog.getTop();
    const parts = dialog ? Array.from(dialog.elem.querySelectorAll("*")) : [];
    const label = parts.find(function (part) { return part.children.length == 0 && part.textContent.trim() == text; });
    if (label) label.click();
    return Boolean(label);
};

// The item of an open menu that shows text (null: none)
WindowCheck.menuItem = function (text) {
    const items = Array.from(document.querySelectorAll("[role=menuitem]"));
    return items.find(function (item) { return item.offsetWidth > 0 && item.textContent.trim() == text; }) || null;
};

// The texts of the items of the open menus
WindowCheck.menuTexts = function () {
    const items = Array.from(document.querySelectorAll("[role=menuitem]"));
    return items.filter(function (item) { return item.offsetWidth > 0; }).map(function (item) { return item.textContent.trim(); });
};

// Writes text into a text field of the dialog on top (index: its place among them), as typing does: its onChange runs
WindowCheck.typeInDialog = function (index, text) {
    const dialog = Dialog.getTop();
    const inputs = dialog ? Array.from(dialog.elem.querySelectorAll("input:not([type=checkbox]):not([type=radio])")) : [];
    const input = inputs[index];
    if (!input) return false;
    input.value = text;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
};

WindowCheck.dialogText = function () {
    const dialog = Dialog.getTop();
    return dialog ? dialog.elem.textContent : "";
};

// A key where the focus is, as a press sends it (it does not type). isMod: with ⌘ / Ctrl
WindowCheck.pressKey = function (key, isMod = false) {
    const target = document.activeElement || document.body;
    target.dispatchEvent(new KeyboardEvent("keydown", { key: key, metaKey: isMod && IS_MAC, ctrlKey: isMod && !IS_MAC, bubbles: true, cancelable: true }));
};

// For a thing that must NOT happen: there is nothing to wait for
WindowCheck.waitAWhile = function () {
    return new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
};

// Opens a dialog of the structure, writes its fields ([index, text]), waits for the statement that holds sqlPart,
// presses button, and waits for the dialog to close
WindowCheck.changeSchema = async function (openDialog, writes, sqlPart, button) {
    openDialog();
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the dialog of " + button);
    writes.forEach(function (write) { WindowCheck.typeInDialog(write[0], write[1]); });
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes(sqlPart); }, "the statement " + sqlPart);
    WindowCheck.pressDialogButton(button);
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the change runs: " + sqlPart);
};

// The text of the first cell of the first row of a query (the page of the check reads a value with it)
WindowCheck.firstValueIn = async function (database, sql) {
    const run = await Backend.runQuery(App.open.handle, database, sql);
    return run.results.length ? run.results[0].rows[0][0] : null;
};

WindowCheck.firstValue = function (sql) {
    return WindowCheck.firstValueIn("shop", sql);
};

WindowCheck.cellText = function (view, rowIndex, columnName) {
    const columnIndex = view.info.columns.findIndex(function (column) { return column.name == columnName; });
    return view.rows[rowIndex][columnIndex];
};

// ESCAPE ON A WRITTEN TEXT asks before it is lost, in the value window and in the windows of fields; one that was not
// changed closes at once. In the value window ⌘↵ applies, also from the editor of a JSON, where Tab writes spaces
WindowCheck.checkTextIsKept = async function () {
    const view = await WindowCheck.openTable("customers");
    const columnOf = function (name) { return view.info.columns.findIndex(function (column) { return column.name == name; }); };
    const openCount = function () { return Dialog.stack.length; };
    const pressEscape = async function () {
        WindowCheck.pressKey("Escape");
        await WindowCheck.waitAWhile();
    };

    TableTab.openValue(view, 0, columnOf("name"));
    await pressEscape();
    WindowCheck.expect(openCount() == 0, "Escape closes a value window with nothing changed");

    TableTab.openValue(view, 0, columnOf("name"));
    document.execCommand("insertText", false, "Written here ");
    await pressEscape();
    const isAsked = openCount() == 2 && WindowCheck.dialogText().includes("Close without");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.waitAWhile();
    const keptText = ValueDialog.current ? ValueDialog.current.field.getText() : "";
    WindowCheck.expect(isAsked && openCount() == 1 && keptText.includes("Written here"), "Escape on a written value asks, Cancel keeps the text: " + openCount() + " open, " + keptText);
    WindowCheck.pressKey("s", true);
    WindowCheck.pressKey("r", true);
    WindowCheck.pressKey("Enter", true);
    WindowCheck.expect(openCount() == 0 && view.getChangeCount() == 1 && !view.isLoading(), "⌘S and ⌘R do nothing under it, and ⌘↵ applies: " + WindowCheck.dialogText().slice(0, 80));
    TableTab.discardChanges(view);

    TableTab.openValue(view, 0, columnOf("preferences"));
    const jsonWindow = ValueDialog.current;
    jsonWindow.field.editor.setValue('{"written": 1}');
    jsonWindow.field.focus();
    await pressEscape();
    const btnApply = jsonWindow.dialog.getButton("apply");
    WindowCheck.expect(openCount() == 1 && document.activeElement == btnApply.elem, "JSON: Escape on a changed text goes to Apply, Tab writes spaces there");
    await pressEscape();
    WindowCheck.expect(openCount() == 2, "JSON: the next Escape asks before the text is lost: " + openCount() + " open");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.waitAWhile();
    jsonWindow.field.focus();
    WindowCheck.pressKey("Enter", true);
    WindowCheck.expect(openCount() == 0 && view.getChangeCount() == 1, "JSON: ⌘↵ in the editor applies");
    TableTab.discardChanges(view);

    TableTab.openValue(view, 0, columnOf("preferences"));
    const namedWindow = ValueDialog.current;
    namedWindow.field.editor.setValue('[{"oldName": 1}]');
    namedWindow.viewTabs.setValue("table");
    namedWindow.table.elem.querySelector('[role=button][aria-label="' + namedWindow.table.texts.columnMenu + '"]').click();
    await WindowCheck.until(function () { return WindowCheck.menuItem("Rename") != null; }, "the menu of a column of the JSON table");
    WindowCheck.menuItem("Rename").click();
    await WindowCheck.until(function () { return document.activeElement.value == "oldName"; }, "the field of the name of a column");
    document.execCommand("insertText", false, "newName");
    WindowCheck.pressKey("Enter", true);
    const renamed = String(TableTab.getCellValue(view, 0, columnOf("preferences")));
    WindowCheck.expect(openCount() == 0 && renamed.includes("newName") && !renamed.includes("oldName"), "JSON as a table: ⌘↵ in the new name of a column applies it: " + renamed);
    TableTab.discardChanges(view);

    // The window of the conditions
    const openConditions = async function () {
        FilterDialog.open(view);
        await WindowCheck.until(function () { return FilterDialog.opened != null; }, "the window of the conditions");
        return FilterDialog.opened;
    };
    await openConditions();
    await pressEscape();
    const isClosedAsItWas = openCount() == 0;
    const written = await openConditions();
    FilterDialog.chooseColumn(written, written.conditions[0], "city");
    await WindowCheck.waitAWhile();
    document.execCommand("insertText", false, "Ankara");
    await pressEscape();
    const isAskedForConditions = openCount() == 2 && WindowCheck.dialogText().includes("Close without");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.waitAWhile();
    const areConditionsKept = FilterDialog.opened == written && written.conditions[0].values[0] == "Ankara";
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.waitAWhile();
    WindowCheck.expect(isClosedAsItWas && isAskedForConditions && areConditionsKept && openCount() == 0 && FilterDialog.opened == null, "The conditions: Escape asks once something is written, its own Cancel does not: " + [isClosedAsItWas, isAskedForConditions, areConditionsKept, openCount()].join(" "));

    const windows = [
        ["New table", function () { SchemaDialog.createTable("shop"); }],
        ["New connection", function () { ConnectionDialog.open(null); }],
    ];
    for (const [name, open] of windows) {
        open();
        await WindowCheck.waitAWhile();
        await pressEscape();
        const isClosedUnchanged = openCount() == 0;
        open();
        await WindowCheck.waitAWhile();
        WindowCheck.typeInDialog(0, "written_here");
        await pressEscape();
        const isAskedForFields = openCount() == 2;
        WindowCheck.pressDialogButton("Cancel");
        await WindowCheck.waitAWhile();
        const isKept = openCount() == 1 && Dialog.getTop().elem.querySelector("input").value == "written_here";
        WindowCheck.pressDialogButton("Cancel");
        await WindowCheck.waitAWhile();
        WindowCheck.expect(isClosedUnchanged && isAskedForFields && isKept && openCount() == 0, name + ": Escape asks once something is written, its own Cancel does not: " + [isClosedUnchanged, isAskedForFields, isKept, openCount()].join(" "));
    }

    // EXPORT of a table whose first page did not come: its columns are not known, so the button is not there
    const missing = await WindowCheck.openTable("no_such_table");
    WindowCheck.expect(missing.lblError.visible == 1 && missing.btnExport.visible == 0 && view.btnExport.visible == 1, "a table that did not load has no Export, one that did has it");
    closeTab(findTableTab("shop", "no_such_table"));
};

// A NEW DATABASE AND ITS END: made from the button over the tree, a table made in it, then dropped by its name with
// what is in it said first; a database of the server itself can not be dropped
WindowCheck.checkDatabases = async function () {
    const name = "ozden_safety_window";
    const isInTree = function () { return App.databases.includes(name); };
    await Backend.runQuery(App.open.handle, "", "DROP DATABASE IF EXISTS " + name + ";", true);
    App.btnNewThing.elem.click();
    await WindowCheck.until(function () { return WindowCheck.menuItem("New database…") != null; }, "the menu of the new things");
    WindowCheck.menuItem("New database…").click();
    await WindowCheck.changeSchema(function () {}, [[0, name]], "CREATE DATABASE `" + name + "`", "Make");
    await WindowCheck.until(function () { return isInTree() && getChosenDatabase() == name; }, "the new database in the tree");
    await WindowCheck.changeSchema(function () { SchemaDialog.createTable(name); }, [[0, "first"]], "CREATE TABLE `" + name + "`.`first`", "Make");
    await WindowCheck.until(function () { return findTableTab(name, "first") != null; }, "the table of the new database");
    WindowCheck.expect(true, "New database: made from the button over the tree, chosen in it, and a table is made in it");

    DatabaseDialog.drop("mysql");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("server itself"); }, "why mysql is not dropped");
    WindowCheck.expect(Dialog.getTop().getButton("run").enabled == 0, "Drop the database: not one of the server itself");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "its dialog closes");

    DatabaseDialog.drop(name);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("1 table and 0 rows go with it"); }, "what goes with the database");
    WindowCheck.pressDialogButton("Drop the database");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    WindowCheck.expect(Dialog.getTop() != null && isInTree(), "Drop the database: nothing happens before its name is written");
    WindowCheck.typeInDialog(0, name);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("DROP DATABASE `" + name + "`"); }, "the statement of the drop");
    WindowCheck.pressDialogButton("Drop the database");
    await WindowCheck.until(function () { return !isInTree() && findTableTab(name, "first") == null; }, "the database goes");
    WindowCheck.expect(true, "Drop the database: the tabs of its tables close, the tree has it no more");
};

// A WHOLE DATABASE INTO A FILE, through its window: content: the text of the choice ("": the first one); names: the only
// tables chosen (null: all of them). The answer: { fileName: the name offered, path, text: what the window says at the end }
// WHY chooseSaveFile is replaced: the save dialog of the system waits for a person
WindowCheck.exportDatabase = async function (database, content = "", names = null) {
    const chooseSaveFile = Backend.chooseSaveFile;
    const exported = { fileName: "", path: "", text: "" };
    Backend.chooseSaveFile = function (fileName) {
        exported.fileName = fileName;
        exported.path = WindowCheck.exportPath(fileName);
        return Promise.resolve(exported.path);
    };
    DatabaseExport.open(database);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("What goes into the file"); }, "the window of the export");
    if (content) await WindowCheck.chooseOption("What goes into the file", content);
    if (names) {
        WindowCheck.pressDialogButton("Choose none");
        names.forEach(WindowCheck.pressDialogButton);
    }
    const isCopy = (content == EXPORT_COPY_CONTENT.label);
    WindowCheck.pressDialogButton("Export…");
    await WindowCheck.until(function () {
        if (WindowCheck.dialogText().includes("failed")) return true;
        return isCopy ? Dialog.getTop() == null && App.statusBar.elem.textContent.includes("Copied to") : WindowCheck.dialogText().startsWith("Exported ");
    }, "the end of the export of " + database);
    exported.text = isCopy ? App.statusBar.elem.textContent : WindowCheck.dialogText();
    if (Dialog.getTop()) WindowCheck.pressDialogButton("Close");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the window of the export closes");
    Backend.chooseSaveFile = chooseSaveFile;
    return exported;
};

// A file of an export read back through its window. fill: writes the choices. The answer: the text of its last window (an
// error is one too). WHY chooseDatabaseFile is replaced: the open dialog of the system waits for a person
WindowCheck.importDatabase = async function (path, fill = function () {}, buttonText = "Import") {
    const chooseDatabaseFile = Backend.chooseDatabaseFile;
    Backend.chooseDatabaseFile = function () { return Promise.resolve(path); };
    const startsWith = function (text) { return WindowCheck.dialogText().startsWith(text); };
    DatabaseImport.start();
    await WindowCheck.until(function () { return startsWith("Import ") || startsWith("The file can not"); }, "the window of the import");
    if (startsWith("Import ")) {
        await fill();
        WindowCheck.pressDialogButton(buttonText);
        await WindowCheck.until(function () { return startsWith("Imported ") || startsWith("The import failed"); }, "the end of the import of " + path);
    }
    const text = WindowCheck.dialogText();
    WindowCheck.pressDialogButton(startsWith("Imported ") ? "Close" : "OK");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the window of the import closes");
    Backend.chooseDatabaseFile = chooseDatabaseFile;
    return text;
};

// The file of shop in a new database (a name that is there is refused in the window), then its rows alone into the emptied
// tables of it
WindowCheck.checkDatabaseImport = async function (allPath, rowsPath) {
    const name = "ozden_safety_import";
    const count = WindowCheck.CUSTOMER_COUNT.toLocaleString("en-US");
    await Backend.runQuery(App.open.handle, "", "DROP DATABASE IF EXISTS " + name + ";", true);
    await loadDatabases();
    let offered = "";
    let refused = "";
    const made = await WindowCheck.importDatabase(allPath, async function () {
        offered = Dialog.getTop().elem.querySelector("input").value;
        WindowCheck.typeInDialog(0, "shop");
        WindowCheck.pressDialogButton("Import");
        await WindowCheck.until(function () { return WindowCheck.dialogText().includes("already"); }, "a name that is there is refused");
        refused = WindowCheck.dialogText();
        WindowCheck.typeInDialog(0, name);
    });
    WindowCheck.expect(offered == "shop_2" && refused.includes("There is a database shop already"), "Import a database: a free name is offered (" + offered + "), one that is there is refused");
    const there = await WindowCheck.firstValueIn(name, "SELECT COUNT(*) FROM customers;");
    WindowCheck.expect(made.includes("Into " + name) && made.includes("customers" + count) && Number(there) == WindowCheck.CUSTOMER_COUNT && getChosenDatabase() == name, "Import a database: made, chosen in the tree, its rows counted: " + made.slice(0, 80));

    await Backend.runQuery(App.open.handle, name, "SET foreign_key_checks = 0; DELETE FROM orders; DELETE FROM customers;", true);
    const customers = openTableTab(name, "customers").view;
    await WindowCheck.until(function () { return Boolean(customers.info) && customers.total == 0; }, "the empty customers of the import");
    const chooseIt = function () { return WindowCheck.chooseOption("The database they go into", name); };
    const filled = await WindowCheck.importDatabase(rowsPath, chooseIt);
    await WindowCheck.until(function () { return customers.total == WindowCheck.CUSTOMER_COUNT; }, "the open table shows its new rows");
    WindowCheck.expect(filled.includes("only the rows of 2 tables"), "Import a database: only the rows, into the tables that are there; the open one reads them: " + filled.slice(0, 90));
    const again = await WindowCheck.importDatabase(rowsPath, chooseIt);
    const after = await WindowCheck.firstValueIn(name, "SELECT COUNT(*) FROM customers;");
    WindowCheck.expect(again.includes("Duplicate entry") && again.includes("Nothing is imported") && Number(after) == WindowCheck.CUSTOMER_COUNT, "Import a database: rows that are there already write nothing: " + again.slice(0, 120));
    closeTab(findTableTab(name, "customers"));
    await Backend.changeDatabase(App.open.handle, name, "drop");
    await loadDatabases();
};

// Chooses an option of a SelectBox of the dialog on top, by their texts
WindowCheck.chooseOption = async function (name, text) {
    Dialog.getTop().elem.querySelector("[aria-label='" + name + "']").click();
    let option = null;
    await WindowCheck.until(function () {
        const options = Array.from(document.querySelectorAll("[role=option]"));
        option = options.find(function (item) { return item.offsetWidth > 0 && item.textContent.trim().startsWith(text); });
        return Boolean(option);
    }, "the option " + text);
    option.click();
};

// The first line of a text file (the page reads no file: the preview of an import shows its first rows)
WindowCheck.firstLine = async function (path) {
    const preview = await Backend.previewCsv(path, "|", false);
    return preview.rows[0].join("|");
};

// The export of shop (MySQL): all of it, the rows of two tables, both read back, nothing chosen; a work that runs is asked about before the
// window closes, and Stop ends it
WindowCheck.checkDatabaseExport = async function () {
    const all = await WindowCheck.exportDatabase("shop");
    const count = WindowCheck.CUSTOMER_COUNT.toLocaleString("en-US");
    const line = await WindowCheck.firstLine(all.path);
    WindowCheck.expect(/^shop-\d{4}-\d\d-\d\d\.sql$/.test(all.fileName) && line == "-- Ozden DB export 1", "Export the database: " + all.fileName + ", " + line);
    WindowCheck.expect(all.text.includes("customers" + count) && all.text.includes("permissions are not in the file"), "Export the database: its rows are counted, what is not in the file is said: " + all.text.slice(0, 160));
    const rows = await WindowCheck.exportDatabase("shop", "Only the rows", ["customers", "orders"]);
    WindowCheck.expect(rows.fileName.startsWith("shop-rows-") && rows.text.includes(": 2 tables, "), "Export the database: only the rows of the chosen tables: " + rows.text.slice(0, 90));

    await WindowCheck.checkDatabaseImport(all.path, rows.path);
    WindowCheck.mysqlExport = all.path;

    DatabaseExport.open("shop");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Choose none"); }, "the window of the export again");
    WindowCheck.pressDialogButton("Choose none");
    WindowCheck.pressDialogButton("Export…");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Choose at least one table."); }, "no table is chosen");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the window of the export is cancelled");

    let endWork = null;
    const work = WorkDialog.run({
        titleText: "A work of the check",
        name: "The work",
        handle: App.open.handle,
        start: function () { return new Promise(function (resolve, reject) { endWork = reject; }); },
        describe: function () { return "Working…"; },
    });
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Working… · 1 s"); }, "the seconds of a work");
    const closing = onWindowClose();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("The work is not done"); }, "the question of a window that closes");
    WindowCheck.pressDialogButton("Cancel");
    const isClosed = await closing;
    WindowCheck.pressDialogButton("Stop");
    const isStopping = WindowCheck.dialogText().includes("Stopping…");
    endWork("It was stopped.");
    const ended = await work;
    WindowCheck.expect(!isClosed && isStopping && ended.isStopped && Dialog.getTop() == null, "a work that runs: the window of the app asks before it closes, and Stop ends it");
};

// THE WINDOW OF THE CONDITIONS (its button in the field, the menu of a cell): rows in place of SQL, the text Rust
// writes found by MySQL, the same rows read back from it; the rows with NULL a "not equal" leaves out; a list of the
// values of the column; a wrong value waits
WindowCheck.checkFilterWindow = async function (customers) {
    const filterBefore = customers.filter;
    const filterTo = async function (conditions) {
        FilterDialog.open(customers);
        await WindowCheck.until(function () { return FilterDialog.opened != null; }, "the window of the conditions");
        const filter = FilterDialog.opened;
        if (conditions) {
            filter.conditions = conditions.map(FilterDialog.makeCondition);
            FilterDialog.drawConditions(filter);
            FilterDialog.refresh(filter);
        }
        return filter;
    };
    const applyFilterWindow = async function (filter) {
        await WindowCheck.until(function () { return filter.dialog.getButton("apply").enabled == 1; }, "Apply of the window of the conditions");
        WindowCheck.pressDialogButton("Apply");
        await WindowCheck.until(function () {
            return Dialog.getTop() == null && customers.filter == customers.txtWhere.value && !customers.isLoading();
        }, "the rows of the window of the conditions");
    };
    const threeConditions = [
        { column: "city", ask: "inList", values: ["Ankara", "İzmir"] },
        { column: "created_at", ask: "between", values: ["2026-11-01", "2026-11-30"] },
        { column: "email", ask: "isNull", isOr: true },
    ];
    await applyFilterWindow(await filterTo(threeConditions));
    const filterWanted = await WindowCheck.firstValue("SELECT COUNT(*) FROM customers WHERE (city IN ('Ankara', 'İzmir') AND DATE(created_at) BETWEEN '2026-11-01' AND '2026-11-30') OR email IS NULL");
    const readBack = await filterTo(null);
    const readAsks = readBack.conditions.map(function (condition) { return (condition.isOr ? "or " : "") + condition.ask; }).join(", ");
    const frameText = readBack.lblPreview.elem.textContent;
    WindowCheck.expect(Number(filterWanted) > 0 && String(customers.total) == filterWanted && readAsks == "inList, between, or isNull", "the window of the conditions: " + customers.total + " of " + filterWanted + " rows, read back as " + readAsks + " " + frameText);
    // a wrong number is said under its row and Apply waits; Clear all and Apply show every row
    readBack.conditions = [FilterDialog.makeCondition({ column: "balance", ask: "greater", values: ["1oo"] })];
    FilterDialog.drawConditions(readBack);
    FilterDialog.refresh(readBack);
    await WindowCheck.until(function () { return readBack.rowErrors.some(Boolean); }, "the error of a wrong number");
    const wrongText = readBack.conditions[0].parts.lblNote.elem.textContent;
    const isApplyOff = (readBack.dialog.getButton("apply").enabled == 0);
    WindowCheck.pressDialogButton("Clear all");
    await applyFilterWindow(readBack);
    WindowCheck.expect(wrongText == "balance is a number: \"1oo\" is not one." && isApplyOff && customers.filter == "" && customers.total > Number(filterWanted), "the window of the conditions: " + wrongText + " Clear all: " + customers.total + " rows");
    // the menu of a cell: the list opens with the value of the cell, a search asks the server, a press chooses
    const cityColumn = customers.info.columns.findIndex(function (column) { return column.name == "city"; });
    const cityOfRow = customers.rows[0][cityColumn];
    const otherCity = (cityOfRow == "Berlin") ? "Ankara" : "Berlin";
    customers.menuCell = { rowIndex: 0, columnIndex: cityColumn };
    TableTab.onMenuClick(customers, "filterByList");
    await WindowCheck.until(function () { return FilterDialog.opened != null && Tooltip.openedPopover != null; }, "the list of the values");
    const cityFilter = FilterDialog.opened;
    const bubble = Tooltip.openedPopover.bubble;
    const rowOf = function (text) {
        return Array.from(bubble.elem.querySelectorAll("[role='option']")).find(function (row) { return row.textContent == text; });
    };
    await WindowCheck.until(function () { return Boolean(rowOf(cityOfRow)) && Boolean(rowOf(otherCity)); }, "the cities of the table");
    const search = bubble.elem.querySelector("input");
    search.value = otherCity.slice(0, 4).toLowerCase();
    search.dispatchEvent(new Event("input", { bubbles: true }));
    await WindowCheck.until(function () { return Boolean(rowOf(otherCity)) && !rowOf(cityOfRow); }, "the cities of a search");
    rowOf(otherCity).click();
    const chosenCities = cityFilter.conditions[0].values.join(", ");
    Tooltip.closePopover();
    await applyFilterWindow(cityFilter);
    const twoCities = await WindowCheck.firstValue("SELECT COUNT(*) FROM customers WHERE city IN ('" + cityOfRow + "', '" + otherCity + "')");
    WindowCheck.expect(chosenCities == cityOfRow + ", " + otherCity && String(customers.total) == twoCities, "Filter by a list: " + chosenCities + ": " + customers.total + " of " + twoCities + " rows");
    // "not equal" says that NULL is left out, and takes it in with one press
    const notFilter = await filterTo([{ column: "email", ask: "notEquals", values: ["nobody@example.com"] }]);
    const nullNote = notFilter.conditions[0].parts.note.elem.textContent;
    notFilter.conditions[0].parts.lblAction.elem.click();
    await applyFilterWindow(notFilter);
    const allCustomers = await WindowCheck.firstValue("SELECT COUNT(*) FROM customers");
    WindowCheck.expect(nullNote.includes("NULL are not shown") && String(customers.total) == allCustomers, "the window of the conditions: " + nullNote + ": " + customers.total + " of " + allCustomers + " rows");
    TableTab.setWhereText(customers, filterBefore);
    await WindowCheck.reload(customers, function () { return TableTab.applyFilter(customers, filterBefore); });
};

// A drag of the edge of the title of a column, dx px to the right. Returns the width of the title after it.
WindowCheck.dragTitleEdge = function (view, columnName, dx) {
    const columnIndex = view.info.columns.findIndex(function (column) { return column.name == columnName; });
    const title = view.dataTable.titleCells[columnIndex];
    const rect = title.edge.elem.getBoundingClientRect();
    const point = { bubbles: true, cancelable: true, clientX: rect.left + 4, clientY: rect.top + 4, pointerId: 9, pointerType: "mouse", isPrimary: true, button: 0 };
    title.edge.elem.dispatchEvent(new PointerEvent("pointerdown", point));
    title.edge.elem.dispatchEvent(new PointerEvent("pointermove", Object.assign({}, point, { clientX: point.clientX + dx })));
    title.edge.elem.dispatchEvent(new PointerEvent("pointerup", Object.assign({}, point, { clientX: point.clientX + dx })));
    return title.elem.offsetWidth;
};

WindowCheck.run = async function () {

    // THE PAGE IN THE APP, WITH THE SECURITY POLICY OF tauri.conf.json
    WindowCheck.expect(Backend.isInApp(), "the page runs in the app (window.__TAURI__)");
    // WHY in a later task: WebView2 (Windows) runs this script through its DevTools, which let a text run as code while
    // the script runs; the policy of the page holds the code that runs after it
    await new Promise(function (resolve) { setTimeout(resolve, 0); });
    WindowCheck.expect(!WindowCheck.canRunTextAsCode(), "the security policy is on (a text does not run as code)");
    WindowCheck.expect(WindowCheck.isCodeStyleApplied(), "a style made by the code is applied (style-src of the security policy)");
    await WindowCheck.until(function () { return App.firstStart.visible == 1; }, "the first start");
    WindowCheck.expect(App.connections.length == 0, "the list of the connections of the check is empty at first");

    // A CONNECTION: saved (no password kept), tested, opened
    const settings = { kind: "mysql", host: CHECK.host, port: CHECK.port, user: "root", database: "shop", useTls: false };
    const version = await Backend.testConnection(settings, "", null, "").catch(function (error) { return "ERROR " + error; });
    WindowCheck.expect(/^\d+\.\d+/.test(version), "Test: the server answers with its version: " + version);
    const wrongPort = await WindowCheck.errorOf(Backend.testConnection(Object.assign({}, settings, { port: 1 }), "", null, ""));
    WindowCheck.expect(wrongPort.length > 0, "Test: a wrong port is an error with a text: " + wrongPort.slice(0, 80));

    const saved = await Backend.saveConnection(Object.assign({ id: "", name: "check", keepPassword: false }, settings), null, null);
    WindowCheck.expect(saved.id != "" && saved.keepPassword === false, "Save: the connection gets an id and keeps no password");
    // WHY in memory: the question of the password is a dialog that waits for a person
    App.passwords.set(saved.id, "");
    await onConnectionSaved(saved);
    await WindowCheck.until(function () { return Boolean(App.open); }, "the connection opens");
    WindowCheck.expect(App.connections.length == 1 && App.selConnection.value == saved.id, "the tool bar shows the saved connection");
    // WHY asked here: the page writes it without waiting (an error would only reach the console)
    const rememberError = await WindowCheck.errorOf(Backend.rememberOpenConnection(saved.id));
    WindowCheck.expect(rememberError == "", "Rust keeps the open connection, to open it again at the next start " + rememberError);
    await WindowCheck.until(function () { return App.tablesOf.has("shop"); }, "the tables of shop (the database of the connection opens in the tree)");
    const tableNames = (App.tablesOf.get("shop") || []).map(function (item) { return item.name + ":" + item.kind; }).join(", ");
    WindowCheck.expect(tableNames.includes("customers:table") && tableNames.includes("recent_orders:view") && tableNames.includes("odd `name:table"), "the tree lists the tables and the view of shop: " + tableNames);
    WindowCheck.expect(WindowCheck.brokenPictureCount() == 0, "the icons are drawn (img-src of the security policy)");

    // THE FILTER OF THE TREE looks into a database that was not opened too
    const isMysqlUnread = !App.tablesOf.has("mysql");
    App.txtFilter.setValue("time_zone_leap");
    const textWhileReading = App.tree.emptyText;
    await WindowCheck.until(function () { return App.filterReadOf === null; }, "the filter of the tree has read every database");
    const foundTable = App.tree.getNode(tableKey("mysql", "time_zone_leap_second"));
    WindowCheck.expect(isMysqlUnread && foundTable && !App.tree.getNode(databaseKey("shop")), "Filter tables finds a table of a database that was not opened; before it was read: " + textWhileReading);
    App.txtFilter.setValue("no_such_table");
    WindowCheck.expect(App.tree.emptyText == "No table has \"no_such_table\"", "Filter tables: " + App.tree.emptyText);
    App.txtFilter.setValue("");
    WindowCheck.expect(App.databases.every(function (database) { return Boolean(App.tree.getNode(databaseKey(database))); }), "an empty filter shows every database again");

    // A TABLE: the first page, the values as the server wrote them
    const view = await WindowCheck.openTable("customers");
    const columnOf = function (name) { return view.info.columns.findIndex(function (column) { return column.name == name; }); };
    WindowCheck.expect(view.total == WindowCheck.CUSTOMER_COUNT && view.rows.length == TABLE_PAGE_SIZE, "customers: " + view.total + " rows, a page of " + view.rows.length);
    WindowCheck.expect(view.lblPage.elem.textContent == "1–" + TABLE_PAGE_SIZE + " of 1,284", "the footer: " + view.lblPage.elem.textContent);
    // The last page and the first one (a page turn keeps the count: no COUNT again)
    WindowCheck.expect(view.btnFirst.enabled == 0 && view.btnLast.enabled == 1, "on the first page: First off, Last on");
    await WindowCheck.reload(view, function () { view.btnLast.press(); });
    WindowCheck.expect(view.lblPage.elem.textContent == "1,001–1,284 of 1,284" && view.btnLast.enabled == 0 && view.btnFirst.enabled == 1, "Last: the last page: " + view.lblPage.elem.textContent);
    await WindowCheck.reload(view, function () { view.btnFirst.press(); });
    WindowCheck.expect(view.lblPage.elem.textContent == "1–" + TABLE_PAGE_SIZE + " of 1,284" && WindowCheck.cellText(view, 0, "id") == "1", "First: the first page again: " + view.lblPage.elem.textContent);
    WindowCheck.expect(view.info.canEdit && view.info.key.join() == "id", "customers can be changed, by its key id");

    // THE SCROLL BAR: the thin one of the minimal theme everywhere. A drag that ends on the bar leaves it wide: in
    // WebKit it went thin and wide again.
    await WindowCheck.until(function () { return view.dataTable.scrollBar; }, "the scroll bar of the rows");
    const rowsBar = view.dataTable.scrollBar;
    const barLookOf = function (bar) {
        return [bar.bar_color, bar.bar_width, bar.bar_mouseOverWidth, bar.bar_wideHitArea, bar.showGrip, bar.showDots, bar.neverHide].join(" ");
    };
    WindowCheck.expect(rowsBar.bar_width == 3 && rowsBar.bar_mouseOverWidth == 10 && barLookOf(rowsBar) == barLookOf(App.tree.scrollBar),
        "the scroll bar of the rows is the thin one of the theme, as the one of the tree (" + barLookOf(rowsBar) + ")");
    const barPlace = rowsBar.hitAreaTop.elem.getBoundingClientRect();
    const barX = barPlace.left + barPlace.width / 2;
    const barY = barPlace.top + barPlace.height / 2;
    const sendMouse = function (elem, name, x, y) {
        elem.dispatchEvent(new MouseEvent(name, { bubbles: true, clientX: x, clientY: y }));
    };
    sendMouse(rowsBar.hitAreaTop.elem, "mouseover", barX, barY);
    sendMouse(rowsBar.hitAreaTop.elem, "mousedown", barX, barY);
    const dragLayer = document.elementFromPoint(barX - 200, barY);
    sendMouse(dragLayer, "mousemove", barX - 200, barY + 3);
    sendMouse(dragLayer, "mousemove", barX, barY);
    sendMouse(dragLayer, "mouseup", barX, barY);
    const widthAfterDrag = rowsBar.boxScrollBarTop.width;
    sendMouse(view.dataTable.elem, "mousemove", barX - 200, barY);
    const widthAfterLeave = rowsBar.boxScrollBarTop.width;
    view.dataTable.scrollBox.elem.scrollTop = 0;
    WindowCheck.expect(widthAfterDrag == 10 && widthAfterLeave == 3,
        "a drag that ends on the scroll bar leaves it wide until the mouse leaves it (" + widthAfterDrag + " px, then " + widthAfterLeave + " px)");
    WindowCheck.expect(WindowCheck.cellText(view, 4, "external_id") == "9007199254740998", "a BIGINT over 2^53 is not rounded: " + WindowCheck.cellText(view, 4, "external_id"));
    WindowCheck.expect(view.dataTable.elem.textContent.includes("9007199254740998"), "the table shows it as it is");
    const avatar = WindowCheck.cellText(view, 5, "avatar");
    WindowCheck.expect(avatar && avatar.binary == 8, "a binary value comes as its size and its first bytes: " + JSON.stringify(avatar));

    // A CHANGED CELL, SAVED AND PUT BACK
    const original = WindowCheck.cellText(view, 2, "name");
    const changed = original + " (check)";
    TableTab.setCell(view, 2, 1, changed);
    WindowCheck.expect(view.getChangeCount() == 1 && view.changeGroup.visible == 1, "a changed cell: the footer shows 1 change and Save");
    await WindowCheck.reload(view, function () { return view.save(); });
    WindowCheck.expect(WindowCheck.cellText(view, 2, "name") == changed && view.getChangeCount() == 0, "Save writes it: " + WindowCheck.cellText(view, 2, "name"));
    TableTab.setCell(view, 2, 1, original);
    await WindowCheck.reload(view, function () { return view.save(); });
    WindowCheck.expect(WindowCheck.cellText(view, 2, "name") == original, "the name is put back: " + original);

    // A CELL OF BYTES: its whole value to a file, the file into another cell (the app keeps it until Save), the whole
    // value as an ArrayBuffer (the picture of the value window); then NULL again
    const avatarIndex = view.info.columns.findIndex(function (column) { return column.name == "avatar"; });
    const emptyRow = view.rows.findIndex(function (row, index) { return index > 10 && row[avatarIndex] === null; });
    const emptyId = WindowCheck.cellText(view, emptyRow, "id");
    const bytesCell = TableTab.findCellRequest(view, 5, avatarIndex);
    const avatarFile = WindowCheck.exportPath("avatar.bin");
    const savedSize = await Backend.saveCellFile(App.open.handle, "shop", "customers", bytesCell, avatarFile).catch(String);
    WindowCheck.expect(savedSize === 8, "Save to a file: the whole value of the cell, 8 bytes: " + savedSize);
    const wholeValue = await Backend.cellPicture(App.open.handle, "shop", "customers", bytesCell).catch(String);
    WindowCheck.expect(wholeValue instanceof ArrayBuffer && wholeValue.byteLength == 8, "the picture of the window: the whole value as an ArrayBuffer: " + (wholeValue && wholeValue.byteLength));
    const keptFile = await Backend.keepCellFile(avatarFile).catch(String);
    WindowCheck.expect(keptFile.binary == 8 && keptFile.hex == avatar.hex && keptFile.name == "avatar.bin", "Load from a file: the app keeps it, the page gets its size and first bytes: " + JSON.stringify(keptFile));
    TableTab.setCell(view, emptyRow, avatarIndex, { binary: keptFile.binary, hex: keptFile.hex, file: keptFile.token, name: keptFile.name });
    WindowCheck.expect(TableTab.getShownText(view, emptyRow, avatarIndex) == "File avatar.bin (8 bytes)", "the cell shows the file until Save: " + TableTab.getShownText(view, emptyRow, avatarIndex));
    await WindowCheck.reload(view, function () { return view.save(); });
    const writtenHex = await WindowCheck.firstValue("SELECT HEX(avatar) FROM customers WHERE id = " + emptyId);
    WindowCheck.expect(writtenHex == avatar.hex && view.getChangeCount() == 0, "Save writes the file into the cell: " + writtenHex);
    TableTab.setCell(view, emptyRow, avatarIndex, null);
    await WindowCheck.reload(view, function () { return view.save(); });
    const isNullAgain = await WindowCheck.firstValue("SELECT avatar IS NULL FROM customers WHERE id = " + emptyId);
    WindowCheck.expect(isNullAgain == "1", "the cell is NULL again (its bytes compared by their size and first bytes): " + isNullAgain);

    // TWO SESSIONS: a cell another session changed after the grid read it is not written over
    const rowId = WindowCheck.cellText(view, 2, "id");
    const nameOfRow = async function () {
        const run = await Backend.runQuery(App.open.handle, "shop", "SELECT name FROM customers WHERE id = " + rowId + ";");
        return run.results[0].rows[0][0];
    };

    // SHOW SQL: what Save runs, its values written in (Rust writes it); Close keeps the change, its Save saves
    TableTab.setCell(view, 2, 1, "It's ? new");
    await TableTab.showSaveSql(view);
    const saveSqlText = ValueDialog.current ? ValueDialog.current.field.getText() : "";
    const updateOfSave = "UPDATE `shop`.`customers` SET `name` = 'It''s ? new' WHERE `id` = '" + rowId + "'";
    WindowCheck.expect(saveSqlText.includes("\nSTART TRANSACTION;\n" + updateOfSave) && saveSqlText.includes(" LIMIT 1;\nCOMMIT;"), "Show SQL: the UPDATE of Save with its value written in: " + (saveSqlText.split("\n").find(function (line) { return line.startsWith("UPDATE"); }) || ""));
    const saveSqlEditor = ValueDialog.current ? ValueDialog.current.field.editor : null;
    WindowCheck.expect(saveSqlEditor && saveSqlEditor.language == "sql" && saveSqlEditor.readOnly == 1, "Show SQL: the statements in the colors of SQL, only to read");
    WindowCheck.pressDialogButton("Close");
    WindowCheck.expect(ValueDialog.current == null && view.getChangeCount() == 1 && (await nameOfRow()) == original, "closed, the change still waits for Save");
    await TableTab.showSaveSql(view);
    WindowCheck.pressDialogButton("Save");
    await WindowCheck.until(function () { return view.getChangeCount() == 0 && !view.isSaving; }, "the Save of the window of Show SQL");
    WindowCheck.expect((await nameOfRow()) == "It's ? new", "the Save of that window saves the change");
    TableTab.setCell(view, 2, 1, original);
    await WindowCheck.reload(view, function () { return view.save(); });
    TableTab.setCell(view, 2, 1, changed);
    await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET name = 'Other Session' WHERE id = " + rowId + ";");
    await view.save();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Another session changed name"); }, "the error of a cell changed by another session");
    WindowCheck.expect(WindowCheck.dialogText().includes("id = " + rowId) && view.getChangeCount() == 1, "Save says which row another session changed, and keeps the change: " + WindowCheck.dialogText());
    WindowCheck.pressDialogButton("OK");
    const otherName = await nameOfRow();
    WindowCheck.expect(otherName == "Other Session", "the value of the other session stays: " + otherName);
    TableTab.discardChanges(view);
    await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET name = '" + original.replace(/'/g, "''") + "' WHERE id = " + rowId + ";");
    await WindowCheck.reload(view, function () { return TableTab.loadPage(view); });
    WindowCheck.expect(WindowCheck.cellText(view, 2, "name") == original, "the name is put back again: " + WindowCheck.cellText(view, 2, "name"));

    // A VALUE OF MORE LINES opens in a field of more lines (a field of one line would take the line breaks out):
    // opened and closed it changes nothing, Shift+Enter leaves the field open (a line break), Enter keeps the text; a
    // value of "\r\n" keeps its own line breaks; mixed ones are not opened
    const setNameTo = async function (sqlValue) {
        await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET name = " + sqlValue + " WHERE id = " + rowId + ";");
        await WindowCheck.reload(view, function () { return TableTab.loadPage(view); });
    };
    const pressInCell = function (key, shiftKey = false) {
        view.editor.textElem.dispatchEvent(new KeyboardEvent("keydown", { key: key, shiftKey: shiftKey, bubbles: true, cancelable: true }));
    };
    const writeInCell = async function (text) {
        TableTab.startEdit(view, 2, 1);
        view.editor.textElem.value = text;
        pressInCell("Enter");
        await WindowCheck.reload(view, function () { return view.save(); });
    };
    await setNameTo("CONCAT('Line one', CHAR(10), 'Line two')");
    TableTab.startEdit(view, 2, 1);
    const isAreaOpened = Boolean(view.editor) && view.editor.textElem == view.editor.field.textareaElem && Boolean(view.editor.field.inputBox.scrollBar);
    if (view.editor) pressInCell("Enter", true);
    const isOpenAfterShiftEnter = (view.editor != null);
    if (view.editor) pressInCell("Enter");
    WindowCheck.expect(isAreaOpened && isOpenAfterShiftEnter && view.getChangeCount() == 0 && (await nameOfRow()) == "Line one\nLine two", "a value of two lines opens in a TextAreaField with the scroll bar of the kit (Shift+Enter keeps it open); closed without a change, its line break is kept");
    await writeInCell("Line one\nLine two\nLine three");
    WindowCheck.expect((await nameOfRow()) == "Line one\nLine two\nLine three", "a line written in the field of more lines is saved");
    await setNameTo("CONCAT('a', CHAR(13, 10), 'b')");
    TableTab.startEdit(view, 2, 1);
    TableTab.finishEdit(view, 1);
    const isCrLfKept = (view.getChangeCount() == 0);
    await writeInCell("a\nb\nc");
    WindowCheck.expect(isCrLfKept && (await nameOfRow()) == "a\r\nb\r\nc", "a value of \\r\\n keeps its line breaks: no change when opened and closed, \\r\\n in a line written");
    await setNameTo("CONCAT('a', CHAR(13, 10), 'b', CHAR(10), 'c')");
    TableTab.startEdit(view, 2, 1);
    const isMixedOpened = (view.editor != null);
    const mixedWindow = ValueDialog.current;
    const isMixedShown = Boolean(mixedWindow) && mixedWindow.field.getText() == "a\nb\nc" && mixedWindow.field.editor.textareaElem.readOnly;
    WindowCheck.pressDialogButton("Close");
    TableTab.finishEdit(view, 1);
    WindowCheck.expect(!isMixedOpened && isMixedShown && ValueDialog.current == null && view.getChangeCount() == 0, "a value of mixed line breaks is not opened in the grid: the value window shows it whole, only to read (an SQL tab changes it)");
    await setNameTo("'" + original.replace(/'/g, "''") + "'");

    // THE FIELD OF A CELL AT THE EDGE of the table stays in it (a cell cut by the edge too, the table scrolled aside) and
    // the window does not move aside (a field out of the window scrolled the whole page)
    const tableArea = view.dataTable.scrollBox.elem;
    const wrongFields = [];
    for (const scrollLeft of [0, Math.round((tableArea.scrollWidth - tableArea.clientWidth) / 2)]) {
        tableArea.scrollLeft = scrollLeft;
        const tableRect = view.dataTable.elem.getBoundingClientRect();
        view.info.columns.forEach(function (column, index) {
            const rect = view.dataTable.getRow(2).cells[index].elem.getBoundingClientRect();
            const isSeen = rect.right > tableRect.left && rect.left < tableRect.right;
            if (!isSeen || column.kind == "json" || TableTab.whyNotEditable(view, 2, index)) return;
            TableTab.startEdit(view, 2, index);
            const field = view.editor ? view.editor.field.elem.getBoundingClientRect() : null;
            const isInside = Boolean(field) && field.left >= tableRect.left - 0.5 && field.right <= tableRect.right + 0.5 && page.elem.scrollLeft == 0;
            if (!isInside) wrongFields.push(column.name + (field ? " " + Math.round(field.left) + "-" + Math.round(field.right) + " scrolled " + page.elem.scrollLeft : " (no field)"));
            TableTab.finishEdit(view, 0);
        });
    }
    tableArea.scrollLeft = 0;
    WindowCheck.expect(wrongFields.length == 0 && view.getChangeCount() == 0, "the field of a cell stays in the table at its edges and the window does not move aside: " + wrongFields.join(", "));

    // A TYPED CELL takes only what its column takes (CellValues): letters in a decimal, a day that is not there, an
    // empty NOT NULL date stay in the field with its warning dot; a text the column takes is kept; the arrows count a
    // whole number (a bigint unsigned past 2^53 too); an empty number of a NULL column is NULL
    const typeIn = function (columnName, text, key = "Enter") {
        TableTab.startEdit(view, 2, columnOf(columnName));
        if (!view.editor) return "no field";
        view.editor.textElem.value = text;
        view.editor.textElem.dispatchEvent(new Event("input", { bubbles: true }));
        pressInCell(key);
        const result = view.editor ? "open " + view.editor.field.status : "closed";
        if (view.editor) TableTab.finishEdit(view, 0);
        return result;
    };
    const refusedTexts = [typeIn("balance", "12a"), typeIn("balance", "1,5"), typeIn("balance", "12345678901.5"), typeIn("created_at", "2026-02-30 10:00:00"), typeIn("created_at", ""), typeIn("external_id", "-1"), typeIn("created_at", "2026-02-28 10:00:00.5")];
    // (an empty field of a NOT NULL date shows the mark of a required value: status 1)
    const isEachRefused = refusedTexts.every(function (result, index) { return result == ((index == 4) ? "open 1" : "open 2"); });
    WindowCheck.expect(isEachRefused && view.getChangeCount() == 0, "a typed cell keeps a text its column does not take in the field, with its warning: " + refusedTexts.join(", "));
    const kept = [typeIn("balance", " 12.5 "), typeIn("external_id", ""), typeIn("created_at", "2026-02-28 10:00:00")];
    const keptValues = [TableTab.getCellValue(view, 2, columnOf("balance")), TableTab.getCellValue(view, 2, columnOf("external_id")), TableTab.getCellValue(view, 2, columnOf("created_at"))];
    WindowCheck.expect(kept.join() == "closed,closed,closed" && JSON.stringify(keptValues) == '["12.5",null,"2026-02-28 10:00:00"]', "a text the column takes is kept (the spaces around a number go, an empty number is NULL): " + JSON.stringify(keptValues));
    TableTab.discardChanges(view);

    // THE VALUE WINDOW of a cell takes only what the cell takes (the server would save 12.345 as 12.35 with no error)
    const applyInWindow = function (columnName, text) {
        TableTab.openValue(view, 2, columnOf(columnName));
        const valueWindow = ValueDialog.current;
        if (!valueWindow) return "no window";
        valueWindow.field.editor.textareaElem.value = text;
        WindowCheck.pressDialogButton("Apply");
        if (ValueDialog.current != valueWindow) return "closed";
        const refused = "open: " + WindowCheck.dialogText();
        WindowCheck.pressDialogButton("Cancel");
        return refused;
    };
    const windowRefused = [applyInWindow("balance", "12.345"), applyInWindow("created_at", "2026-02-30 10:00:00")];
    const isWindowRefused = windowRefused[0].includes("At most 2 digits after the dot") && windowRefused[1].includes("There is no such day");
    const windowKept = applyInWindow("balance", " 12.5 ");
    const windowValue = TableTab.getCellValue(view, 2, columnOf("balance"));
    WindowCheck.expect(isWindowRefused && windowKept == "closed" && windowValue == "12.5" && view.getChangeCount() == 1, "the value window refuses a text the cell refuses, and keeps one it takes as the cell does (" + windowValue + "): " + windowRefused.join(" | ").replace(/\s+/g, " "));
    TableTab.discardChanges(view);

    // A ROW DELETED, THEN KEPT AGAIN: its changed cells come back (Save leaves them out while it is deleted)
    TableTab.setCell(view, 2, columnOf("city"), "Kept (check)");
    TableTab.toggleDelete(view, 2);
    const deletedCount = view.getChangeCount();
    const deletedEdits = TableTab.makeEdits(view);
    TableTab.toggleDelete(view, 2);
    const keptCity = TableTab.getCellValue(view, 2, columnOf("city"));
    WindowCheck.expect(deletedCount == 1 && deletedEdits.updates.length == 0 && deletedEdits.deletes.length == 1 && view.getChangeCount() == 1 && keptCity == "Kept (check)", "a deleted row counts once and saves no change of its cells; kept again, its changed cell is back: " + keptCity);
    TableTab.discardChanges(view);
    TableTab.startEdit(view, 2, columnOf("external_id"));
    view.editor.textElem.value = "9007199254740993";
    pressInCell("ArrowUp");
    const stepped = view.editor.textElem.value;
    const align = getComputedStyle(view.editor.textElem).textAlign;
    pressInCell("Escape");
    WindowCheck.expect(stepped == "9007199254740994" && align == "right" && view.getChangeCount() == 0, "↑ counts a whole number by one (no rounding past 2^53: " + stepped + "), a number is written at the right (" + align + ")");

    // PASTE into the selected cell (Cmd / Ctrl + V: the paste event of the browser): a text of the clipboard is checked
    // as a text written; the NULL Ozden DB copied stays NULL (its text is "NULL"), and the menu pastes it too
    const pasteInCell = function (columnName, text) {
        view.dataTable.selectCell(2, view.dataTable.columns[columnOf(columnName)].key);
        view.dataTable.elem.focus();
        const data = new DataTransfer();
        data.setData("text/plain", text);
        view.dataTable.elem.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
        return TableTab.getCellValue(view, 2, columnOf(columnName));
    };
    const balanceBefore = TableTab.getCellValue(view, 2, columnOf("balance"));
    const pastedLetters = pasteInCell("balance", "12a");
    const pastedNumber = pasteInCell("balance", " 42.5 ");
    TableTab.copied = { text: "NULL", value: null };
    const pastedNull = pasteInCell("email", "NULL");
    const cityOfRow = TableTab.getCellValue(view, 2, columnOf("city"));
    const pastedNullText = pasteInCell("city", "NULL");
    TableTab.discardChanges(view);
    TableTab.openCellMenu(view, 2, columnOf("external_id"), 300, 300);
    const pasteItem = view.menu.items.find(function (item) { return item.key == "paste"; });
    view.menu.close();
    view.menuCell = { rowIndex: 2, columnIndex: columnOf("external_id") };
    TableTab.onMenuClick(view, "paste");
    const pastedByMenu = TableTab.getCellValue(view, 2, columnOf("external_id"));
    TableTab.discardChanges(view);
    // Another window had the focus since the NULL was copied: "NULL" may be the word of another app, so it is asked
    TableTab.copied = { text: "NULL", value: null };
    window.dispatchEvent(new Event("blur"));
    const whichNull = [];
    for (const button of ["Cancel", "The word \"NULL\"", "NULL (no value)"]) {
        const emailBefore = JSON.stringify(pasteInCell("email", "NULL"));
        const isAsked = WindowCheck.dialogText().includes("Paste NULL or the word?");
        WindowCheck.pressDialogButton(button);
        await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the question of NULL closes");
        const emailAfter = JSON.stringify(TableTab.getCellValue(view, 2, columnOf("email")));
        whichNull.push(isAsked + " " + ((emailAfter == emailBefore) ? "as it was" : emailAfter));
        TableTab.discardChanges(view);
    }
    const nullOfNumber = pasteInCell("balance", "NULL");
    const isAskedForNumber = Dialog.getTop() != null;
    TableTab.discardChanges(view);
    WindowCheck.expect(whichNull.join() == 'true as it was,true "NULL",true null' && !isAskedForNumber, "a NULL copied before another window had the focus is asked about: " + whichNull.join() + "; not for a number: " + JSON.stringify(nullOfNumber));
    TableTab.copied = null;
    // COPY OF THE VALUE WINDOW: a value it shows unchanged goes as the grid copies it, so a paste writes a NULL and
    // the "\r\n" it had (the field shows "" and "\n")
    const clipboardWrites = [];
    const writeText = navigator.clipboard.writeText;
    navigator.clipboard.writeText = function (text) {
        clipboardWrites.push(text);
        return Promise.resolve();
    };
    const pastedOfWindow = [];
    for (const value of [null, "a\r\nb"]) {
        ValueDialog.open({ titleText: "check", value: value, onApply: function () { return ""; } });
        WindowCheck.pressDialogButton("Copy");
        await WindowCheck.until(function () { return clipboardWrites.length > pastedOfWindow.length && Boolean(TableTab.copied); }, "the copy of the value window");
        WindowCheck.pressDialogButton("Cancel");
        await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the value window closes");
        pastedOfWindow.push(JSON.stringify(clipboardWrites[pastedOfWindow.length]) + " " + JSON.stringify(pasteInCell("email", clipboardWrites[pastedOfWindow.length])));
        TableTab.discardChanges(view);
        TableTab.copied = null;
    }
    navigator.clipboard.writeText = writeText;
    WindowCheck.expect(pastedOfWindow.join() == '"NULL" null,"a\\r\\nb" "a\\r\\nb"', "Copy of the value window: an unchanged NULL and \\r\\n are pasted as they were: " + pastedOfWindow.join());
    WindowCheck.expect(pastedLetters == balanceBefore && pastedNumber == "42.5" && pastedNull === null && pastedNullText == cityOfRow && pasteItem && pasteItem.text == "Paste NULL" && pastedByMenu === null && view.getChangeCount() == 0, "paste: letters do not go into a decimal (" + pastedLetters + "), a number does (" + pastedNumber + "), the NULL Ozden DB copied stays NULL (the keys and the menu: " + (pasteItem ? pasteItem.text : "no item") + "), not in a NOT NULL column");

    // A CELL OF YES / NO (tinyint(1)) is chosen from a list (SelectBox): a value chosen is kept, Escape keeps the cell
    TableTab.startEdit(view, 2, columnOf("is_active"));
    const choiceField = view.editor ? view.editor.field : null;
    const choiceLabels = (choiceField && choiceField.options) ? choiceField.options.map(function (option) { return option.label; }).join("/") : "no list";
    const activeBefore = TableTab.getCellValue(view, 2, columnOf("is_active"));
    const otherActive = (activeBefore == "1") ? "0" : "1";
    if (choiceField) {
        choiceField.setValue(otherActive);
        choiceField.close();
    }
    await WindowCheck.until(function () { return view.editor == null; }, "the list of a cell closes after a choice");
    const activeChosen = TableTab.getCellValue(view, 2, columnOf("is_active"));
    TableTab.discardChanges(view);
    TableTab.startEdit(view, 2, columnOf("is_active"));
    if (view.editor) view.editor.field.close();
    await WindowCheck.until(function () { return view.editor == null; }, "the list of a cell closes with no choice");
    WindowCheck.expect(choiceLabels == "1 (true)/0 (false)" && activeChosen == otherActive && view.getChangeCount() == 0, "a yes / no cell is chosen from a list (" + choiceLabels + "): the value chosen is kept (" + activeChosen + "), a list closed with no choice changes nothing");

    // THE CALENDAR OF A DATE (DatePicker, by its button or Alt+↓): a day chosen changes only the date of the text (its
    // time stays), the field keeps the focus, Enter keeps it
    TableTab.startEdit(view, 2, columnOf("created_at"));
    const dateEditor = view.editor;
    const timeOfCell = dateEditor ? dateEditor.textElem.value.slice(10) : "";
    if (dateEditor && dateEditor.calendarButton) dateEditor.calendarButton.elem.click();
    const isCalendarOpen = Boolean(dateEditor && dateEditor.calendar);
    if (isCalendarOpen) dateEditor.calendar.setDate("2026-02-14");
    const textAfterDay = dateEditor ? dateEditor.textElem.value : "";
    const isFieldFocused = Boolean(dateEditor) && document.activeElement == dateEditor.textElem && !dateEditor.calendar;
    if (view.editor) pressInCell("Enter");
    const dateKept = TableTab.getCellValue(view, 2, columnOf("created_at"));
    TableTab.discardChanges(view);
    WindowCheck.expect(isCalendarOpen && textAfterDay == "2026-02-14" + timeOfCell && isFieldFocused && dateKept == textAfterDay, "a day of the calendar changes only the date (" + textAfterDay + "), the field keeps the focus, Enter keeps it");

    // THE VALUE WINDOW OF A JSON CELL: its levels on lines, its numbers as the server wrote them (9007199254740993 is
    // not a number of JavaScript); a text that is not JSON is not applied; Apply makes a change, Save writes it
    const preferencesIndex = view.info.columns.findIndex(function (column) { return column.name == "preferences"; });
    const preferencesOfRow = async function () {
        const run = await Backend.runQuery(App.open.handle, "shop", "SELECT preferences FROM customers WHERE id = " + rowId + ";");
        return run.results[0].rows[0][0];
    };
    await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET preferences = '{\"big\": 9007199254740993, \"list\": [1.5, {}]}' WHERE id = " + rowId + ";");
    await WindowCheck.reload(view, function () { return TableTab.loadPage(view); });
    TableTab.startEdit(view, 2, preferencesIndex);
    const jsonWindow = ValueDialog.current;
    const jsonText = jsonWindow ? jsonWindow.field.getText() : "";
    WindowCheck.expect(view.editor == null && jsonText == '{\n  "big": 9007199254740993,\n  "list": [\n    1.5,\n    {}\n  ]\n}', "a JSON cell opens in the value window, its levels on lines, its big number kept: " + jsonText.split("\n").join(" "));
    if (jsonWindow) jsonWindow.viewTabs.setValue("table");
    WindowCheck.expect(jsonWindow && jsonWindow.view == "text" && jsonWindow.viewTabs.value == "text" && WindowCheck.dialogText().includes("would write 9007199254740993 as 9007199254740992"), "Table: a number the table would round keeps the value in Text, and the window says why");
    if (jsonWindow) jsonWindow.field.editor.setValue('{"big": 9007199254740993, "list": [');
    WindowCheck.pressDialogButton("Apply");
    WindowCheck.expect(ValueDialog.current == jsonWindow && WindowCheck.dialogText().includes("This is not JSON") && view.getChangeCount() == 0, "a text that is not JSON is not applied: the window says why");
    if (jsonWindow) jsonWindow.field.editor.setValue('{"big": 9007199254740993, "list": [2]}');
    WindowCheck.pressDialogButton("Apply");
    WindowCheck.expect(ValueDialog.current == null && view.getChangeCount() == 1, "Apply makes it a change of the cell");
    await WindowCheck.reload(view, function () { return view.save(); });
    const savedJson = await preferencesOfRow();
    WindowCheck.expect(savedJson == '{"big": 9007199254740993, "list": [2]}', "Save writes it, its big number whole: " + savedJson);

    // A JSON THAT JAVASCRIPT KEEPS LETTER FOR LETTER opens as a table too; a number it would round (a long decimal, a long
    // whole number) is not taken there; what the table wrote comes back to Text, and Apply and Save write it
    await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET preferences = '{\"lang\": \"tr\", \"mails\": true}' WHERE id = " + rowId + ";");
    await WindowCheck.reload(view, function () { return TableTab.loadPage(view); });
    TableTab.startEdit(view, 2, preferencesIndex);
    const tableWindow = ValueDialog.current;
    if (tableWindow) tableWindow.viewTabs.setValue("table");
    const jsonTable = tableWindow ? tableWindow.table : null;
    const tableValue = jsonTable ? jsonTable.getValue() : null;
    WindowCheck.expect(Boolean(jsonTable) && tableWindow.view == "table" && JSON.stringify(tableValue) == '{"lang":"tr","mails":true}', "Table: a JSON object that JavaScript keeps letter for letter opens as a table: " + JSON.stringify(tableValue));
    const writeInJsonOfTable = function (text) {
        jsonTable.setView("json");
        jsonTable.elem.querySelectorAll("textarea")[1].value = text;
    };
    const refusedOfTable = [];
    for (const number of ["9007199254740993", "0.123456789012345678"]) {
        if (jsonTable) writeInJsonOfTable('{"lang": "en", "mails": true, "id": ' + number + '}');
        if (tableWindow) tableWindow.viewTabs.setValue("text");
        const isKept = Boolean(jsonTable) && tableWindow.view == "table" && WindowCheck.dialogText().includes(number + " is not taken: the table would keep it as " + String(Number(number)));
        refusedOfTable.push(isKept);
    }
    WindowCheck.expect(refusedOfTable.join() == "true,true", "Table: a number JavaScript would round is not taken, the table stays and the window says why: " + refusedOfTable.join());
    if (jsonTable) writeInJsonOfTable('{"lang": "en", "mails": true}');
    if (tableWindow) tableWindow.viewTabs.setValue("text");
    const textOfTable = tableWindow ? tableWindow.field.getText() : "";
    WindowCheck.expect(Boolean(jsonTable) && tableWindow.view == "text" && textOfTable == '{\n  "lang": "en",\n  "mails": true\n}', "Table: what the table wrote comes back to Text: " + textOfTable.split("\n").join(" "));
    WindowCheck.pressDialogButton("Apply");
    WindowCheck.expect(ValueDialog.current == null && view.getChangeCount() == 1, "Apply makes the text of the table a change of the cell");
    await WindowCheck.reload(view, function () { return view.save(); });
    const savedOfTable = await preferencesOfRow();
    // WHY two texts: MySQL keeps a JSON in a form of its own and gives it back in one line; MariaDB keeps the text written
    const isSavedOfTable = (savedOfTable == '{"lang": "en", "mails": true}') || (savedOfTable == textOfTable);
    WindowCheck.expect(isSavedOfTable, "Save writes it: " + savedOfTable.split("\n").join(" "));
    // put back as tools/sample-shop.sql made it (the id is the n of its rows)
    await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET preferences = IF(id % 4 = 0, JSON_OBJECT('lang', ELT(1 + id % 3, 'tr', 'en', 'de'), 'mails', id % 2 = 0), NULL) WHERE id = " + rowId + ";");
    await WindowCheck.reload(view, function () { return TableTab.loadPage(view); });

    // A NEW ROW, SAVED WITH THE DEFAULTS, THEN DELETED
    const newIndex = TableTab.addRow(view);
    await WindowCheck.until(function () { return view.editor != null; }, "the field over the first cell a new row needs");
    WindowCheck.expect(view.editor.columnIndex == columnOf("name"), "a new row opens its first required cell: " + view.info.columns[view.editor.columnIndex].name);
    TableTab.finishEdit(view, 0);
    WindowCheck.expect(TableTab.getShownText(view, newIndex, columnOf("id")) == "auto" && TableTab.isMissing(view, newIndex, columnOf("created_at")), "a new row: id is auto, created_at is required");
    TableTab.discardChanges(view);
    WindowCheck.expect(!view.hasChanges() && view.rows.length == TABLE_PAGE_SIZE && view.dataTable.getRows().length == TABLE_PAGE_SIZE, "Discard takes the new row away");

    // UNDO (⌘Z) AND REDO (⇧⌘Z) of the changes not saved: step by step, a Discard too; the key in a field is the field's own
    const pressUndo = function (isRedo, target = document.body) {
        target.dispatchEvent(new KeyboardEvent("keydown", { key: isRedo ? "Z" : "z", shiftKey: isRedo, metaKey: IS_MAC, ctrlKey: !IS_MAC, bubbles: true, cancelable: true }));
    };
    const describeChanges = function () {
        return [view.getChangeCount(), TableTab.getCellValue(view, 1, columnOf("city")), view.deleted.size, view.added.size, view.dataTable.getRows().length - TABLE_PAGE_SIZE].join(" ");
    };
    const undoCity = TableTab.getCellValue(view, 1, columnOf("city"));
    TableTab.setCell(view, 1, columnOf("city"), "Undo A");
    TableTab.setCell(view, 1, columnOf("city"), "Undo B");
    TableTab.toggleDeleteRows(view, [2, 3]);
    TableTab.addRow(view);
    await WindowCheck.until(function () { return view.editor != null; }, "the field over the new row of the undo");
    TableTab.finishEdit(view, 0);
    const allChanges = describeChanges();
    TableTab.discardChanges(view);
    const undoLog = [describeChanges()];
    pressUndo(false, view.txtWhere.inputElement);
    const isFieldLeft = (describeChanges() == undoLog[0]);
    for (let step = 0; step < 5; step++) {
        pressUndo(false);
        undoLog.push(describeChanges());
    }
    const undoWanted = ["0 " + undoCity + " 0 0 0", allChanges, "3 Undo B 2 0 0", "1 Undo B 0 0 0", "1 Undo A 0 0 0", "0 " + undoCity + " 0 0 0"].join(" | ");
    WindowCheck.expect(undoLog.join(" | ") == undoWanted && isFieldLeft, "Undo takes a Discard, a new row, two deleted rows and two texts of a cell back: " + undoLog.join(" | "));
    for (let step = 0; step < 4; step++) pressUndo(true);
    WindowCheck.expect(describeChanges() == allChanges, "Redo does them again: " + describeChanges());
    TableTab.discardChanges(view);

    const addedIndex = TableTab.addRow(view);
    await WindowCheck.until(function () { return view.editor != null; }, "the field over the new row");
    TableTab.finishEdit(view, 0);
    TableTab.setCell(view, addedIndex, columnOf("name"), "Check Row");
    TableTab.setCell(view, addedIndex, columnOf("city"), "Sinop");
    TableTab.setCell(view, addedIndex, columnOf("created_at"), "2026-12-05 10:00:00");
    WindowCheck.expect(view.getChangeCount() == 1, "a new row counts one change");
    await WindowCheck.reload(view, function () { return view.save(); });
    WindowCheck.expect(view.total == WindowCheck.CUSTOMER_COUNT + 1 && !view.undoSteps.length && !view.redoSteps.length, "Save adds the row, and nothing is left to undo: " + view.total + " rows");
    await WindowCheck.reload(view, function () { return TableTab.applyFilter(view, "name = 'Check Row'"); });
    WindowCheck.expect(view.total == 1 && WindowCheck.cellText(view, 0, "is_active") == "1" && WindowCheck.cellText(view, 0, "balance") == "0.00", "the new row took the defaults: is_active " + WindowCheck.cellText(view, 0, "is_active") + ", balance " + WindowCheck.cellText(view, 0, "balance"));
    TableTab.toggleDelete(view, 0);
    WindowCheck.expect(view.deleted.has(0) && view.getChangeCount() == 1, "a row is marked to delete");
    await WindowCheck.reload(view, function () { return view.save(); });
    WindowCheck.expect(view.total == 0, "Save deletes it");
    await WindowCheck.reload(view, function () { return TableTab.applyFilter(view, ""); });
    WindowCheck.expect(view.total == WindowCheck.CUSTOMER_COUNT, "customers has its " + view.total + " rows again");

    // ⌘S TWICE while the first Save waits: the new row is written once (the key does not pass the off Save button)
    const twiceIndex = TableTab.addRow(view);
    await WindowCheck.until(function () { return view.editor != null; }, "the field over the new row");
    TableTab.finishEdit(view, 0);
    TableTab.setCell(view, twiceIndex, columnOf("name"), "Check Twice");
    TableTab.setCell(view, twiceIndex, columnOf("city"), "Sinop");
    TableTab.setCell(view, twiceIndex, columnOf("created_at"), "2026-12-06 10:00:00");
    const pressSave = function () {
        window.dispatchEvent(new KeyboardEvent("keydown", { key: "s", metaKey: IS_MAC, ctrlKey: !IS_MAC, bubbles: true, cancelable: true }));
    };
    pressSave();
    pressSave();
    await WindowCheck.until(function () { return !view.isSaving && !view.isLoading() && !view.hasChanges(); }, "the Save of ⌘S");
    const twiceIds = await WindowCheck.firstValue("SELECT GROUP_CONCAT(id) FROM customers WHERE name = 'Check Twice'");
    WindowCheck.expect(Boolean(twiceIds) && twiceIds.split(",").length == 1, "⌘S twice while the Save waits: the new row is written once (id " + twiceIds + ")");
    if (twiceIds) await Backend.runQuery(App.open.handle, "shop", "DELETE FROM customers WHERE id IN (" + twiceIds + ");");
    // WHY Refresh: a row deleted in the SQL tab is counted again by Refresh (a page turn keeps the count)
    await WindowCheck.reload(view, function () { return view.refresh(); });
    WindowCheck.expect(view.total == WindowCheck.CUSTOMER_COUNT, "customers has its " + view.total + " rows again");

    // THE KEYS OF A ROW: Enter and F2 write the selected cell (at first the first cell a person writes, not the auto
    // id), Enter in the field keeps the text and gives the keys back to the rows, the menu key (Shift+F10) opens the
    // menu of that cell
    const pressOnRows = function (key, shiftKey = false) {
        view.dataTable.elem.dispatchEvent(new KeyboardEvent("keydown", { key: key, shiftKey: shiftKey, bubbles: true, cancelable: true }));
    };
    const pressInField = function (key) {
        view.editor.textElem.dispatchEvent(new KeyboardEvent("keydown", { key: key, bubbles: true, cancelable: true }));
    };
    const fieldColumn = function () {
        return view.editor ? view.info.columns[view.editor.columnIndex].name : "no field";
    };
    view.dataTable.elem.focus();
    view.dataTable.select(2, 1);
    pressOnRows("Enter");
    const enterColumn = fieldColumn();
    if (view.editor) {
        view.editor.textElem.value = "Typed With Keys";
        pressInField("Enter");
    }
    WindowCheck.expect(enterColumn == "name" && !view.editor && TableTab.getCellValue(view, 2, 1) == "Typed With Keys" && document.activeElement == view.dataTable.elem, "Keys: Enter writes the first cell of the selected row (" + enterColumn + "), Enter in the field keeps the text and gives the keys back to the rows");
    TableTab.discardChanges(view);
    pressOnRows("F2");
    const f2Column = fieldColumn();
    if (view.editor) pressInField("Escape");
    WindowCheck.expect(f2Column == "name" && !view.editor && view.getChangeCount() == 0, "Keys: F2 opens it too, Escape leaves it as it was");

    // AN OPEN FIELD IS A CHANGE: a Save does not let a text go that its column does not take, and what Discard takes from
    // a field comes back with ⌘Z
    TableTab.startEdit(view, 2, columnOf("created_at"));
    view.editor.textElem.value = "soon";
    pressSave();
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    const keptText = view.editor ? view.editor.textElem.value : "no field";
    if (view.editor) pressInField("Escape");
    TableTab.startEdit(view, 2, columnOf("name"));
    view.editor.textElem.value = "Not Lost";
    TableTab.discardChanges(view);
    const discardedCount = view.getChangeCount();
    TableUndo.undo(view);
    const backText = TableTab.getCellValue(view, 2, columnOf("name"));
    WindowCheck.expect(keptText == "soon" && !view.isSaving && discardedCount == 0 && backText == "Not Lost", "An open field: ⌘S keeps the text the column does not take (" + keptText + "), ⌘Z brings back the one of a Discard (" + backText + ")");
    TableTab.discardChanges(view);
    pressOnRows("F10", true);
    const menuCell = view.menuCell || {};
    WindowCheck.expect(view.menu.isOpen() == 1 && menuCell.rowIndex == 2 && menuCell.columnIndex == 1, "Keys: Shift+F10 opens the menu of that cell");
    view.menu.close();
    // THE MOUSE (onRowDoubleClick, onContextMenu of DataTable): a double click writes the cell under it, a right click
    // opens the menu of its cell and selects its row
    const mouseOnCell = function (type, rowIndex, columnName) {
        const columnIndex = view.info.columns.findIndex(function (column) { return column.name == columnName; });
        const cell = view.dataTable.getRow(rowIndex).cells[columnIndex];
        const rect = cell.elem.getBoundingClientRect();
        const point = { bubbles: true, cancelable: true, clientX: rect.left + 4, clientY: rect.top + 4, button: (type == "contextmenu") ? 2 : 0 };
        cell.label.elem.dispatchEvent(new MouseEvent(type, point));
        return columnIndex;
    };
    mouseOnCell("dblclick", 1, "city");
    const doubleClickColumn = fieldColumn();
    if (view.editor) pressInField("Escape");
    const emailIndex = mouseOnCell("contextmenu", 3, "email");
    const rightClickCell = view.menuCell || {};
    WindowCheck.expect(doubleClickColumn == "city" && view.menu.isOpen() == 1 && rightClickCell.rowIndex == 3 && rightClickCell.columnIndex == emailIndex && view.dataTable.getSelectedIds().join() == "3", "Mouse: a double click writes the cell under it (" + doubleClickColumn + "), a right click opens the menu of its cell and selects its row");
    view.menu.close();
    // (the next steps start from the cell the keys selected)
    view.dataTable.selectCell(2, "name", 1);
    view.dataTable.elem.focus();

    // THE GRID: → goes to the next cell and Enter writes it; Shift+↓ selects more rows, they copy as TSV and Delete
    // marks them all (again: keeps them); the menu of a selected row works on all of them; a drag of the edge of a
    // title changes the width of its column
    const selectedColumnName = function () {
        return view.dataTable.selectedColumn ? view.dataTable.selectedColumn.key : "none";
    };
    pressOnRows("ArrowRight");
    const rightColumn = selectedColumnName();
    pressOnRows("Enter");
    const rightField = fieldColumn();
    if (view.editor) pressInField("Escape");
    const nextColumn = view.info.columns[columnOf("name") + 1].name;
    WindowCheck.expect(rightColumn == nextColumn && rightField == nextColumn && view.getChangeCount() == 0, "Grid: → goes to the next cell (" + rightColumn + "), Enter writes it");
    pressOnRows("ArrowDown", true);
    pressOnRows("ArrowDown", true);
    const selectedIds = view.dataTable.getSelectedIds().join(",");
    const tsvLines = view.dataTable.getSelectedText(1).split("\n");
    const firstName = view.info.columns[0].name;
    const isTsv = tsvLines.length == 4 && tsvLines[0].split("\t")[0] == firstName && tsvLines[1].split("\t")[0] == WindowCheck.cellText(view, 2, firstName);
    WindowCheck.expect(selectedIds == "2,3,4" && isTsv, "Grid: Shift+↓ twice selects rows " + selectedIds + "; they copy as TSV with the column names");
    pressOnRows("Delete");
    const isAllMarked = [2, 3, 4].every(function (index) { return view.deleted.has(index); }) && view.getChangeCount() == 3;
    const menuItems = TableTab.makeMenuItems(view, 3, 1).map(function (item) { return item.text || item; });
    pressOnRows("Delete");
    WindowCheck.expect(isAllMarked && view.deleted.size == 0 && view.getChangeCount() == 0, "Grid: Delete marks the 3 rows, Delete again keeps them");
    WindowCheck.expect(menuItems.includes("Copy the 3 rows with the column names") && menuItems.includes("Keep the 3 rows"), "Grid: the menu of a selected row works on the 3 rows: " + menuItems.filter(function (text) { return text.includes("rows"); }).join(", "));
    const nameStart = view.dataTable.titleCells[columnOf("name")].elem.offsetWidth;
    const nameAfter = WindowCheck.dragTitleEdge(view, "name", 80);
    const isWider = Math.abs(nameAfter - (nameStart + withPageZoom(80))) <= 1;
    const cellWidth = view.dataTable.rowList[0].cells[columnOf("name")].elem.offsetWidth;
    WindowCheck.expect(isWider && cellWidth == nameAfter && view.columnWidths.name == nameAfter, "Grid: a drag of the edge of a title widens its column (" + nameStart + " -> " + nameAfter + " px), the cells too, the tab keeps it");
    view.dataTable.clearSelection(1);

    // THE STRUCTURE: the columns and the CREATE statement
    view.modeTabs.setValue("structure");
    await WindowCheck.until(function () { return view.mode == "structure" && view.structureTable && !view.isLoading(); }, "the structure of customers");
    const createSql = view.structureEditor.getValue();
    WindowCheck.expect(view.structureTable.getRows().length == 10 && view.footer.visible == 0, "Structure: " + view.structureTable.getRows().length + " columns, no pages of rows");
    WindowCheck.expect(createSql.startsWith("CREATE TABLE `customers`") && createSql.includes("KEY `city` (`city`)"), "Structure: the CREATE statement with its index");
    view.modeTabs.setValue("rows");
    WindowCheck.expect(view.mode == "rows" && view.tableHolder.visible == 1 && view.footer.visible == 1, "Rows again");

    // THE CONDITION AND THE ORDER
    await WindowCheck.reload(view, function () { return TableTab.applyFilter(view, "city = 'İzmir'"); });
    WindowCheck.expect(view.total == WindowCheck.IZMIR_COUNT, "WHERE city = 'İzmir': " + view.total + " rows");

    // THE BUTTONS IN THE FIELD OF THE CONDITION: Apply takes the main color while the text waits, Clear is seen with a text
    const typeWhere = function (text) {
        view.txtWhere.value = text;
        view.txtWhere.inputElement.dispatchEvent(new Event("input", { bubbles: true }));
    };
    typeWhere("city = 'İzmir'");
    const isApplyQuiet = (view.btnApplyWhere.tone == "" && view.btnClearWhere.visible == 1);
    typeWhere("city = 'Ankara'");
    const isApplyLit = (view.btnApplyWhere.tone == INK_TONE);
    await WindowCheck.reload(view, function () { view.btnApplyWhere.elem.click(); });
    await WindowCheck.until(function () { return view.filter == "city = 'Ankara'" && !view.isLoading(); }, "the rows after a press of Apply");
    const isApplied = (view.btnApplyWhere.tone == "");
    view.btnClearWhere.elem.click();
    await WindowCheck.until(function () { return view.filter == "" && !view.isLoading(); }, "the rows after a press of Clear");
    WindowCheck.expect(isApplyQuiet && isApplyLit && isApplied && view.total == WindowCheck.CUSTOMER_COUNT && view.txtWhere.value == "" && view.btnClearWhere.visible == 0, "WHERE: Apply and Clear in the field: " + view.total + " rows after Clear");
    await WindowCheck.reload(view, function () {
        typeWhere("city = 'İzmir'");
        return TableTab.applyFilter(view, "city = 'İzmir'");
    });

    await WindowCheck.checkFilterWindow(view);

    // A CONDITION LET GO: with a change not saved, Enter (and Escape) in the field asks first; after Cancel the field
    // shows the condition of the rows (and of Export) again, not the one let go
    const cancelWhere = async function (key) {
        view.txtWhere.inputElement.dispatchEvent(new KeyboardEvent("keydown", { key: key, bubbles: true, cancelable: true }));
        await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Discard 1 changed cell?"); }, "the question before the condition changes");
        WindowCheck.pressDialogButton("Cancel");
        await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the question closes");
    };
    TableTab.setCell(view, 0, 1, "Not Saved");
    view.txtWhere.value = "city = 'Ankara'";
    await cancelWhere("Enter");
    const whereAfterEnter = view.txtWhere.value;
    await cancelWhere("Escape");
    const isWhereKept = (whereAfterEnter == "city = 'İzmir'" && view.txtWhere.value == "city = 'İzmir'" && view.filter == "city = 'İzmir'");
    WindowCheck.expect(isWhereKept && view.total == WindowCheck.IZMIR_COUNT, "WHERE: after Cancel (Enter, then Escape) the field shows the condition of the rows: " + whereAfterEnter + " / " + view.txtWhere.value);
    TableTab.discardChanges(view);

    // A NARROW TAB (the narrowest window, a change not saved): Open as SQL, Add row, Import and Export become icons.
    // WHY a wide tab of its own: the window of a runner may be smaller than 1100 px (its tab already narrow)
    const wideTabWidth = BUTTON_ICONS_WIDTH + 100;
    view.box.width = wideTabWidth;
    await WindowCheck.until(function () { return view.isNarrow == 0; }, "the wide tab");
    const whereWidth = view.txtWhere.elem.offsetWidth;
    view.box.width = 589; // the tab of the narrowest window (820 px)
    await WindowCheck.until(function () { return view.isNarrow == 1; }, "the narrow tab");
    const namedButtons = [view.btnOpenSql, view.btnAddRow, view.btnShowSql, view.btnImport, view.btnExport];
    const iconsShown = namedButtons.every(function (button) { return button.labelText === "" && !button.label && button.tooltip && button.elem.offsetWidth == button.elem.offsetHeight; });
    WindowCheck.expect(iconsShown, "a narrow tab shows Open as SQL, Add row, Show SQL, Import and Export as icons (square, their names in a bubble)");
    // WHY a change: its group is the widest part of the footer
    TableTab.setCell(view, 2, 1, "Narrow");
    const footerElem = view.footer.elem;
    const pageElem = view.lblPage.elem;
    const isFooterWhole = footerElem.scrollWidth <= footerElem.clientWidth && pageElem.scrollWidth <= pageElem.clientWidth && view.btnLast.elem.offsetWidth == view.btnLast.elem.offsetHeight;
    WindowCheck.expect(isFooterWhole, "a narrow tab with a change keeps the footer whole: " + pageElem.textContent + ", the last arrow " + view.btnLast.elem.offsetWidth + " px");
    const isSaveNamed = (view.btnDiscard.labelText == "Discard" && view.btnSave.labelText == "Save" && !view.btnDiscard.tooltip);
    // the narrowest tab (the side drawn wide): first Discard, then Save are icons, their names in a bubble
    view.box.width = MAIN_MIN_WIDTH;
    await WindowCheck.until(function () { return view.btnSave.labelText == ""; }, "Save as an icon");
    const isSaveIcon = [view.btnDiscard, view.btnSave].every(function (button) { return button.labelText == "" && button.tooltip && button.icon.visible == 1; });
    WindowCheck.expect(isSaveNamed && isSaveIcon && footerElem.scrollWidth <= footerElem.clientWidth, "the narrowest tab: Discard and Save are icons only there, the footer is whole: " + footerElem.scrollWidth + " of " + footerElem.clientWidth + " px");
    TableTab.discardChanges(view);
    view.box.width = wideTabWidth;
    await WindowCheck.until(function () { return view.isNarrow == 0; }, "the tab wide again");
    const namesBack = namedButtons.map(function (button) { return button.label ? button.label.elem.textContent : ""; }).join(", ");
    const isWhereBack = (view.txtWhere.elem.offsetWidth == whereWidth);
    WindowCheck.expect(namesBack == "Open as SQL, Add row, Show SQL, Import, Export" && namedButtons.every(function (button) { return !button.tooltip; }) && isWhereBack, "a wide tab shows their names again: " + namesBack);
    view.box.width = "100%";

    // EXPORT, into the folder of the check (WHY not through the button: the save dialog waits for a person)
    const request = TableTab.makeRequest(view);
    const exported = await Backend.exportTable(App.open.handle, request, "csv", WindowCheck.exportPath("izmir.csv")).catch(String);
    WindowCheck.expect(exported.rows === WindowCheck.IZMIR_COUNT && exported.retyped.length == 0 && view.btnExport.visible == 1, "Export: every row of the condition, not only the page: " + JSON.stringify(exported));
    const asSql = await Backend.exportTable(App.open.handle, request, "sql", WindowCheck.exportPath("izmir.sql")).catch(String);
    WindowCheck.expect(asSql.rows === WindowCheck.IZMIR_COUNT, "Export as SQL INSERT statements: " + JSON.stringify(asSql));
    const withStructure = await Backend.exportTable(App.open.handle, request, "sqlWithStructure", WindowCheck.exportPath("izmir-table.sql")).catch(String);
    WindowCheck.expect(withStructure.rows === WindowCheck.IZMIR_COUNT, "Export as SQL with its CREATE TABLE: " + JSON.stringify(withStructure));
    view.btnExport.elem.click();
    const structureItem = WindowCheck.menuItem("SQL with CREATE TABLE…");
    view.btnExport.menu.close();
    WindowCheck.expect(Boolean(structureItem), "the Export menu of a table offers SQL with CREATE TABLE");
    const noFolder = await WindowCheck.errorOf(Backend.exportTable(App.open.handle, request, "csv", WindowCheck.exportPath("no-folder/a.csv")));
    WindowCheck.expect(noFolder.startsWith("The file could not be made"), "Export into a folder that is not there is an error: " + noFolder);
    WindowCheck.expect(typeof window.__TAURI__.dialog.save == "function", "the save dialog of the system is there (tauri-plugin-dialog)");

    // OPEN AS SQL: the SELECT of the rows shown (Rust writes it) in a new SQL tab; it runs and gives the rows of the page
    await TableTab.openAsSql(view);
    const sqlTab = App.activeTab;
    const sqlText = (sqlTab && sqlTab.kind == "query") ? sqlTab.view.editor.getValue() : "";
    WindowCheck.expect(sqlText == "SELECT *\nFROM `shop`.`customers`\nWHERE city = 'İzmir'\nORDER BY `id` ASC\nLIMIT 500;", "Open as SQL: the SELECT of the rows shown in a new SQL tab: " + sqlText.split("\n").join(" "));
    if (sqlTab && sqlTab.kind == "query") {
        await sqlTab.view.run();
        const sqlRows = sqlTab.view.resultTable ? sqlTab.view.resultTable.rows.length : 0;
        WindowCheck.expect(sqlRows == Math.min(WindowCheck.IZMIR_COUNT, TABLE_PAGE_SIZE), "Open as SQL: it runs and gives the rows of the page: " + sqlRows);
        closeTab(sqlTab);
    }
    showTab(findTableTab("shop", "customers").key);
    const filterBeforeError = view.filter;
    await WindowCheck.reload(view, function () {
        typeWhere("1 = 1; DROP TABLE customers");
        return TableTab.applyFilter(view, view.txtWhere.value);
    });
    WindowCheck.expect(view.lblError.visible == 1 && view.lblError.elem.textContent.includes(";"), "a second statement in WHERE is refused: " + view.lblError.elem.textContent);
    // THE ROWS STAY UNDER THEIR OWN CONDITION when the new one fails: an Export would write other rows than the ones shown
    const refusedWhere = view.txtWhere.value;
    const askedAfterError = TableTab.makeRequest(view).filter;
    WindowCheck.expect(askedAfterError == filterBeforeError && refusedWhere.includes("DROP TABLE") && view.btnApplyWhere.tone == INK_TONE, "a condition that fails: the rows shown keep theirs (Export takes it), the field keeps the text: " + JSON.stringify(askedAfterError));
    // AN ERROR IN THE STATUS BAR goes when what it says is over: the rows are read, or another message comes after it
    const statusText = function () { return App.statusBar.elem.textContent; };
    const isErrorSaid = statusText().includes("could not be read");
    await WindowCheck.reload(view, function () { return TableTab.applyFilter(view, ""); });
    WindowCheck.expect(isErrorSaid && statusText().includes("Connected"), "the status bar: the error of a condition goes when the rows are read again: " + statusText());
    showError("Error of the first try");
    setStatus("Saved", "success", 50);
    await WindowCheck.until(function () { return !statusText().includes("Saved"); }, "the end of the message in the status bar");
    WindowCheck.expect(statusText().includes("Connected"), "the status bar: an old error does not come back after Saved: " + statusText());
    view.dataTable.sortBy("id", "desc");
    await WindowCheck.reload(view, function () { return TableTab.onSort(view, view.dataTable); });
    WindowCheck.expect(WindowCheck.cellText(view, 0, "id") == String(WindowCheck.CUSTOMER_COUNT), "a click on id orders all the pages: the first row is " + WindowCheck.cellText(view, 0, "id"));

    // A TABLE WITH NO KEY, AND A TABLE OF ODD NAMES
    const logView = await WindowCheck.openTable("log_lines");
    WindowCheck.expect(logView.info && !logView.info.canEdit && logView.readOnlyGroup.visible == 1, "a table with no key is read only: " + (logView.info ? logView.info.readOnlyReason : ""));
    const oddView = await WindowCheck.openTable("odd `name");
    const oddText = oddView.dataTable ? oddView.dataTable.elem.textContent : "";
    WindowCheck.expect(oddText.includes("<b>html</b>") && oddText.includes("<img src=x onerror=alert(1)>"), "names and values with tags are shown as they are written");
    WindowCheck.expect(!document.querySelector('img[src="x"]'), "a tag in a name or a value does not become HTML");

    // A QUERY OF THREE STATEMENTS: rows, a change, an error
    const queryTab = openQueryTab();
    const query = queryTab.view;

    // THE NAMES THE EDITOR OFFERS: the tables of shop, the columns of a table after its name and a dot
    await WindowCheck.until(function () { return query.completionDatabase == "shop"; }, "the names of shop in the editor");
    const completionText = function (text) {
        query.editor.setValue(text);
        const area = query.editor.textareaElem;
        area.focus();
        area.selectionStart = area.value.length;
        area.selectionEnd = area.value.length;
        query.editor.openCompletion();
        const shown = query.editor.isCompletionOpen() ? query.editor.completionRows.elem.textContent : "";
        query.editor.closeCompletion();
        return shown;
    };
    const tablesShown = completionText("SELECT * FROM ord");
    WindowCheck.expect(tablesShown.includes("orders") && tablesShown.includes("order_items"), "completion: the tables of shop are offered (ord: orders, order_items)");
    const columnsShown = completionText("SELECT customers.");
    WindowCheck.expect(columnsShown.includes("city") && columnsShown.includes("varchar(60)") && !columnsShown.includes("ordered_on"), "completion: after customers. its columns with their types, not the ones of another table");
    // A NAME THAT NEEDS QUOTES: the list shows it plain, Enter writes it in its quotes, and the statement runs
    completionText("SELECT * FROM odd");
    query.editor.openCompletion();
    query.editor.textareaElem.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    const oddSql = query.editor.getValue();
    await query.run();
    WindowCheck.expect(oddSql == "SELECT * FROM `odd ``name`" && !query.lastRun.error, "completion: a name that needs quotes is written in them, and runs: " + oddSql + " " + (query.lastRun.error || ""));
    // A HELD ⌘↵ / Ctrl + Enter runs once: its repeats after a short run would run the statement again
    const heldKey = function (isRepeat) {
        const keys = { key: "Enter", metaKey: IS_MAC, ctrlKey: !IS_MAC, repeat: isRepeat, bubbles: true, cancelable: true };
        const event = new KeyboardEvent("keydown", keys);
        query.editor.textareaElem.dispatchEvent(event);
        return event.defaultPrevented;
    };
    query.editor.setValue("SELECT 1 AS held");
    const runBeforeHeld = query.runNumber;
    const isRepeatTaken = heldKey(true);
    const runOfRepeat = query.runNumber;
    heldKey(false);
    await WindowCheck.until(function () { return !query.isRunning && query.lastSql == "SELECT 1 AS held"; }, "the run of the first press");
    WindowCheck.expect(isRepeatTaken && runOfRepeat == runBeforeHeld && query.runNumber == runBeforeHeld + 1 && query.editor.getValue() == "SELECT 1 AS held", "a held " + MOD_KEY_NAME + "↵ runs once, and its repeats write nothing: " + (query.runNumber - runBeforeHeld));
    // JOIN ... ON: a space typed right after "JOIN customers c ON" opens the list by itself, the condition of the
    // foreign key first (both ways: from orders to customers and from order_items to orders); Enter writes it
    const typeJoinOn = function (text) {
        query.editor.setValue(text);
        const area = query.editor.textareaElem;
        area.focus();
        area.selectionStart = area.value.length;
        area.selectionEnd = area.value.length;
        document.execCommand("insertText", false, " ");
        return query.editor.isCompletionOpen() ? query.editor.completionRows.elem.textContent : "";
    };
    const joinShown = typeJoinOn("SELECT * FROM orders o JOIN customers c ON");
    WindowCheck.expect(joinShown.startsWith("c.id = o.customer_idorders → customers"), "completion: after JOIN customers c ON, the condition of its foreign key first, by itself: " + joinShown.slice(0, 40));
    query.editor.textareaElem.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    WindowCheck.expect(query.editor.getValue() == "SELECT * FROM orders o JOIN customers c ON c.id = o.customer_id", "Enter writes it: " + query.editor.getValue());
    const otherWayShown = typeJoinOn("SELECT * FROM orders JOIN order_items AS i ON");
    query.editor.closeCompletion();
    WindowCheck.expect(otherWayShown.startsWith("i.order_id = orders.idorder_items → orders"), "completion: the key of the joined table to a table before it, by its name when it has no alias: " + otherWayShown.slice(0, 40));
    const noKeyShown = typeJoinOn("SELECT * FROM products p JOIN customers c ON");
    query.editor.closeCompletion();
    WindowCheck.expect(noKeyShown == "", "completion: no list by itself after ON when no foreign key links the tables");
    query.editor.setValue("SELECT city, COUNT(*) AS n FROM customers GROUP BY city ORDER BY city;\nUPDATE customers SET is_active = is_active WHERE id = 1;\nSELECT emial FROM customers;");
    WindowCheck.expect(App.btnRun.visible == 1, "Run is in the tool bar on a query");
    await query.run();
    const run = query.lastRun || { results: [], error: "" };
    WindowCheck.expect(run.results.length == 2 && String(run.error).startsWith("Error 1054"), "the results before the error are kept, then the error: " + run.results.length + ", " + run.error);
    WindowCheck.expect(query.resultTable && query.resultTable.rows.length == WindowCheck.CITY_COUNT, "the result of the SELECT is in the table: " + (query.resultTable ? query.resultTable.rows.length : 0) + " rows");
    WindowCheck.expect(query.lblSummary.elem.textContent == "Error 1054 (42S22)", "the head of the result names the error: " + query.lblSummary.elem.textContent);
    WindowCheck.expect(query.btnExport.visible == 0, "a run of more statements can not be exported");

    // EXPORT OF A QUERY: it runs again, in a transaction that can not change data
    query.editor.setValue("-- the cities\nSELECT city, COUNT(*) AS n FROM customers GROUP BY city;");
    await query.run();
    WindowCheck.expect(query.btnExport.visible == 1, "one SELECT can be exported");
    query.btnExport.elem.click();
    const hasNoStructureItem = !WindowCheck.menuItem("SQL with CREATE TABLE…") && Boolean(WindowCheck.menuItem("CSV…"));
    query.btnExport.menu.close();
    WindowCheck.expect(hasNoStructureItem, "the Export menu of a result has no CREATE TABLE (a result has no table of its own)");
    QueryTab.openValue(query, 0, 0);
    const resultWindow = ValueDialog.current;
    const isResultShown = Boolean(resultWindow) && resultWindow.field.getText() == query.shownResult.rows[0][0] && resultWindow.field.editor.textareaElem.readOnly;
    WindowCheck.pressDialogButton("Close");
    WindowCheck.expect(isResultShown && ValueDialog.current == null, "a cell of a result opens in the value window, only to read: " + query.shownResult.rows[0][0]);
    const cities = await Backend.exportQuery(App.open.handle, "shop", query.lastSql, "csv", WindowCheck.exportPath("cities.csv")).catch(String);
    WindowCheck.expect(cities.rows === WindowCheck.CITY_COUNT, "Export of a query: " + JSON.stringify(cities));
    const change = await WindowCheck.errorOf(Backend.exportQuery(App.open.handle, "shop", "DELETE FROM log_lines", "csv", WindowCheck.exportPath("change.csv")));
    WindowCheck.expect(change.includes("reads rows"), "an export does not run a statement that changes data: " + change);

    // STOP
    query.editor.setValue("SELECT SLEEP(5) FROM products LIMIT 2;");
    const started = Date.now();
    const running = query.run();
    await WindowCheck.until(function () { return App.btnStop.visible == 1; }, "Stop while the query runs");
    await query.stop();
    await running;
    const millis = Date.now() - started;
    WindowCheck.expect(millis < WindowCheck.STOP_LIMIT && Boolean(query.lastRun.error), "Stop ends the query in " + millis + " ms: " + query.lastRun.error);

    // THE HISTORY: every run, the newest first (history.json of the folder of the check; the oldest: Open as SQL)
    const history = await WindowCheck.historyWith(6);
    const firstWords = history.map(function (item) { return item.sql.replace(/\s+/g, " ").slice(0, 16); }).join(" | ");
    const isInOrder = history[0].sql.startsWith("SELECT SLEEP(5)") && history[1].sql.startsWith("-- the cities") && history[5].sql.startsWith("SELECT *\nFROM `shop`.`customers`");
    WindowCheck.expect(history.length == 6 && isInOrder, "History: the 6 runs, the newest first: " + firstWords);
    const isSecretKept = await Backend.addHistory(App.open.connection.id, "shop", "CREATE USER 'a'@'%' IDENTIFIED BY 'secret'");
    WindowCheck.expect(isSecretKept === false, "a query with a password is not kept in the history");
    WindowCheck.expect(makeHistoryMenuItems(history).length == history.length + 2, "the menu of the history: the queries, then Clear");
    const historyTab = useHistoryQuery(history[1]);
    WindowCheck.expect(historyTab && historyTab != queryTab && historyTab.view.editor.getValue() == history[1].sql, "a query of the history opens in a new tab (the one in front has a text)");
    await Backend.clearHistory(App.open.connection.id);
    const cleared = await Backend.listHistory(App.open.connection.id);
    WindowCheck.expect(cleared.length == 0, "Clear forgets the queries of the connection");

    // EXPORT OF A QUERY that uses a variable of its tab: it runs in the session of the tab, the choice of the
    // file given by the check
    query.editor.setValue("SET @last_id = 3;");
    await query.run();
    query.editor.setValue("SELECT id FROM customers WHERE id <= @last_id;");
    await query.run();
    const chooseSaveFile = Backend.chooseSaveFile;
    Backend.chooseSaveFile = function () { return Promise.resolve(WindowCheck.exportPath("by-variable.csv")); };
    QueryTab.exportRows(query, "csv");
    await WindowCheck.until(function () { return App.statusBar.elem.textContent.includes("by-variable.csv") && !query.isExporting; }, "the export of the rows of a tab");
    Backend.chooseSaveFile = chooseSaveFile;
    WindowCheck.expect(App.statusBar.elem.textContent.includes("Exported 3 rows"), "Export of a query with a variable of its tab: " + App.statusBar.elem.textContent);

    // A RESULT sorted by a long number: JavaScript would round both of these to the same one
    query.editor.setValue("SELECT 9007199254740993 AS n UNION ALL SELECT 9007199254740992 UNION ALL SELECT 5");
    await query.run();
    query.resultTable.sortBy("c0", "asc");
    const sortedNumbers = query.resultTable.shownRows.map(function (item) { return item.data[0]; }).join();
    WindowCheck.expect(sortedNumbers == "5,9007199254740992,9007199254740993", "a result is sorted by all the digits of a number: " + sortedNumbers);

    // FIND AND REPLACE in the editor: ⌘↵ in its field changes every found text, it does not run the query
    showTab(queryTab.key); // (a query of the history opened in a tab of its own)
    const runBefore = query.lastRun;
    query.editor.setValue("SELECT 1 AS one, 1 AS two;");
    query.editor.openFind(1);
    query.editor.findField.inputElement.focus();
    document.execCommand("insertText", false, "1");
    query.editor.replaceField.inputElement.focus();
    document.execCommand("insertText", false, "2");
    const replaceTexts = [query.editor.findField.text, query.editor.replaceField.text].join(" → ");
    WindowCheck.pressKey("Enter", true);
    await WindowCheck.waitAWhile();
    WindowCheck.expect(query.lastRun == runBefore && !query.isRunning && query.editor.getValue() == "SELECT 2 AS one, 2 AS two;", "⌘↵ in the field of replace changes every found text and runs nothing: " + replaceTexts + ", " + query.editor.getValue());
    query.editor.closeFind();

    // SAFE UPDATES: an UPDATE that may change every row stops before it runs, and runs after a yes
    query.editor.setValue("UPDATE products SET stock = stock;");
    await query.run();
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the question before an UPDATE of every row");
    WindowCheck.expect(query.lastRun.everyRow && query.lastRun.results.length == 0, "an UPDATE without a key in its WHERE stops before it runs: " + query.lastRun.error);
    // (it asked once more, and two yeses ran the UPDATE twice)
    WindowCheck.pressKey("Enter", true);
    await WindowCheck.waitAWhile();
    WindowCheck.expect(Dialog.stack.length == 1 && !query.isRunning, "⌘↵ under the question does not ask a second time: " + Dialog.stack.length + " open");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the question closes");
    WindowCheck.expect(query.lblSummary.elem.textContent.startsWith("Error 1175"), "Cancel leaves it not run: " + query.lblSummary.elem.textContent);
    await query.run();
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the question again");
    WindowCheck.expect(WindowCheck.pressDialogButton("Run it"), "the question has a Run it button");
    await WindowCheck.until(function () { return query.lastRun && !query.lastRun.everyRow && !query.isRunning; }, "the UPDATE after the yes");
    const everyRow = query.lastRun.results.length ? query.lastRun.results[0].affectedRows : 0;
    WindowCheck.expect(!query.lastRun.error && everyRow > 1, "after the yes it runs: " + everyRow + " rows");

    // THE SESSION OF THE TAB: a transaction stays open from one run to the next, unseen by other sessions; Roll back
    // takes it back, Commit writes it
    const cityBefore = await WindowCheck.firstValue("SELECT city FROM customers WHERE id = 7");
    const setCityTo = function (city) {
        return "START TRANSACTION;\nUPDATE customers SET city = '" + city + "' WHERE id = 7;";
    };
    query.editor.setValue(setCityTo("Nowhere"));
    await query.run();
    const cityOutside = await WindowCheck.firstValue("SELECT city FROM customers WHERE id = 7");
    WindowCheck.expect(query.inTransaction && query.transactionGroup.visible == 1 && !query.lastRun.notice && cityOutside == cityBefore, "Session: the transaction stays open in the tab and is shown; another session still reads " + cityOutside);
    query.editor.setValue("SELECT city FROM customers WHERE id = 7;");
    await query.run();
    const cityInside = query.lastRun.results.length ? query.lastRun.results[0].rows[0][0] : "";
    WindowCheck.expect(cityInside == "Nowhere" && query.inTransaction, "Session: the next run of the tab sees its change: " + cityInside);
    QueryTab.exportRows(query, "csv");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Commit or roll back first"); }, "the export refused while a transaction is open");
    WindowCheck.pressDialogButton("OK");
    await QueryTab.endTransaction(query, "ROLLBACK");
    const cityRolledBack = await WindowCheck.firstValue("SELECT city FROM customers WHERE id = 7");
    WindowCheck.expect(!query.inTransaction && query.transactionGroup.visible == 0 && cityRolledBack == cityBefore, "Session: Roll back takes it back: " + cityRolledBack);
    query.editor.setValue(setCityTo("Committed"));
    await query.run();
    await QueryTab.endTransaction(query, "COMMIT");
    const cityCommitted = await WindowCheck.firstValue("SELECT city FROM customers WHERE id = 7");
    WindowCheck.expect(!query.inTransaction && cityCommitted == "Committed", "Session: Commit writes it: " + cityCommitted);
    // (the answer of the COMMIT is lost: core/tests/saves.rs cuts a real network at it)
    query.editor.setValue("START TRANSACTION;");
    await query.run();
    const runQueryOfRust = Backend.runQuery;
    Backend.runQuery = async function (...params) {
        const run = await runQueryOfRust(...params);
        return Object.assign(run, { error: "connection closed", notice: "It may be done or not.", answerLost: true });
    };
    const isCommitDone = await QueryTab.endTransaction(query, "COMMIT");
    Backend.runQuery = runQueryOfRust;
    const commitText = App.statusBar.elem.textContent;
    WindowCheck.expect(!isCommitDone && !query.inTransaction && commitText.includes("may be saved or not"), "Session: a COMMIT without an answer is not called lost: " + commitText);
    // COMMIT pressed twice: one is sent, and the second press does not say that it is done
    const sentEnds = [];
    Backend.runQuery = async function (...params) {
        sentEnds.push(params[2]);
        await new Promise(function (resolve) { setTimeout(resolve, 200); });
        const run = await runQueryOfRust(...params);
        return Object.assign(run, { error: "connection closed", notice: "It may be done or not.", answerLost: true });
    };
    query.editor.setValue("START TRANSACTION;");
    const runWithTransaction = runQueryOfRust(App.open.handle, query.database, "START TRANSACTION;", false, query.sessionId);
    QueryTab.setTransaction(query, (await runWithTransaction).inTransaction);
    const bothEnds = await Promise.all([QueryTab.endTransaction(query, "COMMIT"), QueryTab.endTransaction(query, "COMMIT")]);
    Backend.runQuery = runQueryOfRust;
    const twiceText = App.statusBar.elem.textContent;
    WindowCheck.expect(sentEnds.length == 1 && !bothEnds[0] && !bothEnds[1] && twiceText.includes("may be saved or not"), "Session: Commit pressed twice is sent once: " + sentEnds.length + ", " + twiceText);
    // THE TAB CLOSED WHILE ITS COMMIT IS ON ITS WAY: the answer is waited for (a question then, with a Roll back in it, would
    // say that it took back what is saved), and Stop reaches a COMMIT that waits for another session
    const cancelQueryOfRust = Backend.cancelQuery;
    const endingTab = openQueryTab(query.database);
    const runToEnd = await runQueryOfRust(App.open.handle, query.database, "START TRANSACTION;", false, endingTab.view.sessionId);
    QueryTab.setTransaction(endingTab.view, runToEnd.inTransaction);
    sentEnds.length = 0;
    let stopCount = 0;
    let letCommitGo = null;
    Backend.runQuery = async function (...params) {
        sentEnds.push(params[2]);
        await new Promise(function (resolve) { letCommitGo = resolve; });
        return runQueryOfRust(...params);
    };
    Backend.cancelQuery = async function () { stopCount++; return true; };
    QueryTab.endTransaction(endingTab.view, "COMMIT");
    const isClosedAtOnce = askToCloseTab(endingTab.key);
    askToCloseTab(endingTab.key);
    const isStopShown = (App.btnStop.visible == 1);
    endingTab.view.stop();
    letCommitGo();
    await WindowCheck.until(function () { return !App.tabs.includes(endingTab); }, "the tab closes after its COMMIT");
    Backend.runQuery = runQueryOfRust;
    Backend.cancelQuery = cancelQueryOfRust;
    WindowCheck.expect(!isClosedAtOnce && isStopShown && stopCount == 1 && sentEnds.join() == "COMMIT" && Dialog.getTop() == null && App.btnRun.visible == 1, "Session: a tab closed while its COMMIT is on its way waits for it, and Stop reaches it: " + sentEnds.join() + ", " + stopCount);
    // A COMMIT ON ITS WAY IN ONE TAB, A TRANSACTION OPEN IN ANOTHER: the question of the window says what the second one loses
    const openedTab = openQueryTab(query.database);
    const committingTab = openQueryTab(query.database);
    for (const tab of [openedTab, committingTab]) {
        const begun = await runQueryOfRust(App.open.handle, query.database, "START TRANSACTION;", false, tab.view.sessionId);
        QueryTab.setTransaction(tab.view, begun.inTransaction);
    }
    Backend.runQuery = async function (...params) {
        await new Promise(function (resolve) { letCommitGo = resolve; });
        return runQueryOfRust(...params);
    };
    const commitOnItsWay = QueryTab.endTransaction(committingTab.view, "COMMIT");
    const leaving = confirmLeave(getChangedTabs());
    const leaveText = Dialog.getTop().elem.textContent;
    WindowCheck.pressDialogButton("Cancel");
    await leaving;
    letCommitGo();
    await commitOnItsWay;
    WindowCheck.expect(leaveText.includes("Roll back the open transaction?") && leaveText.includes("may be written or not"), "Session: the question of the window names the transaction that is lost beside a COMMIT on its way: " + leaveText);
    // A SCRIPT THAT ENDS THE TRANSACTION ITSELF, its tab closed under it: the question does not roll back what is saved
    openedTab.view.editor.setValue("COMMIT;");
    const scriptRun = openedTab.view.run();
    await WindowCheck.until(function () { return openedTab.view.isRunning; }, "the script that commits");
    const leavingInTransaction = confirmLeave(getChangedTabs());
    const leaveInTransactionText = WindowCheck.dialogText();
    WindowCheck.pressDialogButton("Cancel");
    await leavingInTransaction;
    askToCloseTab(openedTab.key);
    const runningCloseText = WindowCheck.dialogText();
    letCommitGo();
    await scriptRun;
    WindowCheck.pressDialogButton("Stop and close");
    await WindowCheck.until(function () { return !App.tabs.includes(openedTab); }, "the tab of a script that has ended closes");
    WindowCheck.expect(runningCloseText.includes("Stop the running query?") && runningCloseText.includes("the transaction this tab has open is taken back") && Dialog.getTop() == null, "Session: a tab with a script that runs asks before it stops it, and nothing more when the script ended the transaction: " + runningCloseText);
    WindowCheck.expect(leaveInTransactionText.includes("Stop the running query?") && leaveInTransactionText.includes("the transaction it runs in is taken back with it unless the query has ended it"), "Session: the question of the window names the transaction a running query is stopped in, and does not count it as one that is surely open: " + leaveInTransactionText);
    // A SCRIPT THAT OPENED ITS OWN TRANSACTION (the app knows it with its answer only): the tab and the window ask before it
    // is stopped, and the transaction it leaves open is asked about then
    const scriptTab = openQueryTab(query.database);
    scriptTab.view.editor.setValue("START TRANSACTION;");
    const openingRun = scriptTab.view.run();
    await WindowCheck.until(function () { return scriptTab.view.isRunning; }, "the script that opens a transaction");
    const leavingRun = confirmLeave(getChangedTabs());
    const leaveRunText = WindowCheck.dialogText();
    WindowCheck.pressDialogButton("Cancel");
    const isLeftAtOnce = await leavingRun;
    const isScriptClosed = askToCloseTab(scriptTab.key);
    letCommitGo();
    await openingRun;
    Backend.runQuery = runQueryOfRust;
    WindowCheck.pressDialogButton("Stop and close");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Commit the open transaction?"); }, "the question of the transaction the script left open");
    WindowCheck.pressDialogButton("Roll back");
    await WindowCheck.until(function () { return !App.tabs.includes(scriptTab); }, "the tab of the script closes");
    WindowCheck.expect(leaveRunText.includes("Stop the running query?") && !isLeftAtOnce && !isScriptClosed, "Session: a script that runs is not stopped without a question: " + leaveRunText);
    // A SAVE IN DOUBT BESIDE A TRANSACTION: the question of the window says that its changes may be written
    const doubtTab = openLinkedRows("shop", "customers", "id = 7");
    await WindowCheck.until(function () { return Boolean(doubtTab.view.info) && !doubtTab.view.isLoading(); }, "the rows of customers for a Save in doubt");
    TableTab.setCell(doubtTab.view, 0, 1, "In doubt");
    doubtTab.view.isInDoubt = true;
    const askOfTabs = async function () {
        const asked = confirmLeave(getChangedTabs());
        const text = WindowCheck.dialogText();
        WindowCheck.pressDialogButton("Cancel");
        await asked;
        return text;
    };
    QueryTab.setTransaction(committingTab.view, true);
    const doubtBesideText = await askOfTabs();
    QueryTab.setTransaction(committingTab.view, false);
    const doubtAloneText = await askOfTabs();
    doubtTab.view.isInDoubt = false;
    await TableTab.discardChanges(doubtTab.view);
    WindowCheck.expect(doubtBesideText.includes("Roll back the open transaction?") && doubtBesideText.includes("may be written or not") && !doubtBesideText.includes("changed cell") && doubtAloneText.includes("Let the changes go?"), "Save: a lost answer is not called lost changes by the window: " + doubtBesideText + " | " + doubtAloneText);
    closeTab(doubtTab);
    closeTab(committingTab);
    await Backend.runQuery(App.open.handle, "shop", "UPDATE customers SET city = '" + cityBefore.replace(/'/g, "''") + "' WHERE id = 7;");

    // A TAB, THE CONNECTION, THE WINDOW closed with a transaction open: asked first; Cancel keeps it, Roll back ends it
    const closingTab = openQueryTab("shop");
    closingTab.view.editor.setValue(setCityTo("Nowhere"));
    await closingTab.view.run();
    const isOtherConnection = openConnection(App.open.connection);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Roll back the open transaction?"); }, "the question before the connection closes");
    WindowCheck.pressDialogButton("Cancel");
    WindowCheck.expect(!(await isOtherConnection) && closingTab.view.inTransaction, "Session: Cancel keeps the connection and its transaction open");
    const isWindowClosing = onWindowClose();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Roll back the open transaction?"); }, "the question before the window closes");
    WindowCheck.pressDialogButton("Cancel");
    WindowCheck.expect(!(await isWindowClosing), "Session: Cancel keeps the window open");
    // QUIT of the menu (⌘Q on macOS, src-tauri/src/menu.rs): Rust presses it, the page asks as for the close button
    let quitMenu = null;
    const stopQuitAnswer = await window.__TAURI__.event.listen("check-quit-menu", function (event) { quitMenu = event.payload; });
    await window.__TAURI__.event.emit("check-quit");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Roll back the open transaction?"); }, "the question before Quit closes the window");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return quitMenu !== null; }, "the menu of the app read by Rust");
    stopQuitAnswer();
    WindowCheck.expect(quitMenu.hasOwnQuit == quitMenu.isMac, "Session: Quit of the menu asks first, Cancel keeps the window open" + (quitMenu.isMac ? " (the Quit of the app menu is ours, not the one of the system)" : ""));
    WindowCheck.expect(askToCloseTab(closingTab.key) === false, "Session: a tab with a transaction open is not closed at once");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Commit the open transaction?"); }, "the question of the tab");
    WindowCheck.pressDialogButton("Roll back");
    await WindowCheck.until(function () { return !App.tabs.includes(closingTab); }, "the tab closes after Roll back");
    const cityAfterTab = await WindowCheck.firstValue("SELECT city FROM customers WHERE id = 7");
    WindowCheck.expect(cityAfterTab == cityBefore, "Session: the closed tab took its change back: " + cityAfterTab);
    bringTab(queryTab);

    // THE WARNINGS of a statement are shown
    query.editor.setValue("SELECT CAST('7x' AS SIGNED) AS n;");
    await query.run();
    const warningText = query.lblError.visible ? query.lblError.elem.textContent : "";
    WindowCheck.expect(warningText.startsWith("1 warning:") && warningText.includes("Warning 1292"), "the warnings of a statement are shown: " + warningText.replace(/\s+/g, " "));

    // A LOST SESSION: the server ends the connection of the tab; the next run goes on in a new one and says what is gone
    query.editor.setValue("SET @kept = 1;\nSELECT CONNECTION_ID() AS id;");
    await query.run();
    await Backend.runQuery(App.open.handle, "shop", "KILL " + query.lastRun.results[1].rows[0][0] + ";");
    query.editor.setValue("SELECT @kept AS kept;");
    await query.run();
    const noteText = query.lblError.visible ? query.lblError.elem.textContent : "";
    const isVariableGone = !query.lastRun.error && query.lastRun.results[0].rows[0][0] === null;
    WindowCheck.expect(isVariableGone && Boolean(query.resultTable) && noteText.startsWith("New session"), "Session: a lost one is opened again, and the run says it: " + (query.lastRun.error || noteText));
    await query.run();
    WindowCheck.expect(query.lblError.visible == 0, "Session: it is said once");

    // THE STRUCTURE: a table of the check made, a column added and changed, an index, the table dropped by its name.
    // Each dialog shows the statement Rust wrote before it runs.
    const schemaTable = "check_schema";
    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE IF EXISTS " + schemaTable + ";");
    await WindowCheck.changeSchema(function () { SchemaDialog.createTable("shop"); }, [[0, schemaTable]], "CREATE TABLE `shop`.`" + schemaTable + "`", "Make");
    await WindowCheck.until(function () {
        const tab = findTableTab("shop", schemaTable);
        return Boolean(tab && tab.view.structure && tab.view.mode == "structure");
    }, "the structure of the new table");
    const schemaView = findTableTab("shop", schemaTable).view;
    await WindowCheck.until(function () { return (App.tablesOf.get("shop") || []).some(function (item) { return item.name == schemaTable; }); }, "the new table in the tree");
    WindowCheck.expect(schemaView.structure.columns.length == 1 && schemaView.structure.columns[0].name == "id" && schemaView.btnChange.visible == 1, "New table: made with its id, its tab shows its structure");

    await WindowCheck.changeSchema(function () { TableTab.onSchemaMenuClick(schemaView, "addColumn"); }, [[0, "title"], [1, "varchar(40)"]], "ADD COLUMN `title` varchar(40) NULL DEFAULT NULL", "Add");
    await WindowCheck.until(function () { return schemaView.structure.columns.length == 2 && !schemaView.isLoading(); }, "the new column");
    WindowCheck.expect(schemaView.structure.columns[1].name == "title", "Add a column: " + schemaView.structure.columns.map(function (column) { return column.name; }).join(", "));

    await WindowCheck.changeSchema(function () { SchemaDialog.openColumn(schemaView.structure, schemaView.structure.columns[1]); }, [[1, "varchar(80)"]], "CHANGE COLUMN `title` `title` varchar(80)", "Change");
    await WindowCheck.until(function () { return schemaView.structure.columns[1].typeName == "varchar(80)"; }, "the changed column");
    WindowCheck.expect(true, "Change a column: title is varchar(80)");

    // THE LIST OF TYPES beside the field of a type: a chosen one has its length selected, to be written over
    SchemaDialog.openColumn(schemaView.structure, schemaView.structure.columns[1]);
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the dialog of the column");
    Dialog.getTop().elem.querySelector("[aria-label='Common types']").click();
    const mysqlTypes = WindowCheck.menuTexts();
    const varcharItem = WindowCheck.menuItem("varchar(255)");
    if (varcharItem) varcharItem.click();
    const typeInput = document.activeElement;
    const typeSelected = typeInput.value.slice(typeInput.selectionStart, typeInput.selectionEnd);
    document.execCommand("insertText", false, "60");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("CHANGE COLUMN `title` `title` varchar(60)"); }, "the statement of the type chosen, its length written over");
    WindowCheck.expect(mysqlTypes.includes("decimal(12,2)") && typeSelected == "255", "the list of types: varchar(255) chosen, its 255 selected and written over (" + mysqlTypes.length + " types)");
    const alterWord = Array.from(Dialog.getTop().elem.querySelectorAll("span")).find(function (span) { return span.textContent == "ALTER"; });
    WindowCheck.expect(Boolean(alterWord) && alterWord.style.color != "", "the statement is in the colors of SQL: ALTER in " + (alterWord ? alterWord.style.color : "no color"));
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the dialog closes");

    SchemaDialog.openColumn(schemaView.structure, schemaView.structure.columns[1]);
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the dialog of the column again");
    WindowCheck.typeInDialog(1, "varchar(80); DROP TABLE customers");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("is not a type this editor writes"); }, "the type is refused");
    WindowCheck.pressDialogButton("Change");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    const customersLeft = await WindowCheck.firstValue("SELECT COUNT(*) FROM customers");
    WindowCheck.expect(Dialog.getTop() != null && customersLeft == String(WindowCheck.CUSTOMER_COUNT), "a type with more in it is refused before it runs: the dialog stays, customers has " + customersLeft + " rows");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the dialog closes");

    // an edit whose statement is not shown yet does not run: the first press shows it, the second one runs it
    SchemaDialog.openColumn(schemaView.structure, schemaView.structure.columns[1]);
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the dialog of the column, a third time");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    WindowCheck.typeInDialog(1, "varchar(20)");
    WindowCheck.pressDialogButton("Change");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("The statement is new") && WindowCheck.dialogText().includes("varchar(20)"); }, "the new statement shown before it runs");
    const typeBeforeSecondPress = await WindowCheck.firstValue("SELECT COLUMN_TYPE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = 'shop' AND TABLE_NAME = '" + schemaTable + "' AND COLUMN_NAME = 'title'");
    WindowCheck.pressDialogButton("Change");
    await WindowCheck.until(function () { return Dialog.getTop() == null && schemaView.structure.columns[1].typeName == "varchar(20)"; }, "the change runs at the second press");
    WindowCheck.expect(typeBeforeSecondPress == "varchar(80)", "a change runs only under the statement it shows: " + typeBeforeSecondPress + " until the second press, then varchar(20)");

    // A COMMENT AND A DEFAULT WITH LINES: a new name of the column changes nothing else (an <input> drops the line breaks
    // of its value). MariaDB locks a column with such a default.
    await Backend.runQuery(App.open.handle, "shop", "ALTER TABLE " + schemaTable + " ADD COLUMN note VARCHAR(40) COMMENT 'one\\r\\ntwo', ADD COLUMN intro VARCHAR(40) DEFAULT 'a\\nb'", true);
    const linesOf = function (name) {
        return WindowCheck.firstValue("SELECT HEX(CONCAT_WS('|', COLUMN_TYPE, COLUMN_DEFAULT, COLUMN_COMMENT)) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = 'shop' AND TABLE_NAME = '" + schemaTable + "' AND COLUMN_NAME = '" + name + "'");
    };
    const linesStructure = await Backend.tableStructure(App.open.handle, "shop", schemaTable);
    const linesColumns = linesStructure.columns.filter(function (column) { return column.definition && (column.name == "note" || column.name == "intro"); });
    for (const column of linesColumns) {
        const newName = column.name + "_new";
        const before = await linesOf(column.name);
        await WindowCheck.changeSchema(function () { SchemaDialog.openColumn(linesStructure, column); }, [[0, newName]], "CHANGE COLUMN `" + column.name + "` `" + newName + "`", "Change");
        const after = await linesOf(newName);
        WindowCheck.expect(Boolean(before) && after == before, "Change a column: the line breaks of its comment and its default stay: " + before + " / " + after);
    }
    WindowCheck.expect(linesColumns.some(function (column) { return column.name == "note"; }), "Change a column: one whose comment has lines can be changed");
    await WindowCheck.until(function () { return schemaView.structure.columns.some(function (column) { return column.name == "note_new"; }) && !schemaView.isLoading(); }, "the structure with the new names");

    await WindowCheck.changeSchema(function () { TableTab.onSchemaMenuClick(schemaView, "addIndex"); }, [[0, "title"]], "ADD INDEX (`title`)", "Add");
    await WindowCheck.until(function () { return schemaView.structure.indexes.length == 2; }, "the new index");
    WindowCheck.expect(schemaView.structureEditor.getValue().includes("KEY `title` (`title`)"), "Add an index: the CREATE statement has it");

    SchemaDialog.dropTable("shop", schemaTable);
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the question before the table is dropped");
    WindowCheck.pressDialogButton("Drop the table");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    WindowCheck.expect(Dialog.getTop() != null && findTableTab("shop", schemaTable) != null, "Drop the table: nothing happens before its name is written");
    WindowCheck.typeInDialog(0, schemaTable);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("DROP TABLE `shop`.`" + schemaTable + "`"); }, "the statement of the drop");
    WindowCheck.pressDialogButton("Drop the table");
    await WindowCheck.until(function () { return findTableTab("shop", schemaTable) == null && !(App.tablesOf.get("shop") || []).some(function (item) { return item.name == schemaTable; }); }, "the table goes");
    WindowCheck.expect(true, "Drop the table: its tab closes, the tree has it no more");
    await WindowCheck.checkTextIsKept();
    await WindowCheck.checkDatabases();
    await WindowCheck.checkDatabaseExport();

    // IMPORT: the export of the rows of İzmir comes back into a table of the check, the same; a second import of the
    // same rows meets their keys and writes nothing. WHY ImportDialog.open and not the button: the open dialog of the
    // system waits for a person
    const csvPath = WindowCheck.exportPath("izmir.csv");
    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE IF EXISTS check_import; CREATE TABLE check_import LIKE customers;");
    const importView = await WindowCheck.openTable("check_import");
    const csvPreview = await Backend.previewCsv(csvPath, "", true);
    WindowCheck.expect(csvPreview.delimiter == "," && csvPreview.header[0] == "id" && csvPreview.rows.length == 10, "Import: the preview finds the comma, the names and the first 10 rows");
    // a name of the file goes into the column written the same, else into the only one in other capitals (a table of
    // PostgreSQL may have "sku" and "SKU": "Sku" goes into neither)
    const mapState = { hasHeader: true, preview: { header: ["SKU", "Sku", "NAME"] }, view: { info: { columns: [{ name: "sku" }, { name: "SKU" }, { name: "name" }] } } };
    const mapped = [0, 1, 2].map(function (index) { return ImportDialog.findColumn(mapState, index); });
    WindowCheck.expect(mapped.join(",") == ["SKU", SKIP_COLUMN, "name"].join(","), "Import: a name of the file finds the column written the same, and no column of two in other capitals: " + mapped.join(","));
    const importAll = async function () {
        ImportDialog.open(importView, csvPath, csvPreview);
        await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Import rows into check_import"); }, "the dialog of the import");
        WindowCheck.pressDialogButton("Import");
    };
    await importAll();
    await WindowCheck.until(function () { return Dialog.getTop() == null && importView.total == WindowCheck.IZMIR_COUNT && !importView.isLoading(); }, "the imported rows");
    const sameRows = await WindowCheck.firstValue("SELECT COUNT(*) FROM check_import i JOIN customers c ON c.id = i.id AND c.name = i.name AND c.email <=> i.email AND c.balance = i.balance AND c.external_id <=> i.external_id AND c.preferences <=> i.preferences AND c.avatar <=> i.avatar");
    WindowCheck.expect(sameRows == String(WindowCheck.IZMIR_COUNT), "Import: the " + importView.total + " rows of the export come back, every value the same: " + sameRows);
    await importAll();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Nothing is imported."); }, "the error of the second import");
    const afterTwice = await WindowCheck.firstValue("SELECT COUNT(*) FROM check_import");
    WindowCheck.expect(afterTwice == String(WindowCheck.IZMIR_COUNT) && WindowCheck.dialogText().includes("Error 1062"), "Import: rows whose keys are there already write nothing, and the dialog says why: " + afterTwice);
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the dialog closes");
    // A FILE THE DELIMITER FOUND IN IT CAN NOT READ: the dialog opens all the same, says why and imports nothing; with
    // the delimiter chosen in it the rows are shown and the error goes
    const chooseCsvFile = Backend.chooseCsvFile;
    const previewCsv = Backend.previewCsv;
    Backend.chooseCsvFile = function () { return Promise.resolve(csvPath); };
    Backend.previewCsv = function (path, delimiter, hasHeader) {
        if (delimiter == "") return Promise.reject("Line 2: a value in quotes goes on after its closing quote.");
        return previewCsv(path, delimiter, hasHeader);
    };
    const createContent = ImportDialog.createContent;
    let unreadState = null;
    ImportDialog.createContent = function (state) {
        unreadState = state;
        createContent(state);
    };
    ImportDialog.start(importView);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Import rows into check_import"); }, "the dialog of a file that could not be read");
    const unreadText = WindowCheck.dialogText();
    WindowCheck.pressDialogButton("Import");
    await WindowCheck.until(function () { return Dialog.getTop() != null && !Dialog.getTop().isBusy(); }, "the refused import");
    const isRefused = WindowCheck.dialogText().includes("Line 2:");
    unreadState.delimiter = ",";
    ImportDialog.readAgain(unreadState);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("preferences"); }, "the rows read with the delimiter chosen");
    const isReadText = WindowCheck.dialogText();
    WindowCheck.expect(unreadText.includes("Line 2:") && isRefused && !isReadText.includes("Line 2:"), "Import: a file the found delimiter can not read opens its dialog, and the delimiter is chosen there: " + [unreadText.includes("Line 2:"), isRefused, !isReadText.includes("Line 2:")].join());
    Backend.chooseCsvFile = chooseCsvFile;
    Backend.previewCsv = previewCsv;
    ImportDialog.createContent = createContent;
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the dialog of the import closes");
    closeTab(findTableTab("shop", "check_import"));
    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE check_import;");

    // A FILE WHOSE COLUMNS MOVED after its preview (saved again in a spreadsheet): nothing is written into the columns
    // chosen before, the dialog shows the file as it is now, and the next Import takes it
    const movedPath = WindowCheck.exportPath("moved.csv");
    const writeMoved = function (columns) { return Backend.exportQuery(App.open.handle, "shop", "SELECT " + columns + " FROM customers WHERE id < 4 ORDER BY id", "csv", movedPath); };
    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE IF EXISTS check_moved; CREATE TABLE check_moved (id INT PRIMARY KEY, name VARCHAR(80), city VARCHAR(80));");
    await writeMoved("id, name, city");
    const movedView = await WindowCheck.openTable("check_moved");
    ImportDialog.open(movedView, movedPath, await Backend.previewCsv(movedPath, "", true));
    await writeMoved("id, city, name");
    WindowCheck.pressDialogButton("Import");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("changed after its first rows") && !Dialog.getTop().isBusy(); }, "the import of a file that changed after its preview");
    const writtenByMoved = await WindowCheck.firstValue("SELECT COUNT(*) FROM check_moved");
    WindowCheck.pressDialogButton("Import");
    await WindowCheck.until(function () { return Dialog.getTop() == null && movedView.total == 3 && !movedView.isLoading(); }, "the import after the file was shown again");
    const rightMoved = await WindowCheck.firstValue("SELECT COUNT(*) FROM check_moved m JOIN customers c ON c.id = m.id AND c.name = m.name AND c.city = m.city");
    WindowCheck.expect(writtenByMoved == "0" && rightMoved == "3", "Import: a file whose columns moved after the preview writes nothing, then each value into its own column: " + writtenByMoved + ", " + rightMoved);
    closeTab(findTableTab("shop", "check_moved"));
    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE check_moved;");

    // FOREIGN KEYS: a row of orders opens its customer in a tab of its own (the condition Rust wrote), the customer
    // the orders that point at it; the structure lists the keys. A delete that cascades asks first: Cancel writes
    // nothing, Save deletes the rows that point at it too.
    const ordersView = await WindowCheck.openTable("orders");
    const linkItemsOf = function (view) {
        view.menuCell = { rowIndex: 0, columnIndex: 0 };
        return TableTab.makeMenuItems(view, 0, 0).filter(function (item) { return Boolean(item.key) && item.key.startsWith("link"); });
    };
    const customerId = WindowCheck.cellText(ordersView, 0, "customer_id");
    const orderLinks = linkItemsOf(ordersView);
    WindowCheck.expect(orderLinks.length == 2 && orderLinks[0].text == "Open customers where id = " + customerId, "Links: the menu of a row of orders: " + orderLinks.map(function (item) { return item.text; }).join(" | "));
    const linkedTab = async function (view, key, table) {
        TableTab.onMenuClick(view, key);
        await WindowCheck.until(function () {
            const tab = App.activeTab;
            return Boolean(tab && tab.isLink && tab.view.table == table && tab.view.info && !tab.view.isLoading());
        }, "the linked rows of " + table);
        return App.activeTab.view;
    };
    const customerView = await linkedTab(ordersView, "link0", "customers");
    WindowCheck.expect(customerView.total == 1 && WindowCheck.cellText(customerView, 0, "id") == customerId && customerView.txtWhere.value == "`id` = '" + customerId + "'", "Links: the customer opens in a tab of its own: " + customerView.txtWhere.value);
    const customerLinks = linkItemsOf(customerView);
    const linkedOrders = await linkedTab(customerView, "link0", "orders");
    const orderCount = await WindowCheck.firstValue("SELECT COUNT(*) FROM orders WHERE customer_id = " + customerId);
    WindowCheck.expect(customerLinks.length == 1 && String(linkedOrders.total) == orderCount, "Links: the orders that point at the customer: " + linkedOrders.total + " of " + orderCount);
    App.tabs.filter(function (tab) { return tab.isLink; }).forEach(closeTab);
    bringTab(findTableTab("shop", "orders"));

    // THE LIST OF A FOREIGN KEY (SelectBox with onSearch): the first customers at once, their name under their key; a
    // name typed finds its customers on the server (search_filter, no COUNT); a row chosen is kept
    const customerColumn = ordersView.info.columns.findIndex(function (column) { return column.name == "customer_id"; });
    const idToChoose = (customerId == "7") ? "8" : "7";
    const nameToFind = await WindowCheck.firstValue("SELECT name FROM customers WHERE id = " + idToChoose);
    TableTab.startEdit(ordersView, 0, customerColumn);
    const linkField = ordersView.editor ? ordersView.editor.field : null;
    await WindowCheck.until(function () { return Boolean(linkField) && linkField.options.length > 1; }, "the first rows of the list of a foreign key");
    const firstCount = linkField.options.length;
    const nameOfCustomer = await WindowCheck.firstValue("SELECT name FROM customers WHERE id = " + customerId);
    await WindowCheck.until(function () { return linkField.fieldView && linkField.fieldView.elem.textContent == customerId + nameOfCustomer; }, "the key and the name of the customer in the field");
    const labelColumn = ordersView.editor.search.labelColumn;
    linkField.searchInput.text = nameToFind;
    linkField.searchInput.inputElement.dispatchEvent(new Event("input", { bubbles: true }));
    await WindowCheck.until(function () {
        return linkField.options.length > 0 && linkField.options.every(function (option) { return option.description == nameToFind; });
    }, "the customers of a name typed in the list");
    const hasOther = linkField.options.some(function (option) { return option.value == idToChoose; });
    linkField.setValue(idToChoose);
    linkField.close();
    await WindowCheck.until(function () { return ordersView.editor == null; }, "the list of a foreign key closes after a choice");
    const chosenCustomer = TableTab.getCellValue(ordersView, 0, customerColumn);
    TableTab.discardChanges(ordersView);
    WindowCheck.expect(firstCount >= 50 && labelColumn == "name" && hasOther && chosenCustomer == idToChoose, "the list of a foreign key: the first " + firstCount + " customers by their " + labelColumn + ", \"" + nameToFind + "\" found on the server, " + chosenCustomer + " chosen");
    // a name typed before the first rows came is looked for in the names too
    TableTab.startEdit(ordersView, 0, customerColumn);
    const quickField = ordersView.editor.field;
    quickField.searchInput.text = nameToFind;
    quickField.searchInput.inputElement.dispatchEvent(new Event("input", { bubbles: true }));
    const isEarly = !ordersView.editor.search.labelColumn;
    await WindowCheck.until(function () {
        return quickField.options.length > 0 && quickField.options.every(function (option) { return option.description == nameToFind; });
    }, "the customers of a name typed at once");
    quickField.close();
    await WindowCheck.until(function () { return ordersView.editor == null; }, "the list closes without a choice");
    WindowCheck.expect(isEarly, "the list of a foreign key: a name typed before its first rows finds its customers");
    ordersView.showStructure();
    await WindowCheck.until(function () { return Boolean(ordersView.structure) && !ordersView.isLoading(); }, "the structure of orders");
    WindowCheck.expect(ordersView.links.length == 2 && ordersView.linksTable.visible == 1 && ordersView.lblStructure.elem.textContent.includes("2 foreign keys"), "Links: the structure of orders lists its key and the one that points at it");
    closeTab(findTableTab("shop", "orders"));

    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE IF EXISTS check_child, check_parent; CREATE TABLE check_parent (id INT PRIMARY KEY); CREATE TABLE check_child (id INT PRIMARY KEY, parent_id INT, CONSTRAINT check_child_parent FOREIGN KEY (parent_id) REFERENCES check_parent (id) ON DELETE CASCADE); INSERT INTO check_parent VALUES (1), (2); INSERT INTO check_child VALUES (10, 1), (11, 1), (20, 2);");
    const parentView = await WindowCheck.openTable("check_parent");
    const deleteFirst = async function (button) {
        TableTab.toggleDelete(parentView, 0);
        TableTab.saveChanges(parentView);
        await WindowCheck.until(function () { return WindowCheck.dialogText().includes("ON DELETE CASCADE"); }, "the question of the cascade");
        const text = WindowCheck.dialogText();
        WindowCheck.pressDialogButton(button);
        await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the question closes");
        return text;
    };
    const question = await deleteFirst("Cancel");
    const childrenKept = await WindowCheck.firstValue("SELECT COUNT(*) FROM check_child");
    WindowCheck.expect(question.includes("The rows of check_child that point at the deleted rows are deleted too") && childrenKept == "3" && parentView.deleted.size == 1, "Cascade: a delete asks first, and Cancel writes nothing: " + childrenKept + " rows of check_child");
    TableTab.discardChanges(parentView);
    await deleteFirst("Save");
    await WindowCheck.until(function () { return parentView.total == 1 && !parentView.isLoading(); }, "the saved delete");
    const childrenLeft = await WindowCheck.firstValue("SELECT COUNT(*) FROM check_child");
    WindowCheck.expect(childrenLeft == "1", "Cascade: Save deletes the row and the rows that point at it: " + childrenLeft + " row of check_child left");
    closeTab(findTableTab("shop", "check_parent"));
    await Backend.runQuery(App.open.handle, "shop", "DROP TABLE check_child, check_parent;");

    // THE TABS COME BACK when the connection opens again: a table with its condition, an SQL tab with its text, the
    // tab that was shown; an SQL tab that may hold a password is not written, and the close says so
    const mainConnection = App.open.connection;
    closeAllTabs();
    const keptTable = await WindowCheck.openTable("customers");
    await WindowCheck.reload(keptTable, function () { return TableTab.applyFilter(keptTable, "city = 'İzmir'"); });
    const keptWidth = WindowCheck.dragTitleEdge(keptTable, "city", 60);
    openQueryTab("shop").view.editor.setValue("SELECT COUNT(*) FROM orders;");
    openQueryTab("shop").view.editor.setValue("CREATE USER 'check' IDENTIFIED BY 'not kept';");
    bringTab(App.tabs[1]);
    const writtenTabs = App.tabs.slice(0, 2);
    const notKeptTitle = App.tabs[2].title;
    const answerNotKept = async function (button) {
        await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Close without the text of " + notKeptTitle + "?"); }, "the question of the text not kept");
        const text = WindowCheck.dialogText();
        WindowCheck.pressDialogButton(button);
        await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the question of the text not kept closes");
        return text;
    };
    const windowLeft = onWindowClose();
    const notKeptQuestion = await answerNotKept("Cancel");
    const isWindowKept = !(await windowLeft);
    const connectionLeft = closeConnection();
    await answerNotKept("Cancel");
    const isConnectionKept = !(await connectionLeft) && App.tabs.length == 3 && App.tabs[2].view.editor.getValue().includes("not kept");
    WindowCheck.expect(isWindowKept && isConnectionKept && notKeptQuestion.includes("never written to a file"), "Tabs: a text that may hold a password is not kept: the close of the window and of the connection say it, and Cancel keeps it: " + notKeptQuestion);
    const isClosing = closeConnection();
    await answerNotKept("Close the connection");
    await isClosing;
    WindowCheck.expect(App.tabs.length == 0, "Tabs: they close with the connection");
    await openConnection(mainConnection);
    await WindowCheck.until(function () { return App.tabs.length == 2 && Boolean(App.tabs[0].view.info) && !App.tabs[0].view.isLoading(); }, "the tabs come back");
    const tabsBack = App.tabs;
    const isTableBack = tabsBack[0].view.table == "customers" && tabsBack[0].view.filter == "city = 'İzmir'" && tabsBack[0].view.total == WindowCheck.IZMIR_COUNT;
    const isQueryBack = tabsBack[1].kind == "query" && tabsBack[1].view.editor.getValue() == "SELECT COUNT(*) FROM orders;";
    WindowCheck.expect(isTableBack && isQueryBack && App.activeTab == tabsBack[1], "Tabs: customers with its condition (" + tabsBack[0].view.total + " rows) and the SQL tab come back, the shown one shown; the one with a password is not kept");
    const idsWritten = writtenTabs.map(function (tab) { return tab.savedId; });
    const idsBack = tabsBack.map(function (tab) { return tab.savedId; });
    WindowCheck.expect(idsWritten.every(Boolean) && idsBack.join() == idsWritten.join(), "Tabs: each comes back with the id it was written with (another window tells its tabs apart by it): " + idsBack.join(", "));
    // WHY the column, not the title: the table tab is not the shown one (a hidden title is 0 px wide)
    const cityBack = tabsBack[0].view.dataTable.columns.find(function (column) { return column.key == "city"; });
    WindowCheck.expect(cityBack.width == keptWidth, "Tabs: the width a drag gave to city comes back with the tab (" + cityBack.width + " px)");
    // a write of the tabs that fails (a full disk) keeps the window open when the person says no, and keeps its mark
    const realSaveTabs = Backend.saveTabs;
    Backend.saveTabs = function () { return Promise.reject("No space left on device (os error 28)"); };
    tabsBack[1].view.editor.setValue("SELECT 'not written';");
    rememberTabs();
    const closingWithError = onWindowClose();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Close without the last change of the tabs?"); }, "the question of the tabs not written");
    const lostQuestion = WindowCheck.dialogText();
    WindowCheck.pressDialogButton("Cancel");
    const isKeptOpen = !(await closingWithError);
    Backend.saveTabs = realSaveTabs;
    WindowCheck.expect(isKeptOpen && App.hasTabsToWrite && lostQuestion.includes("os error 28"), "Tabs: a write that fails asks before the window closes, and a no keeps it open with the text: " + isKeptOpen);
    // the last change of a text is written before the window closes, not 0.8 s later
    tabsBack[1].view.editor.setValue("SELECT 'the last change';");
    rememberTabs();
    const isLeaving = await onWindowClose();
    const lastTabs = await Backend.loadTabs(mainConnection.id);
    WindowCheck.expect(isLeaving && lastTabs.tabs[1].sql == "SELECT 'the last change';", "Tabs: the last change is written before the window closes: " + lastTabs.tabs[1].sql);
    closeAllTabs();

    // AN SSH TUNNEL: the SSH server of the check (check.rs) reaches the test MySQL; the host of the database is then
    // 127.0.0.1 as the SSH server sees it
    const sshServer = { host: "127.0.0.1", port: CHECK.ssh.port, user: CHECK.ssh.user, keyFile: "" };
    const viaSsh = Object.assign({}, settings, { ssh: sshServer });
    const unknown = await WindowCheck.errorOf(Backend.testConnection(viaSsh, "", CHECK.ssh.password, "", null));
    WindowCheck.expect(unknown.startsWith(UNKNOWN_HOST_KEY + " SHA256:"), "SSH: a server met for the first time shows its key to the person: " + unknown.slice(0, 40));
    const fingerprint = unknown.split(" ")[1];
    const overSsh = await Backend.testConnection(viaSsh, "", CHECK.ssh.password, "", fingerprint).catch(String);
    WindowCheck.expect(/^\d+\.\d+/.test(overSsh), "SSH: the trusted key is kept, the tunnel reaches MySQL: " + overSsh);
    const wrongSecret = await WindowCheck.errorOf(Backend.testConnection(viaSsh, "", "wrong", "", null));
    WindowCheck.expect(wrongSecret.includes("did not accept the user"), "SSH: a wrong password is refused (the key is known now): " + wrongSecret);
    const withKeyFile = Object.assign({}, settings, { ssh: Object.assign({}, sshServer, { keyFile: CHECK.ssh.keyFile }) });
    const overKey = await Backend.testConnection(withKeyFile, "", "", "", null).catch(String);
    WindowCheck.expect(/^\d+\.\d+/.test(overKey), "SSH: a key file logs in too: " + overKey);

    // THE SSH AGENT (macOS, Linux): the agent of the check (check.rs) holds the key of the user, and SSH_AUTH_SOCK of the
    // app points to it. No SSH secret is sent, asked or kept.
    if (CHECK.ssh.hasAgent) {
        const withAgent = Object.assign({}, settings, { ssh: Object.assign({}, sshServer, { useAgent: true }) });
        const overAgent = await Backend.testConnection(withAgent, "", "", "", null).catch(String);
        WindowCheck.expect(/^\d+\.\d+/.test(overAgent), "SSH agent: its key logs in: " + overAgent);
        const agentSaved = await Backend.saveConnection(Object.assign({ id: "", name: "over the agent", keepPassword: false }, withAgent), null, null);
        WindowCheck.expect(agentSaved.ssh.useAgent === true && agentSaved.ssh.keyFile === "", "SSH agent: the connection is saved with it");
        // WHY a stand-in: the question is a dialog that waits for a person; it must not come for the SSH secret
        const realAskSecrets = ConnectionDialog.askSecrets;
        let askedSecrets = 0;
        ConnectionDialog.askSecrets = function () { askedSecrets++; return Promise.resolve(null); };
        App.passwords.set(agentSaved.id, "");
        await onConnectionSaved(agentSaved);
        await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == agentSaved.id) || askedSecrets > 0; }, "the connection over the SSH agent opens");
        ConnectionDialog.askSecrets = realAskSecrets;
        const agentView = await WindowCheck.openTable("customers");
        WindowCheck.expect(askedSecrets == 0 && agentView.total == WindowCheck.CUSTOMER_COUNT, "SSH agent: the connection opens without a question of an SSH secret, its rows come: " + agentView.total);
    }

    const sshSaved = await Backend.saveConnection(Object.assign({ id: "", name: "over ssh", keepPassword: false }, viaSsh), null, null);
    WindowCheck.expect(Boolean(sshSaved.ssh) && sshSaved.ssh.port == CHECK.ssh.port, "SSH: a connection is saved with its SSH server");
    // WHY in memory: the question of the secrets is a dialog that waits for a person
    App.passwords.set(sshSaved.id, "");
    App.sshSecrets.set(sshSaved.id, CHECK.ssh.password);
    await onConnectionSaved(sshSaved);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sshSaved.id); }, "the connection over SSH opens");
    WindowCheck.expect(Boolean(App.open) && App.open.connection.id == sshSaved.id && App.statusBar.elem.textContent.includes("through 127.0.0.1"), "SSH: the connection opens through the tunnel (the status bar says so)");
    const sshView = await WindowCheck.openTable("customers");
    WindowCheck.expect(sshView.total == WindowCheck.CUSTOMER_COUNT, "SSH: the rows come through the tunnel: " + sshView.total);

    // TWO CONNECTIONS CHOSEN ONE AFTER THE OTHER: the first opens slowly, the second is open before it; the late answer
    // of the first does not take its place (the tabs would send their statements to that server), and is closed
    const slowId = saved.id;
    const realOpen = Backend.openConnection;
    let lateHandle = null;
    let isSlowAsked = false;
    Backend.openConnection = function (id, password, sshSecret, acceptedHostKey) {
        const opened = realOpen(id, password, sshSecret, acceptedHostKey);
        if (id != slowId) return opened;
        isSlowAsked = true;
        return opened.then(function (answer) {
            return new Promise(function (resolve) {
                setTimeout(function () { lateHandle = answer.handle; resolve(answer); }, WindowCheck.LATE_OPEN_MS);
            });
        });
    };
    App.selConnection.setValue(slowId);
    await WindowCheck.until(function () { return isSlowAsked; }, "the slow connection is asked to Rust (the one over SSH stays open)");
    App.selConnection.setValue(sshSaved.id);
    await WindowCheck.until(function () { return lateHandle != null; }, "the late answer of the slow connection");
    Backend.openConnection = realOpen;
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sshSaved.id); }, "the second connection stays open");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    const lateError = await WindowCheck.errorOf(Backend.treeChildren(lateHandle, []));
    WindowCheck.expect(Boolean(App.open) && App.open.connection.id == sshSaved.id && App.selConnection.value == sshSaved.id && lateError.startsWith("The connection is closed"), "two connections chosen one after the other: the second stays open, the late one is closed in Rust: " + lateError);

    // SQLITE: a new file made by the app, a connection to it saved and opened with no question of a password, a table
    // made by a query, its rows in the grid, a cell saved; a table with no primary key is changed by its rowid
    const created = await WindowCheck.errorOf(Backend.newSqliteFile(CHECK.sqliteFile));
    WindowCheck.expect(created == "", "SQLite: a new file is made" + (created ? ": " + created : ""));
    const madeAgain = await WindowCheck.errorOf(Backend.newSqliteFile(CHECK.sqliteFile));
    WindowCheck.expect(madeAgain != "", "SQLite: a file that is there is not made again: " + madeAgain);
    const fileSettings = { kind: "sqlite", file: CHECK.sqliteFile, database: "", useTls: false, ssh: null };
    const sqliteVersion = await Backend.testConnection(fileSettings, "", null, "").catch(function (error) { return "ERROR " + error; });
    WindowCheck.expect(/^3\.\d+/.test(sqliteVersion), "SQLite: Test answers with the version of SQLite: " + sqliteVersion);
    const missingFile = await WindowCheck.errorOf(Backend.testConnection(Object.assign({}, fileSettings, { file: CHECK.sqliteFile + "-missing" }), "", null, ""));
    WindowCheck.expect(missingFile != "", "SQLite: a file that is not there is an error, not a new file: " + missingFile.slice(0, 80));
    const fileSaved = await Backend.saveConnection(Object.assign({ id: "", name: "check file", keepPassword: false }, fileSettings), null, null);
    WindowCheck.expect(fileSaved.kind == "sqlite" && fileSaved.file == CHECK.sqliteFile && !fileSaved.ssh, "SQLite: the connection is saved with its file");
    // WHY a stand-in: the question is a dialog that waits for a person; it must not come for a file
    const realAsk = ConnectionDialog.askSecrets;
    let askedForFile = 0;
    ConnectionDialog.askSecrets = function () { askedForFile++; return Promise.resolve(null); };
    await onConnectionSaved(fileSaved);
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id) || askedForFile > 0; }, "the SQLite file opens");
    ConnectionDialog.askSecrets = realAsk;
    await WindowCheck.until(function () { return App.tablesOf.has("main"); }, "main, empty, in the tree");
    WindowCheck.expect(askedForFile == 0 && App.statusBar.elem.textContent.includes("SQLite 3."), "SQLite: it opens without a question of a password, the status bar says SQLite: " + App.statusBar.elem.textContent);
    const madeTables = await Backend.runQuery(App.open.handle, "main",
        "CREATE TABLE fruits (id INTEGER PRIMARY KEY, name TEXT NOT NULL, price REAL, picked DATE);" +
        " INSERT INTO fruits (name, price, picked) VALUES ('Apple', 1.5, ' 2026-12-11 '), ('Pear', 2.25, NULL), ('Fig', 0.1, NULL);" +
        " CREATE TABLE notes (body TEXT); INSERT INTO notes VALUES ('first'), ('second');");
    const madeError = madeTables.results.find(function (result) { return result.error; });
    WindowCheck.expect(!madeError, "SQLite: a query of four statements makes two tables" + (madeError ? ": " + madeError.error : ""));
    refreshAll();
    await WindowCheck.until(function () { return (App.tablesOf.get("main") || []).length == 2; }, "the tables of main in the tree");
    const fileTables = (App.tablesOf.get("main") || []).map(function (item) { return item.name; }).join(", ");
    WindowCheck.expect(fileTables == "fruits, notes", "SQLite: after Refresh the open database main shows its new tables: " + fileTables);
    const openFileTable = async function (table) {
        const tab = openTableTab("main", table);
        await WindowCheck.until(function () { return Boolean(tab.view.info) || tab.view.lblError.visible == 1; }, "the rows of " + table);
        return tab.view;
    };
    const fruits = await openFileTable("fruits");
    WindowCheck.expect(fruits.total == 3 && WindowCheck.cellText(fruits, 1, "price") == "2.25" && WindowCheck.cellText(fruits, 2, "price") == "0.1", "SQLite: the grid shows the rows, a real number as it was written (0.1)");
    WindowCheck.expect(fruits.info.canEdit && fruits.info.key.join() == "id", "SQLite: fruits can be changed, by its key id");
    TableTab.setCell(fruits, 1, fruits.info.columns.findIndex(function (column) { return column.name == "name"; }), "Pear (check)");
    await WindowCheck.reload(fruits, function () { return fruits.save(); });
    const savedName = await WindowCheck.firstValueIn("main", "SELECT name FROM fruits WHERE id = 2;");
    WindowCheck.expect(savedName == "Pear (check)" && fruits.getChangeCount() == 0, "SQLite: Save writes the cell into the file: " + savedName);
    // A DATE WITH SPACES (an old file): opened and closed in its cell it is no change, so a Save keeps its spaces
    TableTab.startEdit(fruits, 0, fruits.info.columns.findIndex(function (column) { return column.name == "picked"; }));
    const isDateOpened = Boolean(fruits.editor);
    TableTab.finishEdit(fruits, 1);
    const dateChanges = fruits.getChangeCount();
    TableTab.discardChanges(fruits);
    WindowCheck.expect(isDateOpened && dateChanges == 0, "SQLite: a date with spaces opened and closed in its cell is no change: " + dateChanges + " change(s)");
    // A column of the order that gets a new name: the rows come in the order of the key, the arrow goes
    fruits.dataTable.sortBy("price", "desc");
    await WindowCheck.reload(fruits, function () { return TableTab.onSort(fruits, fruits.dataTable); });
    const fruitsStructure = await Backend.tableStructure(App.open.handle, "main", "fruits");
    const priceColumn = fruitsStructure.columns.find(function (column) { return column.name == "price"; }).definition;
    const renamePrice = { action: "changeColumn", name: "price", column: Object.assign({}, priceColumn, { name: "cost" }) };
    const renameError = await WindowCheck.errorOf(Backend.changeSchema(App.open.handle, "main", "fruits", renamePrice));
    onSchemaChanged("main", "fruits", renamePrice);
    await WindowCheck.until(function () { return !fruits.isLoading() && fruits.info.columns.some(function (column) { return column.name == "cost"; }); }, "fruits with the column cost");
    WindowCheck.expect(!renameError && fruits.lblError.visible == 0 && fruits.orderBy == "" && fruits.dataTable.sortKey == "" && WindowCheck.cellText(fruits, 0, "id") == "1", "SQLite: the column of the order renamed: the rows in the order of the key, no arrow: " + (renameError || fruits.lblError.elem.textContent || "the first id " + WindowCheck.cellText(fruits, 0, "id")));
    const notes = await openFileTable("notes");
    WindowCheck.expect(notes.info.canEdit && notes.info.key.join() == "rowid" && WindowCheck.cellText(notes, 1, "rowid") == "2", "SQLite: a table with no primary key is changed by its rowid (a column of the grid)");
    TableTab.setCell(notes, 1, notes.info.columns.findIndex(function (column) { return column.name == "body"; }), "second (check)");
    await WindowCheck.reload(notes, function () { return notes.save(); });
    const savedNote = await WindowCheck.firstValueIn("main", "SELECT group_concat(body, ' | ') FROM notes;");
    WindowCheck.expect(savedNote == "first | second (check)", "SQLite: Save changes only that row: " + savedNote);
    // VACUUM gives the rows of a table with no primary key new numbers: the row the grid read as rowid 1 is gone, and
    // the next one has its number now. Save compares the cells it read, so it deletes nothing
    await Backend.runQuery(App.open.handle, "main", "DELETE FROM notes WHERE rowid = 1; VACUUM;", true, "");
    TableTab.toggleDelete(notes, 0);
    await notes.save();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("is not the row that was read"); }, "the error of a rowid VACUUM gave to another row");
    WindowCheck.pressDialogButton("OK");
    const keptNote = await WindowCheck.firstValueIn("main", "SELECT group_concat(rowid || ' ' || body, ' | ') FROM notes;");
    WindowCheck.expect(keptNote == "1 second (check)" && notes.getChangeCount() == 1, "SQLite: a rowid VACUUM gave to another row deletes nothing: " + keptNote);
    TableTab.discardChanges(notes);

    // A TEXT '5' BESIDE A NUMBER 5 in a column without a type: the page shows both as 5; a copy of the text stays a text
    // (a Save would write the number), and a CSV file, which would give it back as a number, says so
    await Backend.runQuery(App.open.handle, "main",
        "CREATE TABLE codes (id INTEGER PRIMARY KEY, code); INSERT INTO codes VALUES (1, '5'), (2, 5), (3, 'x');", true, "");
    const codes = await openFileTable("codes");
    const codeIndex = codes.info.columns.findIndex(function (column) { return column.name == "code"; });
    const clipboardOfCodes = navigator.clipboard.writeText;
    navigator.clipboard.writeText = function () { return Promise.resolve(); };
    TableTab.copied = null;
    TableTab.copyValue(codes, { rowIndex: 0, columnIndex: codeIndex });
    await WindowCheck.until(function () { return Boolean(TableTab.copied); }, "the copy of the text '5'");
    navigator.clipboard.writeText = clipboardOfCodes;
    const copiedCode = TableTab.copied;
    if (copiedCode) TableTab.pasteInto(codes, 1, codeIndex, { value: copiedCode.value, isText: copiedCode.isText });
    const codeChanges = codes.getChangeCount();
    await WindowCheck.reload(codes, function () { return codes.save(); });
    const codeTypes = await WindowCheck.firstValueIn("main", "SELECT group_concat(typeof(code), ' ') FROM (SELECT code FROM codes ORDER BY id);");
    WindowCheck.expect(codeChanges == 1 && codeTypes == "text text text", "SQLite: the text '5' copied over the number 5 is a change and stays a text: " + codeChanges + " change(s), " + codeTypes);
    const chooseFileOfCodes = Backend.chooseSaveFile;
    Backend.chooseSaveFile = function (name) { return Promise.resolve(WindowCheck.exportPath(name)); };
    TableTab.exportRows(codes, "csv");
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("keeps no types"); }, "the note of a CSV file that keeps no types");
    const typesNote = WindowCheck.dialogText();
    WindowCheck.pressDialogButton("OK");
    TableTab.exportRows(codes, "sql");
    await WindowCheck.until(function () { return App.statusBar.elem.textContent.includes("codes.sql"); }, "the export as SQL");
    Backend.chooseSaveFile = chooseFileOfCodes;
    WindowCheck.expect(typesNote.includes('the column "code"') && Dialog.getTop() == null, "SQLite: a CSV file with the text '5' says it keeps no types, an SQL file does not: " + typesNote);

    // THE ROWS THAT POINT AT A ROW, AS SQLITE COMPARES THE KEY: "abc" points at "ABC" of a NOCASE column (a delete of the
    // row would take both with it), and the key writes the name of the column in other letters
    await Backend.runQuery(App.open.handle, "main",
        "CREATE TABLE kinds (ID TEXT COLLATE NOCASE PRIMARY KEY); INSERT INTO kinds VALUES ('ABC'), ('x');"
        + " CREATE TABLE things (id INTEGER PRIMARY KEY, kind TEXT REFERENCES kinds (id) ON DELETE CASCADE); INSERT INTO things VALUES (1, 'abc'), (2, 'ABC'), (3, 'x');", true, "");
    const kinds = await openFileTable("kinds");
    const kindLinks = TableTab.findRowLinks(kinds, 0);
    if (kindLinks[0] && kindLinks[0].canOpen) TableTab.openLink(kindLinks[0]);
    await WindowCheck.until(function () { return App.activeTab.isLink && App.activeTab.view.info && !App.activeTab.view.isLoading(); }, "the things of a kind");
    const thingsView = App.activeTab.view;
    WindowCheck.expect(thingsView.table == "things" && thingsView.total == 2 && thingsView.lblError.visible == 0, "SQLite: a link shows every row the foreign key holds: " + thingsView.total + " of 2, " + thingsView.filter);
    App.tabs.filter(function (tab) { return tab.isLink; }).forEach(closeTab);
    closeTab(findTableTab("main", "kinds"));

    // A LINKED TABLE GETS ANOTHER NAME: the open tab that points at it opens the new one, and its unsaved cell stays
    await Backend.runQuery(App.open.handle, "main",
        "CREATE TABLE makers (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO makers VALUES (1, 'Ada');"
        + " CREATE TABLE toys (id INTEGER PRIMARY KEY, name TEXT, maker_id INTEGER REFERENCES makers); INSERT INTO toys VALUES (1, 'top', 1);", true, "");
    const toys = await openFileTable("toys");
    const linkTextOf = function (view) {
        return TableTab.findRowLinks(view, 0).map(function (link) { return link.text; }).join(" | ");
    };
    const oldLink = linkTextOf(toys);
    TableTab.setCell(toys, 0, toys.info.columns.findIndex(function (column) { return column.name == "name"; }), "kite");
    const makersChange = { action: "renameTable", newName: "workshops" };
    await Backend.changeSchema(App.open.handle, "main", "makers", makersChange);
    onSchemaChanged("main", "makers", makersChange);
    await WindowCheck.until(function () { return linkTextOf(toys) != oldLink; }, "the link of the table with its new name");
    WindowCheck.expect(oldLink == "Open makers where id = 1" && linkTextOf(toys) == "Open workshops where id = 1" && toys.getChangeCount() == 1, "SQLite: a linked table gets a new name: the open tab opens it, its unsaved cell stays: " + linkTextOf(toys) + ", " + toys.getChangeCount() + " change(s)");
    TableTab.discardChanges(toys);
    closeTab(findTableTab("main", "workshops"));

    // PAGES: a turn keeps the count; the rows of the last page deleted (a Save, another session): the last page that
    // has rows comes, not an empty page
    await Backend.runQuery(App.open.handle, "main",
        "CREATE TABLE many (id INTEGER PRIMARY KEY);" +
        " WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1200) INSERT INTO many SELECT i FROM n;", true, "");
    const many = await openFileTable("many");
    const pageOfMany = function () { return many.lblPage.elem.textContent; };
    await WindowCheck.reload(many, function () { return TableTab.leavePage(many, 2 * TABLE_PAGE_SIZE); });
    WindowCheck.expect(pageOfMany() == "1,001–1,200 of 1,200" && many.knownTotal == 1200, "Pages: the third page of 1,200 rows: " + pageOfMany());
    TableTab.toggleDeleteRows(many, many.rows.map(function (row, rowIndex) { return rowIndex; }));
    await WindowCheck.reload(many, function () { return many.save(); });
    WindowCheck.expect(pageOfMany() == "501–1,000 of 1,000", "Pages: the rows of the last page saved as deleted: the page before it comes: " + pageOfMany());
    await Backend.runQuery(App.open.handle, "main", "DELETE FROM many WHERE id > 400;", true, "");
    await WindowCheck.reload(many, function () { return many.refresh(); });
    WindowCheck.expect(pageOfMany() == "1–400 of 400", "Pages: another session deleted the rows of the page: Refresh shows the last page with rows: " + pageOfMany());

    // FILTER BY THIS VALUE (the menu of a cell): Rust writes the condition, after the one of the rows shown
    const manyId = many.info.columns.findIndex(function (column) { return column.name == "id"; });
    const filterItem = TableTab.makeMenuItems(many, 4, manyId).find(function (item) { return item.key == "filterByValue"; });
    many.menuCell = { rowIndex: 4, columnIndex: manyId };
    await WindowCheck.reload(many, function () { return TableTab.onMenuClick(many, "filterByValue"); });
    await WindowCheck.until(function () { return many.filter != "" && !many.isLoading(); }, "the rows of the value");
    WindowCheck.expect(filterItem && filterItem.enabled && many.filter == "\"id\" = 5" && many.txtWhere.value == many.filter && pageOfMany() == "1–1 of 1", "Filter by this value: " + many.filter + ", " + pageOfMany());
    // a line comment at the end of the condition goes (it would hide " AND" and the value)
    await WindowCheck.reload(many, function () { return TableTab.applyFilter(many, "id > 300 -- the later ones"); });
    many.menuCell = { rowIndex: 0, columnIndex: manyId };
    TableTab.onMenuClick(many, "filterByValue");
    await WindowCheck.until(function () { return many.filter.includes("AND") && !many.isLoading(); }, "the value after the condition");
    WindowCheck.expect(many.filter == "id > 300 AND \"id\" = 301" && pageOfMany() == "1–1 of 1", "Filter by this value after a condition: " + many.filter);
    const loadsBefore = many.loadNumber;
    await TableTab.filterByValue(many, { rowIndex: 0, columnIndex: manyId });
    WindowCheck.expect(many.filter == "id > 300 AND \"id\" = 301" && many.loadNumber == loadsBefore, "Filter by this value a second time: nothing is added, nothing is read again: " + many.filter);
    many.txtWhere.value = "";
    await WindowCheck.reload(many, function () { return TableTab.applyFilter(many, ""); });

    // STOP: a page that takes long shows that it is read, and Stop lets it go: the rows of before stay with their
    // condition (the field keeps the one written). SQLite reads one query at a time, so a page that comes at once
    // after it proves the query stopped
    const slowFilter = "(WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n) > 0";
    many.txtWhere.value = slowFilter;
    const filtering = TableTab.applyFilter(many, slowFilter);
    await WindowCheck.until(function () { return many.loadingCover.opened == 1 && many.btnStopLoad.visible == 1; }, "Reading the rows… of a slow condition");
    // WHY no animation without end: it keeps the display link of WebKit running, and on a slow Mac the events of Tauri
    // (the answer of the page too) then stop coming (TABLE_LOAD_COUNT_STEP)
    await WindowCheck.until(function () { return / s$/.test(many.loadingCover.messageText); }, "the seconds of Reading the rows…");
    const endlessAnimations = document.getAnimations().filter(function (animation) {
        return animation.playState == "running" && animation.effect && animation.effect.getComputedTiming().iterations == Infinity;
    });
    WindowCheck.expect(endlessAnimations.length == 0, "a page read long counts its seconds (" + many.loadingCover.messageText + "), no animation without end: " + endlessAnimations.length);
    TableTab.stopLoad(many);
    await filtering;
    WindowCheck.expect(!many.isLoading() && many.filter == "" && many.txtWhere.value == slowFilter && pageOfMany() == "1–400 of 400" && many.loadingCover.opened == 0 && many.btnStopLoad.visible == 0, "Stop: the rows of before stay, the field keeps the condition: " + pageOfMany());
    many.txtWhere.value = "";
    const refreshedAt = Date.now();
    await WindowCheck.reload(many, function () { return many.refresh(); });
    WindowCheck.expect(Date.now() - refreshedAt < 3000 && pageOfMany() == "1–400 of 400", "Stop: the query is stopped, the next page comes at once (" + (Date.now() - refreshedAt) + " ms)");
    // the first page of a tab stopped: it says so; a tab closed while its page is read stops its query
    await Backend.runQuery(App.open.handle, "main", "CREATE VIEW endless AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n;", true, "");
    const endless = openTableTab("main", "endless").view;
    await WindowCheck.until(function () { return endless.loadingCover.opened == 1; }, "Reading the rows… of a view with no end");
    TableTab.stopLoad(endless);
    WindowCheck.expect(!endless.isLoading() && endless.lblError.elem.textContent.startsWith("Stopped: the rows were not read"), "Stop of the first page: " + endless.lblError.elem.textContent);
    endless.refresh();
    await WindowCheck.until(function () { return endless.isLoading(); }, "the view read again");
    closeTab(findTableTabs("main", "endless")[0]);
    const closedAt = Date.now();
    await WindowCheck.reload(many, function () { return many.refresh(); });
    WindowCheck.expect(Date.now() - closedAt < 3000, "a tab closed while its page is read stops its query (the next page in " + (Date.now() - closedAt) + " ms)");

    // FROM NOTHING: New table… with its columns written in its dialog (a row added by its button, a row removed, an
    // empty row left out), a column of the structure dialog (required: SQLite takes it while the table is empty), then
    // a row added in the grid and saved
    SchemaDialog.createTable("main");
    await WindowCheck.until(function () { return Dialog.getTop() != null; }, "the dialog of New table");
    WindowCheck.pressDialogButton("Add a column");
    await WindowCheck.until(function () { return Dialog.getTop().elem.querySelectorAll("input:not([type=checkbox])").length == 7; }, "a third row of a column");
    [[0, "items"], [1, "name"], [3, "gone"], [4, "TEXT"]].forEach(function (write) { WindowCheck.typeInDialog(write[0], write[1]); });
    // the type of the first row from the list beside it: the types of SQLite
    Dialog.getTop().elem.querySelectorAll("[aria-label='Common types']")[0].click();
    const sqliteTypes = WindowCheck.menuTexts().join(", ");
    const textItem = WindowCheck.menuItem("TEXT");
    if (textItem) textItem.click();
    WindowCheck.expect(sqliteTypes == "INTEGER, REAL, NUMERIC, TEXT, BLOB", "New table: the list of types of SQLite: " + sqliteTypes);
    WindowCheck.pressDialogButton("Required");
    Dialog.getTop().elem.querySelectorAll("[aria-label='Remove the row']")[1].click();
    const itemsSql = "CREATE TABLE \"main\".\"items\" (\"id\" INTEGER PRIMARY KEY, \"name\" TEXT NOT NULL)";
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes(itemsSql); }, "the statement of items: " + itemsSql);
    WindowCheck.pressDialogButton("Make");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "items is made");
    const changeItems = async function (change) {
        const error = await WindowCheck.errorOf(Backend.changeSchema(App.open.handle, "main", "items", change));
        if (!error) onSchemaChanged("main", "items", change);
        return error;
    };
    const itemColumn = function (name, typeName, isNullable) {
        return { name: name, typeName: typeName, isNullable: isNullable, default: { kind: "none" }, isAuto: false, onUpdate: "", comment: "", charset: "", collation: "" };
    };
    const itemError = await changeItems({ action: "addColumn", column: itemColumn("price", "REAL", false), after: null });
    WindowCheck.expect(itemError == "", "SQLite from nothing: New table with a required column written in its dialog, then a required column added" + (itemError ? ": " + itemError : ""));
    await WindowCheck.until(function () { return (App.tablesOf.get("main") || []).some(function (item) { return item.name == "items"; }); }, "items in the tree");
    const items = findTableTabs("main", "items")[0].view;
    items.modeTabs.setValue("rows");
    await WindowCheck.until(function () { return !items.isLoading() && Boolean(items.info) && items.info.columns.length == 3; }, "the rows of items with its three columns");
    const itemColumnOf = function (name) { return items.info.columns.findIndex(function (column) { return column.name == name; }); };
    const itemIndex = TableTab.addRow(items);
    await WindowCheck.until(function () { return items.editor != null; }, "the field over the new row of items");
    TableTab.finishEdit(items, 0);
    TableTab.setCell(items, itemIndex, itemColumnOf("name"), "Tea");
    TableTab.setCell(items, itemIndex, itemColumnOf("price"), "3.5");
    await WindowCheck.reload(items, function () { return items.save(); });
    const savedItem = await WindowCheck.firstValueIn("main", "SELECT id || ' ' || name || ' ' || price FROM items;");
    WindowCheck.expect(savedItem == "1 Tea 3.5" && items.total == 1, "SQLite from nothing: a row added in the grid is saved: " + savedItem);
    closeAllTabs();

    // TWO KEYS THAT SHOW THE SAME: in a column without a type 5 and '5' are two rows. The list of a foreign key keeps the
    // one that was chosen, and the list of a condition, which would find both, shows no names
    await Backend.runQuery(App.open.handle, "main", "CREATE TABLE twin_teams (code UNIQUE, name TEXT); INSERT INTO twin_teams VALUES (5, 'South'), ('5', 'North'), (7, 'West'), ('05', 'Central'); CREATE TABLE twin_kids (id INTEGER PRIMARY KEY, team REFERENCES twin_teams (code)); INSERT INTO twin_kids VALUES (1, NULL), (2, NULL), (3, '5');", true, "");
    const twins = openTableTab("main", "twin_kids").view;
    await WindowCheck.until(function () { return Boolean(twins.info) && !twins.isLoading(); }, "the rows of twin_kids");
    const linkOptions = async function (rowIndex, text) {
        TableTab.startEdit(twins, rowIndex, 1);
        const editor = twins.editor;
        if (text) await TableTab.searchLinkedRows(twins, editor, text);
        await WindowCheck.until(function () { return editor.search.rows.length > 0; }, "the rows of the list of a foreign key");
        return TableTab.makeLinkOptions(twins, editor);
    };
    const chooseLink = async function (rowIndex, name) {
        const option = (await linkOptions(rowIndex, name)).find(function (item) { return item.description == name; });
        twins.editor.chosen = option.value;
        TableTab.finishEdit(twins, 1);
    };
    const thirdOptions = await linkOptions(2, "");
    const thirdValue = twins.editor.field.getValue();
    const thirdShown = thirdOptions.find(function (item) { return item.value == thirdValue; });
    TableTab.finishEdit(twins, 0);
    WindowCheck.expect(thirdShown.description == "North" && thirdOptions.length == 5, "SQLite: the list of a key shows the row of the text '5', not the one of the number: " + thirdShown.description + ", " + thirdOptions.length + " options");
    await chooseLink(0, "North");
    await chooseLink(1, "South");
    await WindowCheck.reload(twins, function () { return twins.save(); });
    const twinTeams = await WindowCheck.firstValueIn("main", "SELECT group_concat(k.id || ' ' || t.name || ' ' || typeof(k.team), ', ') FROM twin_kids k JOIN twin_teams t ON t.code = k.team;");
    WindowCheck.expect(twinTeams == "1 North text, 2 South integer, 3 North text", "SQLite: the row that was chosen by its name is the one that is saved: " + twinTeams);
    FilterDialog.open(twins, FilterDialog.makeList(twins.info.columns[1], "5"));
    await WindowCheck.until(function () { return Tooltip.openedPopover != null && Tooltip.openedPopover.bubble.elem.querySelector("[role='option']"); }, "the list of the teams");
    const twinText = Tooltip.openedPopover.bubble.elem.textContent;
    WindowCheck.expect(!twinText.includes("North") && twinText.includes("no names"), "SQLite: the list of a condition shows no name for a key that two rows show: " + twinText);
    Tooltip.closePopover();
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the window of the conditions closed");
    // (the second row may be out of the first page)
    const valuesLimit = FILTER_VALUES.limit;
    FILTER_VALUES.limit = 1;
    FilterDialog.open(twins, FilterDialog.makeList(twins.info.columns[1], "5"));
    await WindowCheck.until(function () { return Tooltip.openedPopover != null && Tooltip.openedPopover.bubble.elem.querySelector("[role='option']"); }, "the first value of the teams");
    const firstTwinText = Tooltip.openedPopover.bubble.elem.textContent;
    FILTER_VALUES.limit = valuesLimit;
    WindowCheck.expect(!firstTwinText.includes("South") && firstTwinText.includes("no names"), "SQLite: nor when the second row is not in the list: " + firstTwinText);
    Tooltip.closePopover();
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the window of the conditions closed again");
    closeTab(findTableTabs("main", "twin_kids")[0]);
    // A column with a type makes a text of 5, or a number of '5' and '05': the rows it can not point at are not offered
    await Backend.runQuery(App.open.handle, "main", "DROP TABLE twin_kids; CREATE TABLE twin_kids (id INTEGER PRIMARY KEY, word TEXT REFERENCES twin_teams (code), number INTEGER REFERENCES twin_teams (code)); INSERT INTO twin_kids (id) VALUES (1);", true, "");
    const typedKids = openTableTab("main", "twin_kids").view;
    await WindowCheck.until(function () { return Boolean(typedKids.info) && !typedKids.isLoading(); }, "the rows of twin_kids with types");
    const findReached = async function (columnIndex) {
        TableTab.startEdit(typedKids, 0, columnIndex);
        const editor = typedKids.editor;
        await WindowCheck.until(function () { return editor.search.rows.length > 0; }, "the rows a column with a type can point at");
        const names = [];
        for (const name of ["Central", "North", "South", "West"]) {
            await TableTab.searchLinkedRows(typedKids, editor, name);
            editor.search.rows.forEach(function (row) { names.push(row.label); });
        }
        TableTab.finishEdit(typedKids, 0);
        return names.join(" ");
    };
    const reached = await findReached(1) + ", " + await findReached(2);
    WindowCheck.expect(reached == "Central North, South West", "SQLite: a key is chosen only from the rows the type of its column can point at: " + reached);
    closeTab(findTableTabs("main", "twin_kids")[0]);
    await Backend.runQuery(App.open.handle, "main", "DROP TABLE twin_kids; DROP TABLE twin_teams;", true, "");

    // EVERY KEY THE LIST OFFERS, SAVED, IS STILL THE KEY OF ITS ROW: SQLite says which row it finds, for each pair of types
    const keyTypes = ["", "TEXT", "INTEGER", "REAL", "NUMERIC", "ANY", "TEXT COLLATE RTRIM"];
    const writtenKeys = ["5", "'5'", "'05'", "'5.0'", "7.0", "5.5", "'5.5'", "'5.50'", "'-0'", "0", "'1e3'", "1000", "'+5'", "1e16", "0.00001", "'0.00001'", "'abc'", "'5 '", "12345678912345678", "123456789012345678"];
    const strayKeys = [];
    let offeredCount = 0;
    for (const teamType of keyTypes) {
        for (const kidType of keyTypes) {
            const makeKeys = "DROP TABLE IF EXISTS key_kids; DROP TABLE IF EXISTS key_teams; CREATE TABLE key_teams (code " + teamType + " UNIQUE, name TEXT); " +
                "CREATE TABLE key_kids (id INTEGER PRIMARY KEY, team " + kidType + " REFERENCES key_teams (code), name TEXT); " +
                writtenKeys.map(function (key) { return "INSERT OR IGNORE INTO key_teams VALUES (" + key + ", '" + key.replace(/'/g, "''") + "');"; }).join(" ");
            await Backend.runQuery(App.open.handle, "main", makeKeys, true, "");
            const keyLink = (await Backend.tableStructure(App.open.handle, "main", "key_kids")).foreignKeys[0];
            const keyPage = await TableTab.askLinkedPage(App.open.handle, { link: keyLink, labelColumn: "" }, "", 50);
            const keyRows = TableTab.readLinkedRows(keyPage, "code", "name");
            const newKids = keyRows.map(function (row) { return [{ column: "team", value: row.key, isText: row.isText }, { column: "name", value: row.label }]; });
            await Backend.saveChanges(App.open.handle, "main", "key_kids", { keyColumns: ["id"], updates: [], deletes: [], inserts: newKids }).catch(function (error) { strayKeys.push(String(error)); });
            offeredCount += newKids.length;
            const stray = await WindowCheck.firstValueIn("main", "SELECT group_concat(name) FROM key_kids k WHERE name IS NOT (SELECT name FROM key_teams WHERE code = +k.team);");
            if (stray !== null) strayKeys.push((kidType || "no type") + " to " + (teamType || "no type") + ": " + stray);
        }
    }
    WindowCheck.expect(strayKeys.length == 0 && offeredCount > 500, "SQLite: every key the list offers finds its own row after a Save (" + offeredCount + " keys): " + strayKeys.join("; "));
    await Backend.runQuery(App.open.handle, "main", "DROP TABLE key_kids; DROP TABLE key_teams;", true, "");

    // the file of the connection as SQL, and copied as it is
    const fileExport = await WindowCheck.exportDatabase("main");
    WindowCheck.expect(fileExport.fileName.startsWith("check-") && fileExport.text.includes("items1"), "SQLite: the export is named after the file, and has the rows: " + fileExport.fileName);
    const fileCopy = await WindowCheck.exportDatabase("main", EXPORT_COPY_CONTENT.label);
    const copyVersion = await Backend.testConnection(Object.assign({}, fileSettings, { file: fileCopy.path }), "", null, "").catch(String);
    WindowCheck.expect(fileCopy.fileName.endsWith(".sqlite") && copyVersion == sqliteVersion, "SQLite: a copy of the file, which opens: " + fileCopy.text.slice(0, 60) + ", " + copyVersion);

    // the file of the export in a new SQLite file, which opens as a connection of its own; a file of another kind is refused
    const importedFile = WindowCheck.exportPath("imported.sqlite");
    const chooseNewSqliteFile = Backend.chooseNewSqliteFile;
    let offeredFile = "";
    Backend.chooseNewSqliteFile = function (fileName) {
        offeredFile = fileName;
        return Promise.resolve(importedFile);
    };
    const fileImport = await WindowCheck.importDatabase(fileExport.path, function () {}, "Import…");
    const importedItem = await WindowCheck.firstValueIn("main", "SELECT id || ' ' || name || ' ' || price FROM items;");
    WindowCheck.expect(fileImport.includes("items1") && offeredFile == "check.sqlite" && App.open.connection.file == importedFile && importedItem == savedItem, "SQLite: a file of an export becomes a new SQLite file, which opens: " + fileImport.slice(0, 60) + ", " + importedItem);
    const overIt = await WindowCheck.importDatabase(fileExport.path, function () {}, "Import…");
    WindowCheck.expect(overIt.includes("already"), "SQLite: an import never writes over a file: " + overIt.slice(0, 120));
    Backend.chooseNewSqliteFile = chooseNewSqliteFile;
    const ofMySql = await WindowCheck.importDatabase(WindowCheck.mysqlExport);
    WindowCheck.expect(ofMySql.includes("It is of a MySQL database, and the open connection is SQLite"), "the file of another kind is refused: " + ofMySql.slice(0, 120));
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open again after the import");

    // A FILE OPENED FROM THE SYSTEM (a double-click in Finder or Explorer: Rust keeps its path until the page takes it):
    // the saved connection of the same file is used; another file gets a connection of its own, named after it
    const takenAtStart = await Backend.takeOpenedFiles();
    WindowCheck.expect(Array.isArray(takenAtStart) && takenAtStart.length == 0, "no file was opened with the check: " + JSON.stringify(takenAtStart));
    const connectionCount = App.connections.length;
    await openOpenedFiles([CHECK.sqliteFile]);
    WindowCheck.expect(App.connections.length == connectionCount && App.open.connection.id == fileSaved.id, "a file opened from the system again: its saved connection, no new one");
    const otherFile = CHECK.sqliteFile.replace(/check\.sqlite$/, "opened.sqlite");
    const otherMade = await WindowCheck.errorOf(Backend.newSqliteFile(otherFile));
    await openOpenedFiles([CHECK.sqliteFile, otherFile]);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.file == otherFile); }, "the opened file is the open connection");
    const openedConnection = App.open.connection;
    WindowCheck.expect(otherMade == "" && openedConnection.name == "opened.sqlite" && openedConnection.kind == "sqlite" && App.connections.length == connectionCount + 1, "another file: a connection named after it, saved and opened (the last of the files): " + openedConnection.name);
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open again");

    // THE SAMPLE DATABASE (Try a sample on the first screen): Rust makes the shop in the folder of the data of the app
    // (here the folder of the check), a connection named Sample shop opens it; a second press uses the same file and
    // the same connection
    const sampleFile = CHECK.sqliteFile.replace(/check\.sqlite$/, "sample-shop.sqlite");
    const countBeforeSample = App.connections.length;
    await App.openSampleDatabase();
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.name == ConnectionDialog.SAMPLE_NAME); }, "the sample database opens");
    WindowCheck.expect(isSamePath(App.open.connection.file, sampleFile) && App.connections.length == countBeforeSample + 1, "the sample: its file in the folder of the data of the app, a connection of its own: " + App.open.connection.file);
    await WindowCheck.until(function () { return App.databases.length > 0 && App.tablesOf.has(getDefaultDatabase()); }, "the tables of the sample");
    const sampleTables = (App.tablesOf.get(getDefaultDatabase()) || []).map(function (item) { return item.name; }).join(", ");
    WindowCheck.expect(sampleTables == "customers, order_items, order_totals, orders, products", "the sample has the tables of the shop and no test table: " + sampleTables);
    const sampleTab = openTableTab(getDefaultDatabase(), "customers");
    await WindowCheck.until(function () { return Boolean(sampleTab.view.info) || sampleTab.view.lblError.visible == 1; }, "the rows of the customers of the sample");
    WindowCheck.expect(sampleTab.view.total == WindowCheck.SAMPLE_CUSTOMER_COUNT && sampleTab.view.info.canEdit, "the sample: " + sampleTab.view.total + " customers, written in the grid");
    const sampleId = App.open.connection.id;
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open before the sample again");
    await App.openSampleDatabase();
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sampleId); }, "the sample opens again");
    WindowCheck.expect(App.connections.length == countBeforeSample + 1, "the sample again: the same connection, no new one");

    // A READ-ONLY CONNECTION: saved with its lock it opens again, shows it and writes nothing; saved without it, it writes
    const openSampleWith = async function (isReadOnly) {
        const oldHandle = App.open.handle;
        const saved = await Backend.saveConnection(Object.assign({}, App.open.connection, { readOnly: isReadOnly }), null, null);
        await onConnectionSaved(saved);
        await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sampleId && App.open.handle != oldHandle); }, "the sample opens with its new settings");
        const tab = openTableTab("main", "customers");
        await WindowCheck.until(function () { return Boolean(tab.view.info) || tab.view.lblError.visible == 1; }, "the rows of the customers after the save");
        return tab.view;
    };
    const lockedView = await openSampleWith(true);
    WindowCheck.expect(!lockedView.info.canEdit && lockedView.btnAddRow.visible == 0 && lockedView.btnImport.visible == 0 && lockedView.readOnlyGroup.visible == 1, "a read-only connection: its rows are shown, with no Add row and no Import: " + lockedView.info.readOnlyReason);
    WindowCheck.expect(App.statusBar.elem.textContent.includes("read only") && App.selConnection.fieldIcon.visible == 1, "a read-only connection: the status bar says it, a lock stands beside its name");
    const lockedRun = await Backend.runQuery(App.open.handle, "main", "DELETE FROM customers WHERE id = 1;");
    const lockedSave = await WindowCheck.errorOf(Backend.saveChanges(App.open.handle, "main", "customers", { updates: [], inserts: [], deletes: [["1"]] }));
    const lockedCount = await WindowCheck.firstValueIn("main", "SELECT COUNT(*) FROM customers;");
    WindowCheck.expect(Boolean(lockedRun.error) && lockedSave.startsWith("This connection is read only") && Number(lockedCount) == WindowCheck.SAMPLE_CUSTOMER_COUNT, "a read-only connection: Rust refuses a query that deletes and a Save: " + lockedRun.error + " / " + lockedSave);
    const lockedItems = makeTreeMenuItems({ kind: "database", database: "main" });
    lockMenuItems(lockedItems);
    const openItems = lockedItems.filter(function (item) { return item.key && item.enabled !== false; }).map(function (item) { return item.key; });
    WindowCheck.expect(openItems.join() == "exportDatabase", "a read-only connection: of the menu of a database only the export is left: " + openItems.join());
    const unlockedView = await openSampleWith(false);
    WindowCheck.expect(unlockedView.info.canEdit && unlockedView.btnAddRow.visible == 1, "the lock taken off: the rows can be changed again");
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open again after the sample");

    // A CONNECTION CHANGED OR DELETED WHILE IT OPENS: the answer of its old settings comes after the save (here after
    // the list of the connections too) and is closed; a changed one opens with its new settings, a deleted one not at all
    const realOpenOfFile = Backend.openConnection;
    let heldOpen = null;
    const holdOpenOf = function (heldId) {
        heldOpen = { answer: null, release: null };
        const held = heldOpen;
        Backend.openConnection = function (id, password, sshSecret, acceptedHostKey) {
            const opened = realOpenOfFile(id, password, sshSecret, acceptedHostKey);
            if (id != heldId || held.release) return opened;
            return opened.then(function (answer) {
                return new Promise(function (resolve) { held.release = function () { held.answer = answer; resolve(answer); }; });
            });
        };
    };
    const realListConnections = Backend.listConnections;
    let releaseList = null;
    Backend.listConnections = function () {
        Backend.listConnections = realListConnections;
        return new Promise(function (resolve) { releaseList = resolve; }).then(realListConnections);
    };
    holdOpenOf(openedConnection.id);
    App.selConnection.setValue(openedConnection.id);
    await WindowCheck.until(function () { return Boolean(heldOpen.release); }, "the opened file asked to Rust, its answer held");
    const renamed = await Backend.saveConnection(Object.assign({}, openedConnection, { name: "opened again" }), null, null);
    const savedWhileOpening = onConnectionSaved(renamed);
    await WindowCheck.until(function () { return Boolean(releaseList); }, "the list of the connections asked");
    heldOpen.release();
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    releaseList();
    await savedWhileOpening;
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.name == "opened again"); }, "the changed connection opens with its new settings");
    const oldSettingsError = await WindowCheck.errorOf(Backend.treeChildren(heldOpen.answer.handle, []));
    WindowCheck.expect(App.open.handle != heldOpen.answer.handle && oldSettingsError.startsWith("The connection is closed"), "a connection changed while it opens: it opens with its new settings, the answer of the old ones is closed");
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open before the delete");
    holdOpenOf(openedConnection.id);
    App.selConnection.setValue(openedConnection.id);
    await WindowCheck.until(function () { return Boolean(heldOpen.release); }, "the opened file asked to Rust again");
    await Backend.deleteConnection(openedConnection.id);
    await onConnectionDeleted(openedConnection.id);
    heldOpen.release();
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    Backend.openConnection = realOpenOfFile;
    const deletedError = await WindowCheck.errorOf(Backend.treeChildren(heldOpen.answer.handle, []));
    const openAfterDelete = App.open ? App.open.connection : null;
    WindowCheck.expect(Boolean(openAfterDelete) && openAfterDelete.id == fileSaved.id && App.selConnection.value == fileSaved.id && !findConnection(openedConnection.id) && deletedError.startsWith("The connection is closed"), "a connection deleted while it opens does not open, the open one stays: " + (openAfterDelete ? openAfterDelete.name : "none open"));

    // A CONNECTION THAT DOES NOT OPEN (its file is gone): it stays chosen and its settings come with the error, so it can
    // be corrected or deleted; the open one stays open behind it with its tabs, and Cancel chooses it again
    const goneFile = CHECK.sqliteFile.replace(/check\.sqlite$/, "a-folder-that-is-gone/gone.sqlite");
    const goneSaved = await Backend.saveConnection(Object.assign({ id: "", name: "gone", keepPassword: false }, fileSettings, { file: goneFile }), null, null);
    await loadConnections();
    const openHandle = App.open.handle;
    const isGoneAsked = function () { return WindowCheck.dialogText().includes("It did not open:"); };
    App.selConnection.setValue(goneSaved.id);
    await WindowCheck.until(isGoneAsked, "the settings of the connection that did not open");
    const isGoneChosen = App.selConnection.value == goneSaved.id && App.open.handle == openHandle && App.btnEditConnection.enabled == 1;
    WindowCheck.expect(isGoneChosen, "a connection that does not open stays chosen, the open one stays open: " + App.statusBar.elem.textContent.slice(0, 80));
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the settings close");
    WindowCheck.expect(App.selConnection.value == fileSaved.id && App.open.handle == openHandle && !App.notOpened, "Cancel chooses the open connection again");
    App.selConnection.setValue(goneSaved.id);
    await WindowCheck.until(isGoneAsked, "its settings again");
    const firstSettings = Dialog.getTop();
    WindowCheck.pressDialogButton("Save and try again");
    await WindowCheck.until(function () { return Dialog.getTop() != firstSettings && isGoneAsked(); }, "the settings after the second try");
    WindowCheck.pressDialogButton("Cancel");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the settings close again");
    await closeConnection();
    await onConnectionChosen(goneSaved.id, true);
    WindowCheck.expect(Dialog.getTop() == null && App.notOpenedView.visible == 1 && App.selConnection.value == goneSaved.id && getConnectionToEdit().id == goneSaved.id, "with none open (the start of the app) the error is in the window, not in a dialog: " + App.notOpenedView.lblTitle.elem.textContent);
    // the list: a long path is cut at its start, its end names the file
    App.selConnection.open();
    const goneRow = Array.from(App.selConnection.panel.elem.querySelectorAll("[role=option]")).find(function (row) { return row.textContent.startsWith("gone"); });
    const goneRowText = goneRow ? goneRow.textContent : "";
    App.selConnection.close();
    WindowCheck.expect(goneRowText.includes("SQLite") && goneRowText.endsWith("gone.sqlite") && (measureText(goneFile, SIZE.small) <= CONNECTION_LIST.addressWidth || /…[\\/]/.test(goneRowText)), "the list of the connections: the name, the kind and the end of the path: " + goneRowText);
    await Backend.deleteConnection(goneSaved.id);
    await onConnectionDeleted(goneSaved.id);
    WindowCheck.expect(!App.notOpened && App.notOpenedView.visible == 0 && !findConnection(goneSaved.id), "the connection that did not open is deleted");

    // A CONNECTION CHOSEN WHILE A CHANGED ONE CLOSES (an SSH tunnel takes its time): the chosen one stays open
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open before its save");
    const realCloseConnection = Backend.closeConnection;
    let releaseClose = null;
    Backend.closeConnection = function (handle) {
        Backend.closeConnection = realCloseConnection;
        return new Promise(function (resolve) { releaseClose = resolve; }).then(function () { return realCloseConnection(handle); });
    };
    const savedWhileOpen = onConnectionSaved(fileSaved);
    await WindowCheck.until(function () { return Boolean(releaseClose); }, "the close of the changed connection held");
    App.selConnection.setValue(sampleId);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sampleId); }, "the sample chosen while the file closes");
    releaseClose();
    await savedWhileOpen;
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    const openAfterSave = App.open ? App.open.connection : null;
    WindowCheck.expect(Boolean(openAfterSave) && openAfterSave.id == sampleId && App.selConnection.value == sampleId, "a connection chosen while a changed one closes stays open: " + (openAfterSave ? openAfterSave.name : "none open"));

    // THE TABS OF A CONNECTION LEFT BEFORE THEY CAME are kept; a write of them that fails asks before the connection
    // closes, and a no keeps it open with the text
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id); }, "the file of the check open for its tabs");
    closeAllTabs();
    openQueryTab("main").view.editor.setValue("SELECT 77;");
    rememberTabs();
    App.selConnection.setValue(sampleId);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sampleId); }, "the sample open, the file of the check closed with its tab");
    const realLoadTabs = Backend.loadTabs;
    let releaseTabs = null;
    Backend.loadTabs = function (connectionId) {
        Backend.loadTabs = realLoadTabs;
        return new Promise(function (resolve) { releaseTabs = resolve; }).then(function () { return realLoadTabs(connectionId); });
    };
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id && releaseTabs); }, "the file of the check open, its tabs held");
    App.selConnection.setValue(sampleId);
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    releaseTabs();
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sampleId); }, "the sample open before the tabs of the file came");
    const keptTabs = await Backend.loadTabs(fileSaved.id);
    WindowCheck.expect(keptTabs.tabs.length == 1 && keptTabs.tabs[0].sql == "SELECT 77;", "Tabs: a connection left before its tabs came keeps them: " + JSON.stringify(keptTabs.tabs.map(function (tab) { return tab.sql; })));
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id) && App.tabs.length == 1; }, "the file of the check open with its tab");
    const realSaveTabsOfFile = Backend.saveTabs;
    Backend.saveTabs = function () { return Promise.reject("No space left on device (os error 28)"); };
    App.tabs[0].view.editor.setValue("SELECT 'kept';");
    rememberTabs();
    App.selConnection.setValue(sampleId);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("lost with the connection"); }, "the question of the tabs not written before the connection closes");
    WindowCheck.pressDialogButton("Cancel");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    Backend.saveTabs = realSaveTabsOfFile;
    const isFileKept = Boolean(App.open && App.open.connection.id == fileSaved.id) && App.selConnection.value == fileSaved.id;
    WindowCheck.expect(isFileKept && App.tabs.length == 1 && App.tabs[0].view.editor.getValue() == "SELECT 'kept';" && App.hasTabsToWrite, "Tabs: a write that fails asks before the connection closes, and a no keeps it open with the text");

    // SAVED TABS THAT COULD NOT BE READ (another program holds the file) are not written over
    await writeTabs(fileSaved.id);
    App.selConnection.setValue(sampleId);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == sampleId); }, "the sample open before the tabs that can not be read");
    Backend.loadTabs = function () {
        Backend.loadTabs = realLoadTabs;
        return Promise.reject("tabs.json: the file is used by another process");
    };
    App.selConnection.setValue(fileSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == fileSaved.id && App.tabsNotRead); }, "the file of the check open, its tabs not read");
    openQueryTab("main").view.editor.setValue("SELECT 'new';");
    const writeError = await writeTabs(fileSaved.id);
    const tabsStillSaved = await Backend.loadTabs(fileSaved.id);
    WindowCheck.expect(writeError.includes("used by another process") && tabsStillSaved.tabs.length == 1 && tabsStillSaved.tabs[0].sql == "SELECT 'kept';", "Tabs: saved tabs that could not be read are not written over: " + JSON.stringify(tabsStillSaved.tabs.map(function (tab) { return tab.sql; })));
    closeAllTabs();
    App.tabsNotRead = "";

    // POSTGRESQL: a connection to the database shop of the test server saved and opened; the tree shows its schemas
    // and opens public; the values as the server wrote them; a cell saved and put back; the every-row ask; a session;
    // the structure; the same server through the SSH server of the check
    const pgSettings = { kind: "postgres", host: CHECK.postgres.host, port: CHECK.postgres.port, user: "postgres", database: "shop", useTls: false, ssh: null };
    const pgVersion = await Backend.testConnection(pgSettings, "", null, "").catch(function (error) { return "ERROR " + error; });
    WindowCheck.expect(/^\d+\.\d+/.test(pgVersion), "PostgreSQL: Test answers with the version of the server: " + pgVersion);
    const pgMissing = await WindowCheck.errorOf(Backend.testConnection(Object.assign({}, pgSettings, { database: "no_such_database" }), "", null, ""));
    WindowCheck.expect(pgMissing.includes("no_such_database"), "PostgreSQL: a database that is not there is an error: " + pgMissing.slice(0, 80));
    const pgSaved = await Backend.saveConnection(Object.assign({ id: "", name: "check postgres", keepPassword: false }, pgSettings), null, null);
    App.passwords.set(pgSaved.id, "");
    await onConnectionSaved(pgSaved);
    App.selConnection.setValue(pgSaved.id);
    await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == pgSaved.id); }, "the PostgreSQL connection opens");
    await WindowCheck.until(function () { return App.tablesOf.has("public"); }, "the tables of public (the tree opens it)");
    WindowCheck.expect(App.databases.join(", ") == "billing, public" && getDefaultDatabase() == "public", "PostgreSQL: the tree shows the schemas of shop, public is the default: " + App.databases.join(", "));
    WindowCheck.expect(App.statusBar.elem.textContent.includes("PostgreSQL " + pgVersion), "PostgreSQL: the status bar names it: " + App.statusBar.elem.textContent);
    const pgTables = (App.tablesOf.get("public") || []).map(function (item) { return item.name + ":" + item.kind; }).join(", ");
    WindowCheck.expect(pgTables.includes("customers:table") && pgTables.includes("recent_orders:view") && pgTables.includes("odd \"name:table"), "PostgreSQL: the tables and the view of public: " + pgTables);
    const pgTab = openTableTab("public", "customers");
    await WindowCheck.until(function () { return Boolean(pgTab.view.info) || pgTab.view.lblError.visible == 1; }, "the rows of public.customers");
    const pgView = pgTab.view;
    WindowCheck.expect(pgView.total == WindowCheck.CUSTOMER_COUNT && pgView.info.canEdit && pgView.info.key.join() == "id", "PostgreSQL: customers shows " + pgView.total + " rows, changed by its key id");
    WindowCheck.expect(WindowCheck.cellText(pgView, 4, "external_id") == "9007199254740998" && WindowCheck.cellText(pgView, 4, "balance") == "185.65", "PostgreSQL: a bigint over 2^53 and a numeric as the server wrote them: " + WindowCheck.cellText(pgView, 4, "external_id") + ", " + WindowCheck.cellText(pgView, 4, "balance"));
    const pgAvatar = WindowCheck.cellText(pgView, 5, "avatar");
    WindowCheck.expect(pgAvatar && pgAvatar.binary == 8, "PostgreSQL: a bytea comes as its size and its first bytes: " + JSON.stringify(pgAvatar));
    const pgOriginal = WindowCheck.cellText(pgView, 2, "name");
    TableTab.setCell(pgView, 2, 1, pgOriginal + " (check)");
    await WindowCheck.reload(pgView, function () { return pgView.save(); });
    const pgSavedName = await WindowCheck.firstValueIn("public", "SELECT name FROM customers WHERE id = 3");
    WindowCheck.expect(pgSavedName == pgOriginal + " (check)", "PostgreSQL: Save writes the cell: " + pgSavedName);
    TableTab.setCell(pgView, 2, 1, pgOriginal);
    await WindowCheck.reload(pgView, function () { return pgView.save(); });
    WindowCheck.expect(WindowCheck.cellText(pgView, 2, "name") == pgOriginal, "PostgreSQL: the name is put back: " + pgOriginal);
    const pgEveryRow = await Backend.runQuery(App.open.handle, "public", "UPDATE customers SET name = name");
    WindowCheck.expect(pgEveryRow.everyRow === true && pgEveryRow.results.length == 0, "PostgreSQL: an UPDATE of every row is asked before it runs");
    const pgSession = await Backend.runQuery(App.open.handle, "public", "BEGIN; UPDATE customers SET city = city WHERE id = 3", false, "check-pg");
    WindowCheck.expect(pgSession.inTransaction === true && !pgSession.error, "PostgreSQL: a session keeps its transaction open" + (pgSession.error ? ": " + pgSession.error : ""));
    await Backend.closeQuerySession(App.open.handle, "check-pg");
    // A FAILED TRANSACTION: PostgreSQL turns its COMMIT into a ROLLBACK with no error. The Commit button and the question
    // of a closing tab say that nothing is saved, and the tab stays open to be read
    const pgFailedTab = openQueryTab("public");
    const pgFailed = pgFailedTab.view;
    const failATransaction = async function () {
        pgFailed.editor.setValue("CREATE TEMPORARY TABLE IF NOT EXISTS check_once (id integer PRIMARY KEY);\nBEGIN;\nINSERT INTO check_once VALUES (1);\nINSERT INTO check_once VALUES (1);");
        await pgFailed.run();
        return pgFailed.inTransaction && (pgFailed.lastRun.error || "").includes("23505");
    };
    const isNotSavedShown = function () {
        return pgFailed.lblSummary.elem.textContent.startsWith("Not saved") && pgFailed.lblError.elem.textContent.includes("rolled the transaction back") && pgFailed.transactionGroup.visible == 0;
    };
    const isFailed = await failATransaction();
    const isSaved = await QueryTab.endTransaction(pgFailed, "COMMIT");
    WindowCheck.expect(isFailed && !isSaved && isNotSavedShown(), "PostgreSQL: Commit of a failed transaction says nothing is saved: " + pgFailed.lblSummary.elem.textContent);
    const isFailedAgain = await failATransaction();
    bringTab(pgTab);
    askToCloseTab(pgFailedTab.key);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Commit the open transaction?"); }, "the question of the tab with a failed transaction");
    WindowCheck.pressDialogButton("Commit");
    await WindowCheck.until(function () { return Dialog.getTop() == null && !pgFailed.isClosing; }, "the answer of the COMMIT the question sent");
    WindowCheck.expect(isFailedAgain && App.tabs.includes(pgFailedTab) && App.activeTab == pgFailedTab && isNotSavedShown(), "PostgreSQL: the closing tab stays and says nothing is saved: " + pgFailed.lblSummary.elem.textContent);
    WindowCheck.expect(askToCloseTab(pgFailedTab.key) === true, "PostgreSQL: the tab closes then with no question");
    const pgStructure = await Backend.tableStructure(App.open.handle, "public", "customers");
    WindowCheck.expect(pgStructure.createSql.startsWith("CREATE TABLE \"public\".\"customers\"") && pgStructure.indexes[0].name == "PRIMARY", "PostgreSQL: the structure shows its CREATE statement and its primary key");
    closeAllTabs();
    const pgExport = await WindowCheck.exportDatabase("public");
    WindowCheck.expect(pgExport.fileName.startsWith("public-") && pgExport.text.includes("Exported the schema public") && pgExport.text.includes("customers" + WindowCheck.CUSTOMER_COUNT.toLocaleString("en-US")), "PostgreSQL: the export of a schema: " + pgExport.text.slice(0, 120));

    // its file in a new schema of the database of the tests (shop is only read)
    await Backend.runQuery(App.open.handle, "", "CREATE DATABASE ozden_test;", false);
    const pgTestSaved = await Backend.saveConnection(Object.assign({ id: "", name: "check postgres import", keepPassword: false }, pgSettings, { database: "ozden_test" }), null, null);
    App.passwords.set(pgTestSaved.id, "");
    await onConnectionSaved(pgTestSaved);
    const openPostgres = async function (connection) {
        App.selConnection.setValue(connection.id);
        await WindowCheck.until(function () { return Boolean(App.open && App.open.connection.id == connection.id) && App.databases.includes("public"); }, connection.name + " opens");
    };
    await openPostgres(pgTestSaved);
    await Backend.runQuery(App.open.handle, "public", "DROP SCHEMA IF EXISTS ozden_window_import CASCADE;", true);
    const pgImport = await WindowCheck.importDatabase(pgExport.path, function () { WindowCheck.typeInDialog(0, "ozden_window_import"); });
    const pgThere = await WindowCheck.firstValueIn("ozden_window_import", "SELECT count(*) FROM customers;");
    WindowCheck.expect(pgImport.includes("Into ozden_window_import") && Number(pgThere) == WindowCheck.CUSTOMER_COUNT && getChosenDatabase() == "ozden_window_import", "PostgreSQL: the file in a new schema: " + pgImport.slice(0, 90) + ", " + pgThere);
    // A TYPE OF THE PERSON over a number: the window of the conditions compares it as the number it is ('10' < '9' as a text)
    await Backend.runQuery(App.open.handle, "ozden_window_import", "CREATE DOMAIN amount AS numeric(8,2); CREATE TABLE sums (id integer PRIMARY KEY, paid amount); INSERT INTO sums VALUES (1, 2), (2, 10), (3, 100);", true);
    const sums = openTableTab("ozden_window_import", "sums").view;
    await WindowCheck.until(function () { return Boolean(sums.info) && !sums.isLoading(); }, "the table with a type of the person");
    FilterDialog.open(sums, FilterDialog.makeCondition({ column: "paid", ask: "greater", values: ["9"] }));
    await WindowCheck.until(function () { return FilterDialog.opened != null && FilterDialog.opened.dialog.getButton("apply").enabled == 1; }, "the condition on a type of the person");
    WindowCheck.pressDialogButton("Apply");
    await WindowCheck.until(function () { return Dialog.getTop() == null && sums.filter != "" && !sums.isLoading(); }, "the rows of the condition on a type of the person");
    WindowCheck.expect(sums.total == 2, "PostgreSQL: a condition on a domain compares numbers: " + sums.total + " rows, " + sums.filter);
    closeAllTabs();
    await Backend.changeDatabase(App.open.handle, "ozden_window_import", "drop");
    await openPostgres(pgSaved);
    const pgViaSsh = Object.assign({}, pgSettings, { host: "127.0.0.1", ssh: { host: "127.0.0.1", port: CHECK.ssh.port, user: CHECK.ssh.user, keyFile: "" } });
    const pgOverSsh = await Backend.testConnection(pgViaSsh, "", CHECK.ssh.password, "", null).catch(String);
    WindowCheck.expect(pgOverSsh == pgVersion, "PostgreSQL through the SSH tunnel: " + pgOverSsh);

    // ABOUT: the version of the app, what it is made with, the author; a link opens only an address the app allows
    await AboutDialog.open();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Made with"); }, "the About dialog");
    const aboutText = WindowCheck.dialogText();
    const appVersion = await Backend.appVersion();
    WindowCheck.expect(/^\d+\.\d+\.\d+$/.test(appVersion) && aboutText.includes("Version " + appVersion) && aboutText.includes("OzdenUI for Tauri") && aboutText.includes("Buğra Özden"), "About: the version " + appVersion + ", the tools it is made with, the author");
    const logo = Array.from(Dialog.getTop().elem.querySelectorAll("img")).find(function (image) { return image.getAttribute("src") == "images/logo.png"; });
    await WindowCheck.until(function () { return Boolean(logo) && logo.complete; }, "the logo of the app");
    WindowCheck.expect(logo.naturalWidth > 0, "About: the logo is drawn (" + logo.naturalWidth + " px)");
    const refused = await WindowCheck.errorOf(Backend.openLink("https://example.com/"));
    WindowCheck.expect(refused != "", "About: an address the app does not allow is not opened: " + refused);
    const aiRow = AboutDialog.linkRows.find(function (row) { return row.item.name == "Claude Code"; });
    WindowCheck.expect(Boolean(aiRow) && aiRow.textBox.isLonger == 1 && aiRow.textBox.label.elem.textContent == aiRow.item.text, "About: Claude Code is named; a text longer than its row is a ScrollingText that holds the whole text");
    // LICENSES: THIRD-PARTY-NOTICES.txt of the resources (in a build of cargo, the copy tauri-build put next to the
    // program), in a window over About; its Close leaves About open
    const licensesRow = AboutDialog.linkRows.find(function (row) { return row.item.name == "Licenses"; });
    licensesRow.elem.click();
    await WindowCheck.until(function () { return Boolean(ValueDialog.current); }, "the window of the licenses");
    const licenses = ValueDialog.current.field.getText();
    WindowCheck.expect(licenses.startsWith("THIRD-PARTY NOTICES OF OZDEN DB") && licenses.includes("- Open Sans 1.10") && licenses.includes("- tauri 2."), "About: Licenses shows THIRD-PARTY-NOTICES.txt of the resources (" + Math.round(licenses.length / 1024) + " KB)");
    WindowCheck.pressDialogButton("Close");
    await WindowCheck.until(function () { return ValueDialog.current == null; }, "the licenses closed");
    WindowCheck.expect(WindowCheck.dialogText().includes("Made with"), "About: still open under the licenses");
    WindowCheck.pressDialogButton("Close");

    // A CUT NAME: the chosen connection with a long name shows its whole name and its address in a bubble under the
    // mouse; a name that is not cut shows none
    const chosen = App.connections.find(function (item) { return item.id == App.selConnection.value; });
    const shortName = chosen.name;
    App.selConnection.elem.dispatchEvent(new MouseEvent("mouseenter"));
    const isShortWithout = !CutTextHint.bubble;
    chosen.name = "A connection with a long name (read replica, eu-west-1)";
    fillConnectionList();
    App.selConnection.elem.dispatchEvent(new MouseEvent("mouseenter"));
    const bubbleText = CutTextHint.bubble ? CutTextHint.bubble.elem.textContent : "";
    App.selConnection.elem.dispatchEvent(new MouseEvent("mouseleave"));
    WindowCheck.expect(isShortWithout && bubbleText == chosen.name + " · " + describeConnection(chosen) && !CutTextHint.bubble, "A cut name: the bubble of the connection: " + bubbleText);
    chosen.name = shortName;
    fillConnectionList();

    // SETTINGS: Rust gives the page its choices before its scripts (the defaults: the folder of the check is new). The
    // size of the text is the zoom of the window: the page gets fewer CSS px at once; ⌘− and ⌘0 change it too. A new
    // theme waits for the next start and says so. The choices go back to the defaults at the end.
    const given = window.OZDEN_DB_PREFERENCES;
    WindowCheck.expect(Boolean(given) && given.theme == "system" && given.zoom == 1, "Settings: the page got the choices before its scripts: " + JSON.stringify(given));
    const widthAt100 = window.innerWidth;
    // WHY: a window narrower than the smallest one times the zoom grows to it (and stays so at 100%)
    let windowWidth = widthAt100;
    const zoomKey = function (key) {
        window.dispatchEvent(new KeyboardEvent("keydown", { key: key, metaKey: IS_MAC, ctrlKey: !IS_MAC, bubbles: true }));
    };
    const isZoomedTo = function (zoom) {
        windowWidth = Math.max(windowWidth, WindowCheck.MIN_WINDOW_WIDTH * zoom);
        return Math.abs(windowWidth / window.innerWidth - zoom) < 0.02;
    };
    SettingsDialog.open();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Text size"); }, "the Settings dialog");
    SettingsDialog.selTextSize.setValue(1.25);
    await WindowCheck.until(function () { return isZoomedTo(1.25); }, "the window at 125%");
    WindowCheck.expect(App.preferences.zoom == 1.25, "Settings: 125% zooms the window at once (" + widthAt100 + " CSS px -> " + window.innerWidth + ")");
    // A TREE WITH ROOM: the zoom gives the tree a height in parts of a pixel, then WebKit reads 1 px more under its rows
    // (clientHeight 419, scrollHeight 420): not a scroll, no bar (ScrollBar of the kit)
    const treeArea = App.tree.listArea.elem;
    let treeBarAt = "";
    for (const lessPx of [0, 0.25, 0.5, 0.75, 1.5]) {
        App.tree.elem.style.marginBottom = lessPx + "px";
        await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
        if (App.tree.scrollBar.boxScrollBarTop.visible == 1) treeBarAt += " " + lessPx + " px less (" + treeArea.clientHeight + " / " + treeArea.scrollHeight + ")";
    }
    App.tree.elem.style.marginBottom = "";
    const roomUnderRows = treeArea.clientHeight - App.tree.list.elem.offsetHeight;
    WindowCheck.expect(roomUnderRows > 0 && treeBarAt == "", "Settings: at 125% the tree has no scroll bar while its rows fit (" + roomUnderRows + " px under them)" + treeBarAt);
    // (the colored themes: Rust keeps them, an unknown name would be refused)
    const themeNames = THEMES.map(function (theme) { return theme.value; });
    let coloredThemeError = "";
    const coloredNames = Object.keys(COLORED_THEMES);
    for (const name of coloredNames) {
        await Backend.savePreferences(Object.assign({}, App.preferences, { theme: name })).catch(function (error) { coloredThemeError += String(error); });
    }
    const isEveryThemeListed = coloredNames.every(function (name) { return themeNames.includes(name) && THEME_NAMES.includes(name); });
    WindowCheck.expect(coloredNames.length == 4 && isEveryThemeListed && coloredThemeError == "", "Settings: Night blue, Warm brown, Forest green and Deep teal are in the list and kept by Rust " + coloredThemeError);
    // WHY a stand-in: the app would start again in the middle of the check
    const realRestart = Backend.restartApp;
    let restartCount = 0;
    Backend.restartApp = function () {
        restartCount++;
        return Promise.resolve();
    };
    const isRestartAsked = function () { return WindowCheck.dialogText().includes("Restart Ozden DB now?"); };
    SettingsDialog.selTheme.setValue("warmBrown");
    const isNoteShown = SettingsDialog.lblThemeNote.elem.offsetWidth > 0;
    await WindowCheck.until(isRestartAsked, "the question to start again after a new theme");
    WindowCheck.pressDialogButton("Later");
    await WindowCheck.until(function () { return !isRestartAsked(); }, "the question closes");
    const restartsAfterLater = restartCount;
    SettingsDialog.selTheme.setValue("deepTeal");
    await WindowCheck.until(isRestartAsked, "the question after another theme");
    WindowCheck.pressDialogButton("Restart now");
    await WindowCheck.until(function () { return restartCount > 0; }, "the app asked to start again");
    Backend.restartApp = realRestart;
    WindowCheck.expect(restartsAfterLater == 0 && restartCount == 1 && !App.hasTabsToWrite, "Settings: a new theme asks to start the app again: Later does not, Restart now does, its tabs written first");
    SettingsDialog.selTheme.setValue("system");
    await new Promise(function (resolve) { setTimeout(resolve, WindowCheck.WAIT_STEP * 4); });
    WindowCheck.expect(isNoteShown && !isRestartAsked() && SettingsDialog.lblThemeNote.elem.offsetWidth == 0, "Settings: a new theme says it comes at the next start (the note goes when it is chosen back, with no question)");
    WindowCheck.pressDialogButton("Close");
    zoomKey("-");
    await WindowCheck.until(function () { return isZoomedTo(1.1); }, "the window at 110% after " + MOD_KEY_NAME + "−");
    zoomKey("0");
    await WindowCheck.until(function () { return isZoomedTo(1); }, "the window at 100% after " + MOD_KEY_NAME + "0");
    WindowCheck.expect(App.preferences.zoom == 1 && App.preferences.theme == "system", "Settings: " + MOD_KEY_NAME + "− and " + MOD_KEY_NAME + "0 change the size of the text without the dialog");

    // THE KEPT PASSWORDS, with Backend.saveConnection held in the page (the check never writes the store of the
    // system). The box checked after a connection was saved without its password: Save asks it first, and never keeps
    // an empty one without a word; a password given in this run is kept without a question. A kept password the server
    // refuses (1045, made in the page) is asked, the answer opens the connection and takes its place in the store.
    const realSaveConnection = Backend.saveConnection;
    const keptSaves = [];
    Backend.saveConnection = function (connection, password) {
        keptSaves.push(password);
        return Promise.resolve(Object.assign({}, connection));
    };
    const notKept = Object.assign({}, mainConnection, { id: "check-keep", name: "keep check", keepPassword: false });
    const checkBoxAndSave = async function () {
        ConnectionDialog.open(notKept);
        await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Edit connection"); }, "the dialog of a connection");
        WindowCheck.pressDialogButton("Keep the passwords in " + getPasswordStoreName());
        WindowCheck.pressDialogButton("Save");
    };
    await checkBoxAndSave();
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Write the passwords to keep"); }, "the question of the password before Save");
    const savesBeforeAnswer = keptSaves.length;
    WindowCheck.pressDialogButton("Save");
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the dialogs close");
    WindowCheck.expect(savesBeforeAnswer == 0 && keptSaves.length == 1 && keptSaves[0] === "", "Keep the passwords checked later: Save asks the password first (an empty one written in the question is kept empty)");
    App.passwords.set(notKept.id, "given in this run");
    await checkBoxAndSave();
    await WindowCheck.until(function () { return Dialog.getTop() == null; }, "the dialog closes");
    WindowCheck.expect(keptSaves.length == 2 && keptSaves[1] == "given in this run", "Keep the passwords checked later: a password given in this run is kept without a question");
    App.passwords.delete(notKept.id);

    const realOpenConnection = Backend.openConnection;
    Backend.openConnection = function (id, password, sshSecret, acceptedHostKey) {
        if (password === null) return Promise.reject("Error 1045 (28000): Access denied for user 'root'@'localhost' (using password: YES)");
        return realOpenConnection(id, password, sshSecret, acceptedHostKey);
    };
    const keeping = Object.assign({}, mainConnection, { keepPassword: true });
    const isKeptOpened = openConnection(keeping);
    await WindowCheck.until(function () { return WindowCheck.dialogText().includes("Access denied"); }, "the question after the server refused the kept password");
    WindowCheck.pressDialogButton("Connect");
    const isOpenedAgain = await isKeptOpened;
    await WindowCheck.until(function () { return keptSaves.length == 3; }, "the given password kept");
    Backend.openConnection = realOpenConnection;
    Backend.saveConnection = realSaveConnection;
    WindowCheck.expect(isOpenedAgain && App.open.connection == keeping && keptSaves[2] === "", "A kept password the server refuses: it is asked, the answer opens the connection and is kept in its place");

    // CLOSE, with a query that runs: its tab sends no Stop of its own (the connection stops all its queries, the holder of
    // a lock after the ones that wait for it)
    const realRunQuery = Backend.runQuery;
    const realCancelQuery = Backend.cancelQuery;
    let pageStops = 0;
    Backend.runQuery = function () { return new Promise(function () { }); };
    Backend.cancelQuery = function (...params) {
        pageStops++;
        return realCancelQuery(...params);
    };
    const lastTab = openQueryTab();
    lastTab.view.editor.setValue("SELECT 1");
    lastTab.view.run();
    await WindowCheck.until(function () { return lastTab.view.isRunning; }, "the query that runs when the connection closes");
    await closeConnection();
    Backend.runQuery = realRunQuery;
    Backend.cancelQuery = realCancelQuery;
    WindowCheck.expect(App.tabs.length == 0 && !App.open, "closing the connection closes its tabs");
    WindowCheck.expect(pageStops == 0, "a query that runs gets no Stop of its tab when the connection closes: the connection stops them all in their order");
    WindowCheck.expect(WindowCheck.pageErrors.length == 0, "no error in the page" + (WindowCheck.pageErrors.length ? ": " + WindowCheck.pageErrors.join(" | ") : ""));

};

WindowCheck.watchCalls();
WindowCheck.run()
    .catch(function (error) {
        // WHY the errors of the page too: a mistake in a script shows here first as a name that is missing
        const pageErrors = WindowCheck.pageErrors.length ? " (errors of the page: " + WindowCheck.pageErrors.join(" | ") + ")" : "";
        WindowCheck.expect(false, "the check stopped: " + error + pageErrors);
    })
    .then(function () {
        window.__TAURI__.event.emit("check-done", { lines: WindowCheck.lines, failed: WindowCheck.failed });
    });
