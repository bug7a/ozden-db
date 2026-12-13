/* Bismillah */

/*

database-export.js - Ozden DB v0.4

A WHOLE DATABASE INTO A FILE (PostgreSQL: a schema): what goes into it (the structure, the rows, both; SQLite: the file
itself, copied) and of which tables. Rust writes the file (dump.rs of the core), all of it from one moment of the
database; WorkDialog shows how far it is. At the end the window says the rows of each table, and what is not in the file.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const DATABASE_EXPORT = { width: 460, rowGap: 12, listGap: 4, rowHeight: 28, listRowGap: 2, listPadding: 4, shownRows: 7, searchFrom: 12, titleRowHeight: 30, rowsWidth: 120, doneMs: 6000 };
// fileWord: the word of the file name, after the name of the database
const EXPORT_CONTENTS = [
    { value: "all", label: "Structure and rows", description: "Everything an import needs to make it again", fileWord: "" },
    { value: "structure", label: "Only the structure", description: "The tables, the views and the rest, without a row", fileWord: "structure" },
    { value: "rows", label: "Only the rows", description: "For a database that has the tables already", fileWord: "rows" },
];
const COPY_VALUE = "copy";
const EXPORT_COPY_CONTENT = { value: COPY_VALUE, label: "A copy of the file", description: "The whole SQLite file, as it is now", fileWord: "" };
// What goes into the file with the chosen tables
const EXPORT_NOTES = {
    all: {
        mysql: "The triggers of the chosen tables go with them, and the functions, procedures and events of the database.",
        postgres: "The indexes and triggers of the chosen tables go with them, and the types, functions and sequences of the schema.",
        sqlite: "The indexes and triggers of the chosen tables go with them.",
    },
    rows: "INSERT statements: the tables must be there already when the file is read in.",
    copy: "Everything in the file as it is now, also while another program writes to it: the fastest way to keep a whole SQLite database.",
};
const FILE_NAME_FORBIDDEN = /[\\/:*?"<>|\u0000-\u001f]/g;

const DatabaseExport = {};

DatabaseExport.open = async function (database) {
    const handle = App.open.handle;
    let items = [];
    try {
        items = await Backend.treeChildren(handle, [database]);
    } catch (error) {
        showError(error);
        return;
    }
    if (!isOpenHandle(handle)) return;
    const choice = {
        handle: handle,
        kind: App.open.connection.kind,
        database: database,
        content: EXPORT_CONTENTS[0].value,
        items: items, // [{ name, kind }]: the tables and the views
        chosen: new Set(items.map(function (item) { return item.name; })),
        searchText: "",
    };
    choice.dialog = Dialog({
        styleName: STYLE_NAME,
        width: DATABASE_EXPORT.width,
        titleText: "Export " + DatabaseExport.describeSource(choice),
        content: function () { DatabaseExport.createContent(choice); },
        buttons: [
            { key: "cancel", text: "Cancel", type: "secondary" },
            { key: "export", text: "Export…", type: "primary", onClick: function () { return DatabaseExport.start(choice); } },
        ],
    });
    DatabaseExport.showContent(choice);
};

// The only database of a SQLite file is "main": the name of the file says more
DatabaseExport.nameOf = function (choice) {
    if (choice.kind != "sqlite") return choice.database;
    const fileName = App.open.connection.file.split(/[\\/]/).pop();
    return fileName.replace(/\.(sqlite3?|db3?)$/i, "");
};

// Ex: "the schema public", "shop.sqlite"
DatabaseExport.describeSource = function (choice) {
    if (choice.kind == "sqlite") return App.open.connection.file.split(/[\\/]/).pop();
    return "the " + DatabaseDialog.word() + " " + choice.database;
};

// *** THE CHOICES

DatabaseExport.createContent = function (choice) {

    const contents = (choice.kind == "sqlite") ? EXPORT_CONTENTS.concat([EXPORT_COPY_CONTENT]) : EXPORT_CONTENTS;
    SchemaDialog.createSelect("What goes into the file", "100%", {
        options: contents,
        value: choice.content,
        onChange: function (self) {
            choice.content = self.value;
            DatabaseExport.showContent(choice);
        },
    });

    // GROUP: The tables
    choice.tablesGroup = VGroup({ width: "100%", height: "auto", align: "left top", gap: DATABASE_EXPORT.listGap, clipContent: 0 });
        // GROUP: How many are chosen, all or none at once
        HGroup({ width: "100%", height: "auto", align: "left center", clipContent: 0 });
            choice.lblCount = Label({ width: 1, grow: 1, fontSize: SIZE.small, textColor: COLORS.softText, ellipsis: 1 });
            choice.lnkAll = createTextLink("", function () { DatabaseExport.chooseAll(choice); });
        endGroup();
        if (choice.items.length >= DATABASE_EXPORT.searchFrom) DatabaseExport.createSearch(choice);
        DatabaseExport.createList(choice);
    endGroup();

    // LABEL: What else goes into the file
    choice.lblNote = Label({ width: "100%", height: "auto", fontSize: SIZE.small, textColor: COLORS.softText });
    choice.lblNote.css = { whiteSpace: "normal", lineHeight: "1.4" };

};

DatabaseExport.createSearch = function (choice) {
    SearchInput({
        width: "100%",
        styleName: STYLE_NAME,
        placeholder: "Search the tables",
        onChange: function (self) {
            choice.searchText = self.value.trim().toLowerCase();
            choice.list.setItemFilter(function (item) { return DatabaseExport.isFound(choice, item); });
            DatabaseExport.paintCount(choice);
        },
    });
};

DatabaseExport.createList = function (choice) {
    const rowCount = Math.max(1, Math.min(choice.items.length, DATABASE_EXPORT.shownRows));
    const rowsHeight = rowCount * (DATABASE_EXPORT.rowHeight + DATABASE_EXPORT.listRowGap) - DATABASE_EXPORT.listRowGap;
    choice.list = ItemList({
        width: "100%",
        height: rowsHeight + 2 * (DATABASE_EXPORT.listPadding + SIZE.line),
        styleName: STYLE_NAME,
        // WHY no line of its own around a chosen row: its check mark says it
        style: { box: { padding: DATABASE_EXPORT.listPadding }, row: { height: DATABASE_EXPORT.rowHeight }, selected: { borderColor: "transparent" }, check: { visible: 0 } },
        selection: "multiple",
        scrollToSelected: 0,
        items: [],
        emptyText: "No tables",
        noResultText: "No table has this text",
        ariaLabel: "The tables of the file",
        createItemView: function (item, row) { DatabaseExport.createRow(choice, item, row); },
        onChange: function (self, items) { DatabaseExport.onChosen(choice, items); },
    });
};

// GROUP: The check mark, the icon and the name
DatabaseExport.createRow = function (choice, item, row) {
    row.checkMark = createCheckMark(choice.chosen.has(item.key));
    const icon = Icon({ width: SIZE.iconSize, height: SIZE.iconSize, shrink: 0 });
    icon.load(lineIcon(item.kind == "view" ? "view" : "table", COLORS.icon));
    Label({ plainText: item.key, width: 1, grow: 1, fontSize: SIZE.text, textColor: COLORS.text, ellipsis: 1 });
};

// The tables the content can have: a view has no rows of its own
DatabaseExport.itemsOf = function (choice) {
    if (choice.content != "rows") return choice.items;
    return choice.items.filter(function (item) { return item.kind != "view"; });
};

DatabaseExport.isFound = function (choice, item) {
    return item.key.toLowerCase().includes(choice.searchText);
};

DatabaseExport.namesChosen = function (choice) {
    const names = DatabaseExport.itemsOf(choice).map(function (item) { return item.name; });
    return names.filter(function (name) { return choice.chosen.has(name); });
};

DatabaseExport.showContent = function (choice) {
    const isCopy = (choice.content == COPY_VALUE);
    choice.tablesGroup.visible = isCopy ? 0 : 1;
    const note = EXPORT_NOTES[choice.content] || EXPORT_NOTES.all;
    choice.lblNote.plainText = note[choice.kind] || note;
    choice.dialog.setStatus("");
    if (isCopy) return;
    choice.list.setItems(DatabaseExport.itemsOf(choice).map(function (item) { return { key: item.name, kind: item.kind }; }));
    choice.list.setSelected(DatabaseExport.namesChosen(choice), 1);
    DatabaseExport.paintCount(choice);
};

// items: the rows of the list that are checked now. A view chosen before stays chosen while only the rows are shown
DatabaseExport.onChosen = function (choice, items) {
    const checked = new Set(items.map(function (item) { return item.key; }));
    choice.list.getItems().forEach(function (item) {
        const isOn = checked.has(item.key);
        if (isOn) choice.chosen.add(item.key);
        else choice.chosen.delete(item.key);
        choice.list.getRow(item.key).checkMark.setOn(isOn);
    });
    choice.dialog.setStatus("");
    DatabaseExport.paintCount(choice);
};

// The rows the search leaves: "Choose all" is about what is seen
DatabaseExport.getFoundKeys = function (choice) {
    const found = choice.list.getItems().filter(function (item) { return DatabaseExport.isFound(choice, item); });
    return found.map(function (item) { return item.key; });
};

DatabaseExport.areAllFoundChosen = function (choice) {
    return DatabaseExport.getFoundKeys(choice).every(function (key) { return choice.chosen.has(key); });
};

DatabaseExport.chooseAll = function (choice) {
    const found = DatabaseExport.getFoundKeys(choice);
    const others = choice.list.getSelectedKeys().filter(function (key) { return !found.includes(key); });
    choice.list.setSelected(DatabaseExport.areAllFoundChosen(choice) ? others : others.concat(found));
};

// Ex: "Tables and views: all 12", "Tables: 3 of 12"
DatabaseExport.paintCount = function (choice) {
    const all = choice.list.getItems();
    const chosenCount = DatabaseExport.namesChosen(choice).length;
    const hasViews = all.some(function (item) { return item.kind == "view"; });
    const count = (chosenCount == all.length) ? "all " + formatCount(all.length) : formatCount(chosenCount) + " of " + formatCount(all.length);
    choice.lblCount.plainText = (hasViews ? "Tables and views" : "Tables") + (all.length ? ": " + count : "");
    const foundCount = DatabaseExport.getFoundKeys(choice).length;
    choice.lnkAll.visible = foundCount ? 1 : 0;
    choice.lnkAll.plainText = DatabaseExport.areAllFoundChosen(choice) ? "Choose none" : "Choose all";
};

// *** THE FILE

// Ex: "shop-2026-12-12.sql", "shop-rows-2026-12-12.sql": the day of the computer, so the files stand in their order
DatabaseExport.makeFileName = function (choice) {
    const now = new Date();
    const day = [now.getFullYear(), basic.twoDigitFormat(now.getMonth() + 1), basic.twoDigitFormat(now.getDate())].join("-");
    const content = EXPORT_CONTENTS.find(function (item) { return item.value == choice.content; }) || EXPORT_COPY_CONTENT;
    const name = DatabaseExport.nameOf(choice).replace(FILE_NAME_FORBIDDEN, "_");
    const extension = (choice.content == COPY_VALUE) ? "sqlite" : "sql";
    return [name, content.fileWord, day].filter(Boolean).join("-") + "." + extension;
};

// The answer: true closes the dialog of the choices (the work has its own window)
DatabaseExport.start = async function (choice) {
    const isCopy = (choice.content == COPY_VALUE);
    const items = DatabaseExport.itemsOf(choice);
    const names = DatabaseExport.namesChosen(choice);
    if (!isCopy && items.length && !names.length) {
        choice.dialog.setStatus("Choose at least one table.", "error");
        return false;
    }
    const path = await Backend.chooseSaveFile(DatabaseExport.makeFileName(choice), isCopy ? "sqlite" : "sql");
    if (!path) return false;
    if (isCopy) DatabaseExport.copy(choice, path);
    else DatabaseExport.write(choice, path, (names.length == items.length) ? null : names);
    return true;
};

// tables: the names, null for all of them
DatabaseExport.write = async function (choice, path, tables) {
    const request = { database: choice.database, content: choice.content, tables: tables };
    const result = await WorkDialog.run({
        titleText: "Exporting " + DatabaseExport.describeSource(choice),
        name: "The export",
        handle: choice.handle,
        start: function (key) { return Backend.exportDatabase(choice.handle, request, path, key); },
        describe: function (state) {
            if (!state || !state.step) return "Reading the structure…";
            return "Writing " + state.step + "…" + (state.rows ? " " + DatabaseExport.describeCount(state.rows, "row") : "");
        },
    });
    if (DatabaseExport.sayFailed(result, "The export failed")) return;
    DatabaseExport.sayDone(choice, path, result.answer);
};

DatabaseExport.copy = async function (choice, path) {
    const result = await WorkDialog.run({
        titleText: "Copying " + DatabaseExport.describeSource(choice),
        name: "The copy",
        handle: choice.handle,
        start: function (key) { return Backend.copyDatabase(choice.handle, path, key); },
        describe: function (state) { return "Copying the file…" + (state && state.percent ? " " + state.percent + " %" : ""); },
    });
    if (DatabaseExport.sayFailed(result, "The copy failed")) return;
    setStatus("Copied to " + DatabaseExport.fileNameOf(path), "success", DATABASE_EXPORT.doneMs);
};

// Returns whether the work has no answer
DatabaseExport.sayFailed = function (result, titleText) {
    if (result.isStopped) {
        setStatus("Stopped: no file was written", "info", DATABASE_EXPORT.doneMs);
        return true;
    }
    if (result.error === undefined) return false;
    Dialog.alert({ styleName: STYLE_NAME, titleText: titleText, messageText: result.error + "\n\nNo file was written." });
    return true;
};

DatabaseExport.fileNameOf = function (path) {
    return path.split(/[\\/]/).pop();
};

DatabaseExport.describeCount = function (count, name) {
    return formatCount(count) + " " + name + (count == 1 ? "" : "s");
};

// *** WHAT WAS WRITTEN

// exported: { tables: [{ name, rows }], notes: [a sentence] }
DatabaseExport.sayDone = function (choice, path, exported) {
    const hasRows = (choice.content != "structure");
    const rowCount = exported.tables.reduce(function (sum, table) { return sum + table.rows; }, 0);
    const what = DatabaseExport.describeCount(exported.tables.length, "table") + (hasRows ? ", " + DatabaseExport.describeCount(rowCount, "row") : ", only the structure");
    setStatus("Exported to " + DatabaseExport.fileNameOf(path), "success", DATABASE_EXPORT.doneMs);
    Dialog({
        styleName: STYLE_NAME,
        width: DATABASE_EXPORT.width,
        titleText: "Exported " + DatabaseExport.describeSource(choice),
        messageText: DatabaseExport.fileNameOf(path) + ": " + what + ".",
        content: function () {
            if (hasRows && exported.tables.length) DatabaseExport.createRowCounts(exported.tables);
            if (exported.notes.length) DatabaseExport.createNotes(exported.notes);
        },
        buttons: [{ key: "close", text: "Close", type: "primary" }],
    });
};

DatabaseExport.createRowCounts = function (tables) {
    const rowCount = Math.min(tables.length, DATABASE_EXPORT.shownRows);
    return DataTable({
        width: "100%",
        height: DATABASE_EXPORT.titleRowHeight + rowCount * TABLE_ROW_HEIGHT + 2 * SIZE.line,
        styleName: STYLE_NAME,
        rowHeight: TABLE_ROW_HEIGHT,
        idKey: "name",
        columns: [
            { key: "name", title: "Table", sortable: 1 },
            { key: "rows", title: "Rows", type: "number", width: DATABASE_EXPORT.rowsWidth, align: "right", sortable: 1 },
        ],
        rows: tables,
        paintCell: function (cell, value) { if (typeof value == "number") cell.label.plainText = formatCount(value); },
        ariaLabel: "The rows of each table",
    });
};

// What is not in the file, and what to know of it: one sentence a line
DatabaseExport.createNotes = function (notes) {
    VGroup({ width: "100%", height: "auto", align: "left top", gap: DATABASE_EXPORT.listGap, clipContent: 0 });
        Label({ text: "Good to know", fontSize: SIZE.small, textColor: COLORS.softText });
        notes.forEach(function (note) {
            const label = Label({ plainText: note, width: "100%", height: "auto", fontSize: SIZE.text, textColor: COLORS.text, selectable: 1 });
            label.css = { whiteSpace: "normal", lineHeight: "1.4", overflowWrap: "anywhere" };
        });
    endGroup();
};
