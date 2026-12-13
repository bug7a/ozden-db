/* Bismillah */

/*

model.js - Ozden DB v0.4

RANDOM USER, WHAT SHOULD BE: the rows a person sees and the changes they made and did not save, kept without a line of
the app's code; run.js compares it with the screen and with the table after every act. The values are texts or null, as
the server writes them; undefined is a value a new row does not have yet.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const PAGE_SIZE = 8;

// form: how a written text is read. newText: what a new row shows for a value not given
const OTHER_COLUMNS = [
    { name: "name", form: "text", isNullable: true, newText: "NULL" },
    { name: "note", form: "text", isNullable: false, newText: "required" },
    { name: "amount", form: "decimal", isNullable: true, newText: "NULL" },
    { name: "born", form: "date", isNullable: true, newText: "NULL" },
    { name: "qty", form: "integer", isNullable: false, newText: "DEFAULT", defaultValue: "0" },
];

const TABLES = {
    person: [{ name: "id", form: "integer", isNullable: false, newText: "auto", isKey: true }].concat(OTHER_COLUMNS),
    place: [{ name: "code", form: "text", isNullable: false, newText: "required", isKey: true }].concat(OTHER_COLUMNS),
};

// Conditions with the same meaning on the three kinds
const FILTERS = [
    { sql: "", test: function () { return true; } },
    { sql: "qty > 4", test: function (row) { return Number(row.qty) > 4; } },
    { sql: "name IS NULL", test: function (row) { return row.name === null; } },
    { sql: "amount >= 10", test: function (row) { return row.amount !== null && Number(row.amount) >= 10; } },
];

const NUMBER = /^-?\d+(\.\d+)?(e\d+)?$/;

// The same value: 7.5 and 7.50 are one number (a date of SQLite may be one), two texts are the same letter by letter
const isSameValue = function (column, a, b) {
    if (a === null || b === null || a === undefined || b === undefined) return a === b;
    const isNumber = (column.form == "decimal") || (column.form == "integer") || (column.form == "date" && NUMBER.test(a) && NUMBER.test(b));
    if (isNumber) return Number(a) == Number(b);
    return String(a) === String(b);
};

const isSameRow = function (columns, a, b) {
    return columns.every(function (column) { return isSameValue(column, a[column.name], b[column.name]); });
};

// A text written into a cell: { value } or { isRefused: true }. SQLite takes a number as a date (its seconds or days)
const readTyped = function (column, text, kindName) {
    if (column.form == "text") return { value: text };
    const clean = text.trim();
    if (clean == "") return column.isNullable ? { value: null } : { isRefused: true };
    if (column.form == "date" && kindName == "sqlite" && NUMBER.test(clean)) return { value: clean };
    // (1e5 is a number of any column of SQLite; a DECIMAL of a server wants its digits)
    if (column.form == "decimal" && kindName == "sqlite" && /^-?\d{1,6}e\d$/.test(clean)) return { value: clean };
    const patterns = { decimal: /^-?\d{1,6}(\.\d{1,2})?$/, integer: /^-?\d{1,6}$/, date: /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|1\d|2[0-8])$/ };
    return patterns[column.form].test(clean) ? { value: clean } : { isRefused: true };
};

const makeModel = function (table, kindName) {

    const columns = TABLES[table];
    const model = {
        table: table,
        columns: columns,
        key: columns[0].name,
        rows: [], // the rows of the page as they were read: { name: value }
        filter: FILTERS[0],
        sort: null, // { column, isDescending }
        offset: 0,
        total: 0,
        // What Save would write; an undo step is the one before it
        pending: { cells: [], added: [], deleted: [] }, // cells: [{ row, column, value }]; a row: its number; a new one: PAGE_SIZE and more
        undo: [],
        redo: [],
        lastNew: PAGE_SIZE * 100,
        doubt: null, // the last Save had no answer: { isWritten } (the person does not know it)
        isWritten: false, // the last Save is written, and its rows did not come again yet
        shownWith: null, // what the rows shown were read with: { filter, sort, offset } (Stop goes back to it)
        isEmptied: false, // the rows went from the grid: they were saved and could not be read again
        editor: null, // { row, column, text }: a field open over a cell, with what is written in it
    };

    const isNew = function (row) {
        return model.pending.added.includes(row);
    };

    model.findCell = function (row, name) {
        return model.pending.cells.find(function (cell) { return cell.row == row && cell.column == name; }) || null;
    };

    // Only the page of the list may be another one than the rows shown were read with
    model.isSameList = function () {
        const shown = model.shownWith;
        const nameOf = function (sort) { return sort ? sort.column.name + " " + sort.isDescending : ""; };
        return Boolean(shown) && shown.filter == model.filter && nameOf(shown.sort) == nameOf(model.sort);
    };

    // The value of a cell as the person sees it now
    model.valueOf = function (row, name) {
        const cell = model.findCell(row, name);
        if (cell) return cell.value;
        return isNew(row) ? undefined : model.rows[row][name];
    };

    // The rows of the screen, from the top: their numbers
    model.shownRows = function () {
        return model.rows.map(function (item, index) { return index; }).concat(model.pending.added);
    };

    model.shownTexts = function (row) {
        return columns.map(function (column) {
            const value = model.valueOf(row, column.name);
            if (value === undefined) return column.newText;
            return (value === null) ? "NULL" : value;
        });
    };

    model.countChanges = function () {
        const cells = model.pending.cells.filter(function (cell) { return !isNew(cell.row) && !model.pending.deleted.includes(cell.row); });
        return cells.length + model.pending.added.length + model.pending.deleted.length;
    };

    // *** THE STEPS

    const asStep = function (change) {
        const before = structuredClone(model.pending);
        change();
        if (JSON.stringify(before) == JSON.stringify(model.pending)) return;
        model.undo.push(before);
        model.redo = [];
    };

    const writeCell = function (row, name, value) {
        const column = columns.find(function (item) { return item.name == name; });
        const others = model.pending.cells.filter(function (cell) { return cell.row != row || cell.column != name; });
        const isBack = !isNew(row) && value === model.rows[row][name];
        // WHY in order: two lists with the same cells are the same step
        model.pending.cells = isBack ? others : others.concat({ row: row, column: column.name, value: value });
        model.pending.cells.sort(function (a, b) { return a.row - b.row || a.column.localeCompare(b.column); });
    };

    model.write = function (row, name, value) {
        asStep(function () { writeCell(row, name, value); });
    };

    model.revert = function (row, name) {
        asStep(function () {
            if (!isNew(row)) return writeCell(row, name, model.rows[row][name]);
            model.pending.cells = model.pending.cells.filter(function (cell) { return cell.row != row || cell.column != name; });
        });
    };

    // The field over a cell closes. true: what was written in it is kept; false: it was refused, or let go
    model.closeEditor = function (isKept) {
        const editor = model.editor;
        model.editor = null;
        if (!editor || !isKept) return false;
        const old = model.valueOf(editor.row, editor.column.name);
        if (editor.text === null || editor.text === old) return true;
        if ((old === null || old === undefined) && editor.text == "") return true;
        const read = readTyped(editor.column, editor.text, kindName);
        if (read.isRefused) return false;
        model.write(editor.row, editor.column.name, read.value);
        return true;
    };

    model.isEditorRefused = function () {
        if (!model.editor || model.editor.text === null) return false;
        const old = model.valueOf(model.editor.row, model.editor.column.name);
        const isUntouched = (model.editor.text === (old === null || old === undefined ? "" : old));
        return !isUntouched && Boolean(readTyped(model.editor.column, model.editor.text, kindName).isRefused);
    };

    // The text in the field is not the value of its cell
    model.isEditorChanged = function () {
        if (!model.editor || model.editor.text === null) return false;
        const old = model.valueOf(model.editor.row, model.editor.column.name);
        return model.editor.text !== (old === null || old === undefined ? "" : old);
    };

    model.addRow = function () {
        const row = ++model.lastNew;
        asStep(function () { model.pending.added.push(row); });
        const first = columns.find(function (column) { return column.newText == "required"; });
        model.editor = { row: row, column: first, text: null };
        return row;
    };

    model.toggleDelete = function (rows) {
        const deleted = model.pending.deleted;
        const isAllMarked = rows.every(function (row) { return isNew(row) || deleted.includes(row); });
        asStep(function () {
            rows.forEach(function (row) {
                if (isNew(row)) {
                    model.pending.added = model.pending.added.filter(function (item) { return item != row; });
                    model.pending.cells = model.pending.cells.filter(function (cell) { return cell.row != row; });
                } else if (isAllMarked) {
                    model.pending.deleted = model.pending.deleted.filter(function (item) { return item != row; });
                } else if (!model.pending.deleted.includes(row)) {
                    model.pending.deleted = model.pending.deleted.concat(row).sort(function (a, b) { return a - b; });
                }
            });
        });
    };

    model.discard = function () {
        asStep(function () { model.pending = { cells: [], added: [], deleted: [] }; });
    };

    const move = function (from, to) {
        const step = from.pop();
        if (!step) return false;
        to.push(structuredClone(model.pending));
        model.pending = step;
        return true;
    };
    model.undoStep = function () { return move(model.undo, model.redo); };
    model.redoStep = function () { return move(model.redo, model.undo); };

    // The rows were read again: no change and no step is left
    model.load = function (rows) {
        model.rows = rows;
        model.forget();
    };
    model.forget = function () {
        model.pending = { cells: [], added: [], deleted: [] };
        model.undo = [];
        model.redo = [];
        model.editor = null;
        model.doubt = null;
        model.isWritten = false;
        model.isEmptied = false;
    };
    // The Save is written, its rows were not read again: the grid shows none
    model.empty = function () {
        model.load([]);
        model.isEmptied = true;
    };

    // *** A SAVE of the changes on the rows of the table now: { must: "succeed", "fail" or "either", why, rows: after it }
    model.foresee = function (tableRows) {
        const after = new Map(tableRows.map(function (row) { return [row[model.key], { ...row }]; }));
        const inserted = [];
        let must = "succeed";
        let why = "";
        const say = function (word, text) {
            if (must == "fail") return;
            must = word;
            why = text;
        };
        const takenKeys = new Set(after.keys());
        const moved = [];

        model.pending.deleted.forEach(function (index) {
            const key = model.rows[index][model.key];
            const now = after.get(key);
            if (!now) return say("fail", "the deleted row " + key + " is gone");
            if (!isSameRow(columns, now, model.rows[index])) say("fail", "the deleted row " + key + " was changed by another");
            after.delete(key);
        });
        model.rows.forEach(function (read, index) {
            const cells = model.pending.cells.filter(function (cell) { return cell.row == index; });
            if (!cells.length || model.pending.deleted.includes(index)) return;
            const now = after.get(read[model.key]);
            if (!now) return say("fail", "the changed row " + read[model.key] + " is gone");
            cells.forEach(function (cell) {
                const column = columns.find(function (item) { return item.name == cell.column; });
                if (!isSameValue(column, now[cell.column], read[cell.column])) {
                    const isWanted = isSameValue(column, now[cell.column], cell.value);
                    say(isWanted ? "either" : "fail", cell.column + " of " + read[model.key] + " was changed by another");
                }
            });
            const changed = { ...now };
            cells.forEach(function (cell) { changed[cell.column] = cell.value; });
            if (changed[model.key] === now[model.key]) after.set(now[model.key], changed);
            else {
                after.delete(now[model.key]);
                moved.push(changed);
            }
        });
        model.pending.added.forEach(function (index) {
            const row = {};
            columns.forEach(function (column) {
                const value = model.valueOf(index, column.name);
                row[column.name] = (value === undefined && column.defaultValue !== undefined) ? column.defaultValue : value;
                if (value === undefined && column.newText == "required") say("fail", column.name + " of a new row has no value");
                if (value === undefined && column.newText == "NULL") row[column.name] = null;
            });
            inserted.push(row);
        });
        const given = [];
        moved.concat(inserted).forEach(function (row) {
            const key = row[model.key];
            if (key === undefined) return given.push(row);
            if (after.has(key)) say("fail", "the key " + key + " is taken");
            else if (takenKeys.has(key)) say("either", "the key " + key + " was taken by a row of the same Save");
            after.set(key, row);
        });
        // given: the rows whose key the server gives
        return { must: must, why: why, rows: Array.from(after.values()), given: given };
    };

    return model;

};

module.exports = { PAGE_SIZE, TABLES, FILTERS, makeModel, readTyped, isSameValue, isSameRow };
