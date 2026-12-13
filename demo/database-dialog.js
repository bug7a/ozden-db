/* Bismillah */

/*

database-dialog.js - Ozden DB v0.4

A NEW DATABASE AND THE END OF ONE (PostgreSQL: a schema of the database of the connection). Both stand on the dialog of
the structure (SchemaDialog.open): the statement Rust wrote is shown before it runs. Before a drop the window says what
goes with the database (its tables, its rows), and its name is written by hand. What may not be dropped is refused in
Rust (databases.rs of the core): this window only shows why. A SQLite database is a file: neither is offered for it.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const DATABASE_NAME_MAX = { mysql: 64, postgres: 63 };
const COUNT_STEP_MS = 1000;

const DatabaseDialog = {};

// "database", or "schema" for PostgreSQL
DatabaseDialog.word = function () {
    return SchemaDialog.isPostgres() ? "schema" : "database";
};

// A SQLite database is a file of its own: a new one is made in the dialog of a new connection
DatabaseDialog.isOffered = function () {
    return Boolean(App.open) && !SchemaDialog.isSqlite();
};

DatabaseDialog.create = function () {
    const word = DatabaseDialog.word();
    SchemaDialog.open({
        database: "",
        width: SCHEMA.smallWidth,
        titleText: "New " + word,
        confirmText: "Make",
        createFields: function (fields, onEdit) {
            fields.name = SchemaDialog.createField("Name", "", { maxLength: DATABASE_NAME_MAX[App.open.connection.kind], onChange: onEdit });
        },
        readChange: function (fields) {
            const name = fields.name.getValue().trim();
            if (!name) return { error: "Write the name of the " + word + "." };
            return { database: name, change: "create" };
        },
        getStatement: DatabaseDialog.getStatement,
        runStatement: DatabaseDialog.runStatement,
        onDone: function (read) { onDatabaseMade(read.database); },
    });
};

// WHY its name is written, as for a table: everything in it goes at once, and it can not be taken back
DatabaseDialog.drop = async function (database) {
    if (!await DatabaseDialog.askAboutChanges(database)) return;
    const word = DatabaseDialog.word();
    let lockedReason = "";
    SchemaDialog.open({
        database: database,
        width: SCHEMA.smallWidth,
        titleText: "Drop the " + word + " " + database + "?",
        messageText: "Everything in it is lost. It can not be undone.",
        confirmText: "Drop the " + word,
        danger: 1,
        createFields: function (fields, onEdit) {
            fields.content = DatabaseDialog.createContentNote(database, function (content) {
                if (!content.lockedReason) return;
                lockedReason = content.lockedReason;
                lnkExport.visible = 0;
                fields.name.visible = 0;
                fields.sql.visible = 0;
                fields.dialog.getButton("run").setEnabled(0);
            });
            const lnkExport = createTextLink("Export it first…", function () {
                fields.dialog.close();
                DatabaseExport.open(database);
            });
            fields.name = SchemaDialog.createField("Write its name to drop it", "", { placeholder: database, onChange: onEdit });
        },
        readChange: function (fields) {
            if (lockedReason) return { error: lockedReason };
            if (fields.name.getValue() != database) return { error: "Write the name of the " + word + " to drop it: " + database };
            return { database: database, change: "drop" };
        },
        getStatement: DatabaseDialog.getStatement,
        runStatement: DatabaseDialog.runStatement,
        onDone: function () { onDatabaseDropped(database); },
        // WHY: MariaDB drops the tables one by one, so a drop that failed half way leaves fewer of them
        onFailed: function () { loadTables(database); },
    });
};

DatabaseDialog.getStatement = function (handle, read) {
    return Backend.databaseSql(handle, read.database, read.change);
};

DatabaseDialog.runStatement = function (handle, read) {
    return Backend.changeDatabase(handle, read.database, read.change);
};

// WHY: the tabs of its tables close with it, so their unsaved changes are asked about first
DatabaseDialog.askAboutChanges = async function (database) {
    const changed = findDatabaseTabs(database).filter(function (tab) { return tab.kind == "table" && tab.view.hasChanges(); });
    if (changed.length == 0) return true;
    return confirmDiscard(countChanges(changed));
};

// *** WHAT GOES WITH IT: counted while the window is open already (a count of many rows takes a while)

DatabaseDialog.createContentNote = function (database, onRead) {
    const note = Label({ width: "100%", height: "auto", fontSize: SIZE.text, textColor: COLORS.text, plainText: "Counting what is in it…", selectable: 1 });
    note.css = { whiteSpace: "normal", lineHeight: "1.4" };
    const startedAt = Date.now();
    const stopClock = note.every(COUNT_STEP_MS, function () {
        note.plainText = "Counting what is in it… " + Math.round((Date.now() - startedAt) / COUNT_STEP_MS) + " s";
    });
    const handle = App.open.handle;
    Backend.databaseContent(handle, database).then(function (content) {
        if (note.isRemoved || !isOpenHandle(handle)) return;
        stopClock();
        note.plainText = content.lockedReason || DatabaseDialog.describeContent(content);
        onRead(content);
    }, function (error) {
        if (note.isRemoved) return;
        stopClock();
        note.plainText = "What is in it could not be counted: " + error;
    });
    return note;
};

// Ex: "12 tables, 3 views, more than 5,000,000 rows and 2 triggers go with it."
DatabaseDialog.describeContent = function (content) {
    const parts = [];
    const add = function (count, name, start = "") {
        parts.push(start + formatCount(count) + " " + name + (count == 1 ? "" : "s"));
    };
    if (content.tables) add(content.tables, "table");
    if (content.views) add(content.views, "view");
    if (content.tables) add(content.rows, "row", content.hasMoreRows ? "more than " : "");
    const all = parts.concat(content.others);
    if (!all.length) return "It is empty.";
    const last = all.pop();
    return (all.length ? all.join(", ") + " and " + last : last) + " go with it.";
};
