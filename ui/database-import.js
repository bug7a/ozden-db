/* Bismillah */

/*

database-import.js - Ozden DB v0.4

A FILE OF "EXPORT THE DATABASE" READ BACK. The person chooses the file, it says what it is, and this window asks where it
goes: a file with the structure into a new database (PostgreSQL: a schema; SQLite: a new file, opened at the end), a file
of only the rows into the tables of a database that is there. Nothing that is there is written over, and an error or a Stop
leaves nothing (restore.rs of the core does the work). WorkDialog shows how far it is.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const DATABASE_IMPORT = { searchFrom: 12, doneMs: 6000 };
const STOPPED_TEXT = "It was stopped."; // a work that was stopped (dump.rs); the sentences after it: what it left
const IMPORT_NOTES = {
    database: "Everything in the file is made in it. An error, or Stop, removes it again.",
    trust: "The functions and triggers of a file run with the rights of this connection: import only a file you trust.",
    file: "It goes into a new SQLite file: you choose where, and it opens at the end.",
    rows: "They go into the tables of the same names, with the same columns: all of them, or none. The triggers of the tables run for them.",
};

const DatabaseImport = {};

DatabaseImport.start = async function () {
    const handle = App.open.handle;
    let path = null;
    let file = null;
    try {
        path = await Backend.chooseDatabaseFile();
        if (!path) return;
        file = await Backend.readDatabaseFile(path);
    } catch (error) {
        DatabaseImport.sayNotTaken(String(error));
        return;
    }
    if (!isOpenHandle(handle)) return;
    const choice = { handle: handle, path: path, file: file, target: DatabaseImport.findTarget(file) };
    const refusal = DatabaseImport.describeRefusal(choice);
    if (refusal) DatabaseImport.sayNotTaken(refusal);
    else DatabaseImport.open(choice);
};

// "database": a new one, "file": a new SQLite file, "rows": the tables that are there
DatabaseImport.findTarget = function (file) {
    if (file.content == "rows") return "rows";
    return (file.kind == "sqlite") ? "file" : "database";
};

// A new SQLite file needs no connection; the others need one of the kind of the file
DatabaseImport.describeRefusal = function (choice) {
    const kind = App.open.connection.kind;
    if (choice.target == "file" || choice.file.kind == kind) return "";
    const ofFile = ConnectionDialog.kindName(choice.file.kind);
    return "It is of a " + ofFile + " database, and the open connection is " + ConnectionDialog.kindName(kind) + ". Open a connection of " + ofFile + ", then import it there.";
};

DatabaseImport.sayNotTaken = function (text) {
    Dialog.alert({ styleName: STYLE_NAME, titleText: "The file can not be imported", messageText: text });
};

// *** WHERE IT GOES

DatabaseImport.open = function (choice) {
    choice.dialog = Dialog({
        styleName: STYLE_NAME,
        width: DATABASE_EXPORT.width,
        titleText: "Import " + choice.file.name,
        messageText: DatabaseImport.describeFile(choice),
        content: function () { DatabaseImport.createContent(choice); },
        buttons: [
            { key: "cancel", text: "Cancel", type: "secondary" },
            { key: "import", text: (choice.target == "file") ? "Import…" : "Import", type: "primary", onClick: function () { return DatabaseImport.confirm(choice); } },
        ],
    });
};

// Ex: "shop-2026-12-12.sql: 6 tables, 10,329 rows, from shop (MySQL 8.4.11)."
DatabaseImport.describeFile = function (choice) {
    const file = choice.file;
    return DatabaseExport.fileNameOf(choice.path) + ": " + DatabaseImport.describeCounts(file.content, file.tables, file.rows) + ", from " + file.source + ".";
};

DatabaseImport.describeCounts = function (content, tableCount, rowCount) {
    const tables = DatabaseExport.describeCount(tableCount, "table");
    const rows = DatabaseExport.describeCount(rowCount, "row");
    if (content == "structure") return tables + ", only the structure";
    if (content == "rows") return "only the rows of " + tables + ", " + rows;
    return tables + ", " + rows;
};

DatabaseImport.createContent = function (choice) {
    if (choice.target == "database") DatabaseImport.createNameField(choice);
    if (choice.target == "rows") DatabaseImport.createDatabaseSelect(choice);
    DatabaseImport.createNote(IMPORT_NOTES[choice.target]);
    if (choice.target == "database") DatabaseImport.createNote(IMPORT_NOTES.trust);
};

DatabaseImport.createNote = function (text) {
    const note = Label({ width: "100%", height: "auto", fontSize: SIZE.small, textColor: COLORS.softText, plainText: text });
    note.css = { whiteSpace: "normal", lineHeight: "1.4" };
};

DatabaseImport.createNameField = function (choice) {
    choice.nameField = SchemaDialog.createField("Name of the new " + DatabaseDialog.word(), DatabaseImport.findFreeName(choice.file.name), {
        maxLength: DATABASE_NAME_MAX[choice.file.kind],
        onChange: function () { if (choice.dialog) choice.dialog.setStatus(""); },
    });
};

// Ex: "shop", "shop_2" when there is a shop
DatabaseImport.findFreeName = function (name) {
    let free = name;
    for (let number = 2; DatabaseImport.isTaken(free); number++) free = name + "_" + number;
    return free;
};

// WHY in small letters: a server on a Mac or on Windows takes "Shop" for "shop"
DatabaseImport.isTaken = function (name) {
    return App.databases.some(function (other) { return other.toLowerCase() == name.toLowerCase(); });
};

// A SQLite file has one database: there is nothing to choose
DatabaseImport.createDatabaseSelect = function (choice) {
    const hasSameName = App.databases.includes(choice.file.name);
    choice.database = hasSameName ? choice.file.name : getChosenDatabase() || App.databases[0] || "";
    if (App.databases.length < 2) return;
    SchemaDialog.createSelect("The " + DatabaseDialog.word() + " they go into", "100%", {
        options: App.databases.map(function (name) { return { value: name, label: name }; }),
        value: choice.database,
        searchable: (App.databases.length >= DATABASE_IMPORT.searchFrom) ? 1 : 0,
        onChange: function (self) { choice.database = self.value; },
    });
};

// The answer: true closes the dialog (the work has its own window)
DatabaseImport.confirm = async function (choice) {
    if (choice.target == "file") {
        choice.newPath = await Backend.chooseNewSqliteFile(choice.file.name);
        if (!choice.newPath) return false;
    }
    if (choice.target == "database") {
        choice.database = choice.nameField.getValue().trim();
        const error = DatabaseImport.findNameError(choice.database);
        if (error) {
            choice.dialog.setStatus(error, "error");
            return false;
        }
    }
    DatabaseImport.run(choice);
    return true;
};

DatabaseImport.findNameError = function (name) {
    const word = DatabaseDialog.word();
    if (!name) return "Write the name of the new " + word + ".";
    if (DatabaseImport.isTaken(name)) return "There is a " + word + " " + name + " already: choose another name.";
    return "";
};

// *** THE WORK

DatabaseImport.run = async function (choice) {
    const isNewFile = (choice.target == "file");
    const result = await WorkDialog.run({
        titleText: "Importing " + choice.file.name,
        name: "The import",
        handle: isNewFile ? null : choice.handle,
        start: function (key) {
            if (isNewFile) return Backend.importToSqliteFile(choice.path, choice.newPath, key);
            return Backend.importDatabase(choice.handle, choice.database, choice.path, key);
        },
        describe: DatabaseImport.describeState,
    });
    if (result.error !== undefined) {
        DatabaseImport.sayFailed(result);
        return;
    }
    await DatabaseImport.showInTree(choice, result.answer);
    DatabaseImport.sayDone(choice, result.answer);
};

// Ex: "Checking the file… 45 %", "Writing orders… 12,000 rows · 45 %"
DatabaseImport.describeState = function (state) {
    if (!state || !state.step) return "Checking the file…" + (state && state.percent ? " " + state.percent + " %" : "");
    return "Writing " + state.step + "… " + DatabaseExport.describeCount(state.rows, "row") + " · " + state.percent + " %";
};

DatabaseImport.sayFailed = function (result) {
    if (result.isStopped && result.error == STOPPED_TEXT) {
        setStatus("Stopped: nothing is imported", "info", DATABASE_IMPORT.doneMs);
        return;
    }
    const titleText = result.error.startsWith(STOPPED_TEXT) ? "The import was stopped" : "The import failed";
    Dialog.alert({ styleName: STYLE_NAME, titleText: titleText, messageText: result.error });
};

DatabaseImport.showInTree = async function (choice, imported) {
    if (choice.target == "file") {
        await openFileConnection(choice.newPath, DatabaseExport.fileNameOf(choice.newPath));
        return;
    }
    if (!isOpenHandle(choice.handle)) return;
    if (choice.target == "database") {
        await onDatabaseMade(choice.database);
        return;
    }
    // The open tables with new rows; one with unsaved changes stays as it is
    const names = imported.tables.map(function (table) { return table.name; });
    findDatabaseTabs(choice.database).forEach(function (tab) {
        if (tab.kind == "table" && names.includes(tab.view.table) && !tab.view.hasChanges()) tab.view.refresh();
    });
};

// imported: { tables: [{ name, rows }], notes: [a sentence] }
DatabaseImport.sayDone = function (choice, imported) {
    const content = choice.file.content;
    const rowCount = imported.tables.reduce(function (sum, table) { return sum + table.rows; }, 0);
    const place = (choice.target == "file") ? DatabaseExport.fileNameOf(choice.newPath) : choice.database;
    setStatus("Imported into " + place, "success", DATABASE_IMPORT.doneMs);
    Dialog({
        styleName: STYLE_NAME,
        width: DATABASE_EXPORT.width,
        titleText: "Imported " + choice.file.name,
        messageText: "Into " + place + ": " + DatabaseImport.describeCounts(content, imported.tables.length, rowCount) + ".",
        content: function () {
            if (content != "structure" && imported.tables.length) DatabaseExport.createRowCounts(imported.tables);
            if (imported.notes.length) DatabaseExport.createNotes(imported.notes);
        },
        buttons: [{ key: "close", text: "Close", type: "primary" }],
    });
};
