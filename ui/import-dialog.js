/* Bismillah */

/*

import-dialog.js - Ozden DB v0.3

IMPORT: the rows of a CSV file into a table. The person chooses the file (the open dialog of the system), sees its
first rows, says if the first row holds the names and which delimiter it has, and chooses the column of the table each
value of the file goes into (by name at first). Rust writes all the rows or none (core/src/mysql_import.rs): a bad
value stops the import, and its line is said.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const IMPORT = { width: 680, previewHeight: 170, gap: 10, nameWidth: 220, mapGap: 12, doneMs: 6000 };
const DELIMITER_OPTIONS = [
    { value: ",", label: "Comma ( , )" },
    { value: ";", label: "Semicolon ( ; )" },
    { value: "\t", label: "Tab" },
    { value: "|", label: "Bar ( | )" },
];
// WHY a NUL: no column of MySQL can have it in its name, and an empty value is "nothing chosen" for a SelectBox
const SKIP_COLUMN = "\u0000";

// What is shown of a file that could not be read
const NO_PREVIEW = { delimiter: ",", header: [], rows: [] };
const UNREAD_TEXT = "The file can not be read this way. Choose its delimiter above.";
const IMPORT_WAIT_TEXT = "The file is read again. Look at its columns, then import.";
// The start of the error of a file that changed after its preview (core/src/import.rs)
const FILE_CHANGED_MARK = "CSV_CHANGED ";

const ImportDialog = {};

// The file of the person, then the dialog (a table tab: its unsaved changes are asked about first, its rows are
// loaded again after)
ImportDialog.start = async function (view) {
    if (view.hasChanges() && !await view.confirmClose()) return;
    const path = await Backend.chooseCsvFile();
    if (!path) return;
    let preview = null;
    let error = "";
    try {
        preview = await Backend.previewCsv(path, "", true);
    } catch (answer) {
        error = String(answer);
    }
    ImportDialog.open(view, path, preview, error);
};

// error: why the file could not be read with the delimiter found in it (preview is null then). WHY the dialog opens all
// the same: the delimiter and the first row are chosen in it, and the file may be read with other ones
ImportDialog.open = function (view, path, preview, error = "") {
    const state = {
        view: view,
        path: path,
        preview: preview || NO_PREVIEW,
        error: error,
        hasHeader: true,
        delimiter: (preview || NO_PREVIEW).delimiter,
        readNumber: 0,
        isReading: false,
        dialog: null,
        holder: null,
        shown: null,
        mapBoxes: [],
    };
    const fileName = path.split(/[\\/]/).pop();
    let message = "From " + fileName + ". All the rows are written, or none: a value the column can not take stops it.";
    if (!view.info.isTransactional) message = "From " + fileName + ". The table is " + view.info.engine + ": it can not take changes back, so the rows before a bad one stay written.";
    // WHY: a ROLLBACK takes back the rows of the table, not what its trigger wrote into a MyISAM table
    const keptByTriggers = view.info.keptByTriggers || [];
    if (keptByTriggers.length) message += " Its triggers write into " + keptByTriggers.join(", ") + ": what they write stays even when the import stops.";
    state.dialog = Dialog({
        styleName: STYLE_NAME,
        width: IMPORT.width,
        titleText: "Import rows into " + view.table,
        messageText: message,
        content: function () { ImportDialog.createContent(state); },
        buttons: [
            { key: "cancel", text: "Cancel", type: "secondary" },
            { key: "import", text: "Import", type: "primary", onClick: function (dialog) { return ImportDialog.run(dialog, state); } },
        ],
    });
    ImportDialog.showError(state);
    return state.dialog;
};

ImportDialog.showError = function (state) {
    state.dialog.setStatus(state.error, state.error ? "error" : "info");
};

ImportDialog.createContent = function (state) {

    // GROUP: How the file is read
    HGroup({ width: "100%", height: "auto", align: "left center", gap: IMPORT.gap * 2, clipContent: 0 });
        CheckBox({ styleName: STYLE_NAME, labelText: "The first row holds the names", checked: 1, onChange: function (self) {
            state.hasHeader = Boolean(self.checked);
            ImportDialog.readAgain(state);
        } });
        SelectBox({ width: 170, styleName: STYLE_NAME, options: DELIMITER_OPTIONS, value: state.delimiter, searchable: 0, ariaLabel: "Delimiter", onChange: function (self) {
            state.delimiter = self.value;
            ImportDialog.readAgain(state);
        } });
    endGroup();

    // GROUP: The first rows and the columns (made again when the file is read again)
    state.holder = VGroup({ width: "100%", height: "auto", align: "left top", gap: IMPORT.gap, clipContent: 0 });
    endGroup();

    ImportDialog.fill(state);

};

ImportDialog.readAgain = async function (state) {
    const number = ++state.readNumber;
    state.isReading = true;
    let preview = NO_PREVIEW;
    let error = "";
    try {
        preview = await Backend.previewCsv(state.path, state.delimiter, state.hasHeader);
    } catch (answer) {
        error = String(answer);
    }
    // WHY the number: the answer of an older choice that comes late must not cover the newer one; the dialog may be
    // closed by then
    if (number != state.readNumber || !state.dialog.isOpen()) return;
    state.isReading = false;
    state.preview = preview;
    state.error = error;
    ImportDialog.fill(state);
    ImportDialog.showError(state);
};

// The count of the values of a row of the file (the most any shown row has)
ImportDialog.countValues = function (preview) {
    let count = preview.header.length;
    preview.rows.forEach(function (row) { count = Math.max(count, row.length); });
    return count;
};

ImportDialog.nameOf = function (state, index) {
    const name = state.hasHeader ? (state.preview.header[index] || "") : "";
    return name || "Value " + (index + 1);
};

ImportDialog.fill = function (state) {
    if (state.shown) state.shown.remove();
    const count = ImportDialog.countValues(state.preview);
    state.mapBoxes = [];
    state.shown = createIn(state.holder, function () {
        // GROUP: What is shown of the file
        const group = VGroup({ width: "100%", height: "auto", align: "left top", gap: IMPORT.gap, clipContent: 0 });
            ImportDialog.createPreviewTable(state, count);
            if (count) Label({ text: "The column each value goes into", fontSize: SIZE.small, textColor: COLORS.softText });
            for (let index = 0; index < count; index++) state.mapBoxes.push(ImportDialog.createMapRow(state, index));
        endGroup();
        return group;
    });
};

ImportDialog.createPreviewTable = function (state, count) {
    const columns = [];
    for (let index = 0; index < count; index++) {
        columns.push({ key: "v" + index, title: ImportDialog.nameOf(state, index), width: "auto", minWidth: 100 });
    }
    const rows = state.preview.rows.map(function (row) {
        const cells = [];
        for (let index = 0; index < count; index++) {
            const value = row[index];
            cells.push((value === null || value === undefined) ? "NULL" : value);
        }
        return cells;
    });
    const table = DataTable({
        width: "100%",
        height: IMPORT.previewHeight,
        columns: columns,
        rowHeight: TABLE_ROW_HEIGHT,
        emptyText: state.error ? UNREAD_TEXT : "The file has no rows.",
        styleName: STYLE_NAME,
        ariaLabel: "The first rows of the file",
    });
    table.setRows(rows);
    return table;
};

// The column of the table with the same name: the one written the same, else the only one in other capitals, else
// none. WHY the same first, and only one: a table of PostgreSQL may have "sku" and "SKU", two columns
ImportDialog.findColumn = function (state, index) {
    if (!state.hasHeader) return SKIP_COLUMN;
    const name = (state.preview.header[index] || "").trim();
    const columns = state.view.info.columns;
    const same = columns.find(function (column) { return column.name == name; });
    if (same) return same.name;
    const lowerName = name.toLowerCase();
    const others = columns.filter(function (column) { return column.name.toLowerCase() == lowerName; });
    return (others.length == 1) ? others[0].name : SKIP_COLUMN;
};

// GROUP: A value of the file, and the column of the table it goes into
ImportDialog.createMapRow = function (state, index) {
    const options = [{ value: SKIP_COLUMN, label: "Not imported" }];
    state.view.info.columns.forEach(function (column) {
        options.push({ value: column.name, label: column.name, description: column.typeName });
    });
    let select = null;
    HGroup({ width: "100%", height: "auto", align: "left center", gap: IMPORT.mapGap, clipContent: 0 });
        const name = Label({ text: "", width: IMPORT.nameWidth, fontSize: SIZE.text, textColor: COLORS.text, ellipsis: 1, shrink: 0 });
        name.plainText = ImportDialog.nameOf(state, index);
        select = SelectBox({ width: "auto", grow: 1, styleName: STYLE_NAME, options: options, value: ImportDialog.findColumn(state, index), searchable: "auto", ariaLabel: "The column of " + ImportDialog.nameOf(state, index) });
    endGroup();
    return select;
};

ImportDialog.run = async function (dialog, state) {
    if (state.error) {
        ImportDialog.showError(state);
        return false;
    }
    // WHY: the columns shown are the ones of the last choice of the delimiter and the first row
    if (state.isReading) {
        dialog.setStatus(IMPORT_WAIT_TEXT, "info");
        return false;
    }
    const view = state.view;
    const handle = App.open.handle;
    const columns = state.mapBoxes.map(function (select) { return (select.value == SKIP_COLUMN) ? null : select.value; });
    const request = {
        database: view.database,
        table: view.table,
        options: { delimiter: state.delimiter, hasHeader: state.hasHeader },
        columns: columns,
        firstRow: state.hasHeader ? state.preview.header : (state.preview.rows[0] || null),
    };
    let count = 0;
    try {
        count = await Backend.importCsv(handle, request, state.path);
    } catch (error) {
        if (String(error).startsWith(FILE_CHANGED_MARK)) return ImportDialog.showChangedFile(state, String(error));
        dialog.setStatus(String(error), "error");
        // WHY loaded again: a table that can not take changes back may hold the rows before the bad one
        if (!view.info.isTransactional && isOpenHandle(handle)) TableTab.forgetChangesAndLoad(view);
        return false;
    }
    if (!isOpenHandle(handle)) return true;
    setStatus("Imported " + formatCount(count) + (count == 1 ? " row" : " rows") + " into " + view.table, "success", IMPORT.doneMs);
    TableTab.forgetChangesAndLoad(view);
    return true;
};

// The file is not the one of the preview any more (its columns moved): its first rows now, and why nothing was imported
ImportDialog.showChangedFile = async function (state, error) {
    await ImportDialog.readAgain(state);
    if (!state.error && state.dialog.isOpen()) state.dialog.setStatus(error.slice(FILE_CHANGED_MARK.length), "error");
    return false;
};
