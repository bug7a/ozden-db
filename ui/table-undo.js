/* Bismillah */

/*

table-undo.js - Ozden DB v0.4

THE STEPS OF THE CHANGES OF A TABLE THAT ARE NOT SAVED YET (table-tab.js): ⌘Z / Ctrl+Z and the button of the footer take
the last one back, ⇧⌘Z / Ctrl+Shift+Z (Ctrl+Y too) does it again.
- A step is one act of the person: a cell written or pasted, a new row, the rows a Delete marked, a Discard.
- It holds what its rows were before it (their changed cells, if they are new, if they are deleted at Save), not a copy
  of the page.
- The steps go with the rows of the page: another page, a Save or an import starts with none. WHY nothing after a Save:
  what a trigger or an ON DELETE CASCADE did can not be taken back safely from here.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const TableUndo = {};

TableUndo.clear = function (view) {
    view.undoSteps = [];
    view.redoSteps = [];
    view.openStep = null;
};

// What change() does is one step. An act made of others (the Delete of many rows) is one too: the first call holds it
TableUndo.asStep = function (view, change) {
    if (view.openStep) return change();
    const rowsBefore = new Map();
    view.openStep = rowsBefore;
    try {
        return change();
    } finally {
        view.openStep = null;
        TableUndo.keepStep(view, rowsBefore);
    }
};

// Called in a step, before a row changes
TableUndo.rememberRow = function (view, rowIndex) {
    if (!view.openStep || view.openStep.has(rowIndex)) return;
    view.openStep.set(rowIndex, TableUndo.readRow(view, rowIndex));
};

TableUndo.keepStep = function (view, rowsBefore) {
    rowsBefore.forEach(function (before, rowIndex) {
        if (TableUndo.isSameRow(before, TableUndo.readRow(view, rowIndex))) rowsBefore.delete(rowIndex);
    });
    if (!rowsBefore.size) return;
    view.undoSteps.push(rowsBefore);
    view.redoSteps = [];
};

// *** A ROW OF A STEP

// { cells: the changed cells (name -> value), texts: the ones that are texts in a column without a type, isAdded, isDeleted }
TableUndo.readRow = function (view, rowIndex) {
    const edits = view.changes.get(rowIndex) || new Map();
    return {
        cells: new Map(edits),
        texts: new Set(TableTab.keptTexts.get(edits)),
        isAdded: view.added.has(rowIndex),
        isDeleted: view.deleted.has(rowIndex),
    };
};

TableUndo.isSameRow = function (a, b) {
    if (a.isAdded != b.isAdded || a.isDeleted != b.isDeleted) return false;
    return TableUndo.findChangedCell(a, b) === "";
};

// The name of the first cell that is not the same in the two ("": none)
TableUndo.findChangedCell = function (a, b) {
    const names = Array.from(a.cells.keys()).concat(Array.from(b.cells.keys()));
    const changed = names.find(function (name) {
        return a.cells.has(name) != b.cells.has(name) || a.cells.get(name) !== b.cells.get(name) || a.texts.has(name) != b.texts.has(name);
    });
    return changed || "";
};

TableUndo.writeRow = function (view, rowIndex, row) {
    const edits = new Map(row.cells);
    TableTab.keptTexts.set(edits, new Set(row.texts));
    if (edits.size) view.changes.set(rowIndex, edits);
    else view.changes.delete(rowIndex);
    if (row.isDeleted) view.deleted.add(rowIndex);
    else view.deleted.delete(rowIndex);
    if (row.isAdded) view.added.add(rowIndex);
    else view.added.delete(rowIndex);
    // (a Discard took the values of the new rows away with them)
    if (row.isAdded && !view.rows[rowIndex]) view.rows[rowIndex] = view.info.columns.map(function () { return undefined; });
};

// *** BACK AND FORTH

TableUndo.undo = function (view) {
    TableUndo.move(view, "undoSteps", "redoSteps");
};

TableUndo.redo = function (view) {
    TableUndo.move(view, "redoSteps", "undoSteps");
};

TableUndo.move = function (view, fromKey, toKey) {
    if (!view.info || !view.info.canEdit || TableTab.refuseWhileBusy(view)) return;
    // WHY first: what is written in a field is a step of its own
    TableTab.finishEdit(view, 1);
    const step = view[fromKey].pop();
    if (!step) {
        setStatus((fromKey == "undoSteps") ? "Nothing to undo" : "Nothing to redo", "", 2000);
        return;
    }
    const opposite = new Map();
    step.forEach(function (row, rowIndex) {
        opposite.set(rowIndex, TableUndo.readRow(view, rowIndex));
        TableUndo.writeRow(view, rowIndex, row);
    });
    view[toKey].push(opposite);
    TableUndo.showRows(view, step, opposite);
};

// The grid after a step: its rows, then the first of them selected, so the person sees what changed
TableUndo.showRows = function (view, step, opposite) {
    const rowIndexes = Array.from(step.keys()).sort(function (a, b) { return a - b; });
    if (rowIndexes.some(function (rowIndex) { return step.get(rowIndex).isAdded != opposite.get(rowIndex).isAdded; })) TableUndo.placeNewRows(view, rowIndexes);
    rowIndexes.forEach(function (rowIndex) {
        if (view.rows[rowIndex]) view.dataTable.updateRow(TableTab.makeShownRow(view, rowIndex));
    });
    TableTab.paintCells(view);
    TableTab.paintFooter(view);
    const shownIndex = rowIndexes.find(function (rowIndex) { return rowIndex < view.serverRowCount || view.added.has(rowIndex); });
    if (shownIndex === undefined) return;
    const cellName = TableUndo.findChangedCell(step.get(shownIndex), opposite.get(shownIndex));
    view.dataTable.selectCell(shownIndex, cellName || view.info.columns[TableTab.findSelectedColumn(view)].name, 1);
};

// The new rows stand at the end in their own order (WHY all of them again: the grid adds a row only at its end)
TableUndo.placeNewRows = function (view, rowIndexes) {
    const newRows = Array.from(view.added).sort(function (a, b) { return a - b; });
    view.added = new Set(newRows);
    newRows.concat(rowIndexes.filter(function (rowIndex) { return rowIndex >= view.serverRowCount; })).forEach(function (rowIndex) {
        view.dataTable.removeRow(rowIndex);
    });
    newRows.forEach(function (rowIndex) {
        view.dataTable.addRow(TableTab.makeShownRow(view, rowIndex));
    });
};
