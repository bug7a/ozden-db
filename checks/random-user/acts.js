/* Bismillah */

/*

acts.js - Ozden DB v0.4

RANDOM USER, WHAT THE PERSON DOES: one function an act, as a person does it (a key, a press), and what it must change in
model.js. play() picks them by chance. A command of the page may be held on its way: the acts of WAITING come meanwhile.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const { PAGE_SIZE, TABLES, FILTERS, makeModel, readTyped, isSameRow } = require("./model.js");
const { TEXTS } = require("./user.js");

const IS_MAC = (process.platform == "darwin");
const MOD_KEY = IS_MAC ? "Meta" : "Control";
const DELETE_KEY = IS_MAC ? "Backspace" : "Delete";
const MAX_NEW_ROWS = 5; // every row stays in the view

const TYPED = {
    text: TEXTS,
    decimal: ["12.50", "7", "-3.25", "0", " 41 ", "abc", "1,5", "", "999999.99"],
    integer: ["3", "0", "-8", "12", "x1", "1.5", "", "777"],
    date: ["2024-02-28", "1999-12-01", "2030-01-15", "2024-13-01", "soon", ""],
};
const TYPED_KEYS = { id: ["5", "12", "40", "51", "62", "x"], code: ["k05", "k12", "k40", "k51", "k62", "m1", "m2"] };

// *** PARTS OF AN ACT

const choicesOf = function (column) {
    return column.isKey ? TYPED_KEYS[column.name] : TYPED[column.form];
};

const pickColumn = function (user) {
    const columns = user.model.columns;
    return user.chance(0.08) ? 0 : 1 + user.number(columns.length - 1);
};

const rowName = function (user, row) {
    return (row < PAGE_SIZE) ? "row " + (row + 1) : "a new row";
};

// A press out of the field over a cell keeps what is written in it, or lets it go with a word in the status bar
const leaveField = async function (user, model = user.model) {
    const isRefused = model.isEditorRefused();
    model.closeEditor(true);
    if (!isRefused) return;
    user.count("text let go");
};

const pickRule = function (user) {
    if (user.held || user.chance(0.65)) return "";
    return user.pick(["holdAnswer", "holdAnswer", "holdCommand", "fail"]);
};

// *** THE ROWS ARE READ AGAIN

const readNow = async function (user, model, rows) {
    const seen = await user.screen();
    user.expect(seen.error == "", "the rows were read, and the grid shows an error: " + seen.error);
    user.readPage(model, seen, rows);
    model.shownWith = { filter: model.filter, sort: model.sort, offset: model.offset };
};

// The page asked for the rows (a command of rule): what the model holds after it
const finishLoad = async function (user, model, rule, isAfterSave = false) {
    if (rule == "holdAnswer" || rule == "holdCommand") {
        user.held = { kind: "load", model: model, rows: (rule == "holdAnswer") ? user.table[model.table] : null, isAfterSave: isAfterSave };
        return;
    }
    if (rule == "fail") {
        const seen = await user.screen();
        user.expect(seen.error != "", "the rows were not read, and the grid does not say it");
        if (isAfterSave) model.empty();
        else Object.assign(model, model.shownWith);
        return;
    }
    await readNow(user, model, user.table[model.table]);
};

// An act that lets the rows go: doIt() presses, change() writes into the model what was asked. The unsaved changes are
// asked about first
const leaveRows = async function (user, name, doIt, change) {
    const model = user.model;
    const rule = pickRule(user);
    if (rule) await user.rule("table_page", rule);
    const isAsked = Boolean(model.countChanges()) || (model.isEditorChanged() && !model.isEditorRefused());
    await doIt();
    await leaveField(user);
    if (isAsked && model.countChanges()) {
        const seen = await user.screen();
        user.expect(seen.dialog.includes("Discard"), name + " lets " + model.countChanges() + " changes go without a question");
        const isLeft = user.chance(0.4);
        await user.answer(isLeft ? "Discard" : "Cancel");
        user.note("   the question: " + (isLeft ? "Discard" : "Cancel"));
        if (!isLeft) {
            await user.forgetRules();
            return;
        }
    }
    if (rule) user.note("   the network: " + rule);
    change(model);
    await finishLoad(user, model, rule);
};

// *** A SAVE

// The rows of the table after a Save are the ones foreseen (the server gives the keys of foreseen.given)
const checkSaved = function (user, model, before, foreseen, now) {
    const columns = model.columns;
    const left = now.slice();
    foreseen.rows.forEach(function (row) {
        const index = left.findIndex(function (item) { return isSameRow(columns, item, row); });
        user.expect(index != -1, "the Save should leave " + JSON.stringify(row) + " in the table; it holds " + JSON.stringify(now.find(function (item) { return String(item[model.key]) == String(row[model.key]); }) || null));
        left.splice(index, 1);
    });
    foreseen.given.forEach(function (row) {
        const index = left.findIndex(function (item) { return isSameRow(columns.slice(1), item, row); });
        user.expect(index != -1, "the new row " + JSON.stringify(row) + " is not in the table");
        // (SQLite gives the greatest key and one more: the key of a last row that went in the same Save is free again)
        const isOld = user.kindName != "sqlite" && before.some(function (item) { return item[model.key] == left[index][model.key]; });
        user.expect(!isOld, "the new row took the key of another one");
        left.splice(index, 1);
    });
    user.expect(left.length == 0, "the Save left a row nobody wrote: " + JSON.stringify(left[0]));
};

// What the command of the Save did, read from the table: true when it was written
const judgeSave = async function (user, model, rule, mark) {
    const before = user.table[model.table];
    const foreseen = model.foresee(before);
    const sent = await user.sentSince(mark, "save_changes");
    user.expect(sent.length == 1, "one Save was asked, the page sent " + sent.length);
    const isWritten = (sent[0].state == "done");
    const now = await user.readTable(model.table);
    if (!isWritten) {
        const difference = user.describeDifference(model.table, before, now);
        user.expect(!difference, "a Save that failed changed the table: " + difference);
        user.expect(foreseen.must != "succeed" || rule == "fail" || rule == "cut before COMMIT", "a Save with nothing against it failed: " + (await user.screen()).status);
        user.count("save refused");
        user.note("   refused: " + (foreseen.why || "the network"));
        return false;
    }
    user.expect(foreseen.must != "fail", "a Save was written though " + foreseen.why);
    if (foreseen.must == "either") user.count("save over: " + foreseen.why.replace(/(row|key) \S+/, "$1"));
    checkSaved(user, model, before, foreseen, now);
    user.table[model.table] = now;
    user.count("save written");
    return true;
};

// The answer of a Save came to the page
const endSave = async function (user, model, isWritten) {
    if (!isWritten) {
        const seen = await user.screen();
        user.expect(seen.status != "", "a Save failed, and the status bar does not say it");
        await user.closeError();
        return;
    }
    if (user.model != model) {
        model.forget();
        model.toRead = user.table[model.table];
        return;
    }
    const rule = user.reloadRule;
    user.reloadRule = "";
    // (until the rows come the grid shows what was saved, with no change to save)
    model.isWritten = true;
    await finishLoad(user, model, rule, true);
};

// What meets a Save on its way: a rule of page.js, or a cut of the cable at its COMMIT
const CUTS = {
    "cut before COMMIT": { at: "before", staysCut: false },
    "cut after COMMIT": { at: "after", staysCut: false },
    "cut before COMMIT, for long": { at: "before", staysCut: true },
    "cut after COMMIT, for long": { at: "after", staysCut: true },
};
const pickSaveRule = function (user, model) {
    if (user.held) return "";
    // WHY only then: a Save that stops before its COMMIT would leave the cut waiting for the next one
    const canCut = user.cable && !model.editor && model.foresee(user.table[model.table]).must == "succeed";
    if (!canCut || !user.chance(0.15)) return pickRule(user);
    const isLong = user.chance(0.3);
    return (user.chance(0.5) ? "cut before COMMIT" : "cut after COMMIT") + (isLong ? ", for long" : "");
};

const save = async function (user) {
    const model = user.model;
    const isRefused = model.isEditorRefused();
    const byButton = user.chance(0.5) && model.countChanges() > 0;
    const willSend = !isRefused && (model.countChanges() > 0 || model.isEditorChanged());
    const rule = willSend ? pickSaveRule(user, model) : "";
    // (the rows are read again after it: that may fail or wait too)
    user.reloadRule = (willSend && rule == "" && user.chance(0.15)) ? user.pick(["fail", "holdAnswer", "holdCommand"]) : "";
    user.note((byButton ? "press Save" : "⌘S") + " (" + model.countChanges() + " changes" + (model.editor ? ", a field is open" : "") + ")");
    if (rule) user.note("   the network: " + rule);
    if (user.reloadRule) user.note("   the network, when the rows are read again: " + user.reloadRule);
    if (CUTS[rule]) await user.cut(CUTS[rule]);
    else if (rule) await user.rule("save_changes", rule);
    if (user.reloadRule) await user.rule("table_page", user.reloadRule);
    const mark = await user.markSent();
    if (byButton) await user.pressButton("btnSave");
    else await user.key("s", MOD_KEY);

    if (isRefused) {
        // The text the column does not take stays in its field, and nothing is saved over it
        const sent = await user.sentSince(mark, "save_changes");
        user.expect(sent.length == 0, "the Save ran and let the text " + JSON.stringify(model.editor.text) + " of the open field go");
        return;
    }
    model.closeEditor(true);
    if (model.countChanges() == 0) {
        user.expect((await user.sentSince(mark, "save_changes")).length == 0, "a Save with no change was sent");
        await user.forgetRules();
        return;
    }
    await runSave(user, model, rule, mark);
    if (!user.held) await user.forgetRules();
};

// The command is on its way: held, or answered
const runSave = async function (user, model, rule, mark) {
    if (rule == "holdCommand") {
        user.held = { kind: "save", model: model, isWritten: null, mark: mark };
        return;
    }
    if (CUTS[rule] && CUTS[rule].staysCut) return beginDoubt(user, model, CUTS[rule].at == "after", mark);
    const isWritten = await judgeSave(user, model, rule, mark);
    if (rule == "cut before COMMIT") user.expect(!isWritten, "the server never got the COMMIT, and the Save says it is written");
    if (rule == "cut after COMMIT") user.expect(isWritten, "the Save is written, and the page says it is not");
    if (rule == "holdAnswer") {
        user.held = { kind: "save", model: model, isWritten: isWritten };
        return;
    }
    await endSave(user, model, isWritten);
};

// *** A SAVE IN DOUBT: its answer is lost and the server is away. The changes stay, and nothing changes them

const beginDoubt = async function (user, model, isWritten, mark) {
    const sent = await user.sentSince(mark, "save_changes");
    user.expect(sent.length == 1 && sent[0].state == "failed", "the server is away, and the Save says it is written");
    const before = user.table[model.table];
    const foreseen = model.foresee(before);
    const now = await user.readTable(model.table);
    if (isWritten) checkSaved(user, model, before, foreseen, now);
    user.table[model.table] = now;
    model.doubt = { isWritten: isWritten };
    const text = await user.closeError();
    user.expect(text.includes("may be written or not"), "the Save is in doubt, and the page says " + JSON.stringify(text));
    user.count("save in doubt");
};

const DOUBT_ACTS = {

    async mend(user) {
        if (!user.isCut) return false;
        user.note("(in doubt) the server is back");
        await user.mend();
    },

    async touch(user) {
        const name = user.pick(["edit", "delete", "undo", "redo", "paste", "btnAddRow", "btnUndo"]);
        user.note("(in doubt) " + name);
        if (name == "edit" && user.model.shownRows().length) await user.clickCell(0, 2, { count: 2 });
        else if (name.startsWith("btn")) await user.pressButton(name);
        else await pressKeyOf(user, name);
    },

    async another(user) { return ACTS.another(user); },

    // Nobody knows whether the Save is written, so the question does not say that it is not
    async closeWindow(user) {
        user.note("(in doubt) the window is asked to close");
        await user.page.evaluate(function () { RandomUser.closeWindow(); });
        const seen = await user.screen();
        const others = user.tabs.filter(function (model) { return model != user.model; });
        const lostCount = others.reduce(function (sum, model) { return sum + model.countChanges(); }, 0);
        const start = lostCount ? "Discard " + lostCount + " changed cell" : "Let the changes go?";
        const isTold = seen.dialog.startsWith(start) && seen.dialog.includes("answer of");
        user.expect(isTold, "the window closes with a Save in doubt, the other tabs lose " + lostCount + ": " + JSON.stringify(seen.dialog));
        await user.answer("Cancel");
    },

    // The question whether the changes may go
    async letGo(user) {
        const model = user.model;
        const way = user.pick(["F5", "Discard", "another tab is closed"]);
        if (way == "another tab is closed") return false;
        user.note("(in doubt) " + way);
        if (way == "F5") await user.key("F5");
        else await user.pressButton("btnDiscard");
        // WHY: F5 reads the list of the tables too, and a long text of its error (Windows in Turkish) opens over the question
        if (way == "F5" && user.isCut) await user.closeError();
        const seen = await user.screen();
        user.expect(seen.dialog.startsWith("Let the changes go?"), "the changes in doubt go without their question: " + JSON.stringify(seen.dialog));
        const isLeft = user.chance(0.5);
        await user.answer(isLeft ? "Let them go" : "Cancel");
        user.note("   the question: " + (isLeft ? "Let them go" : "Cancel"));
        if (!isLeft) return;
        if (!user.isCut) return readNow(user, model, user.table[model.table]);
        // (the server is away: F5 leaves the grid as it is, Discard an empty one)
        user.expect((await user.screen()).error != "", "the rows were not read, and the grid does not say it");
        if (way == "Discard") model.empty();
    },

    async saveAgain(user) {
        const model = user.model;
        if (user.isCut && user.chance(0.7)) return false;
        user.note("(in doubt) ⌘S" + (user.isCut ? " (the server is still away)" : ""));
        const mark = await user.markSent();
        await user.key("s", MOD_KEY);
        if (user.isCut) {
            user.expect((await user.closeError()).includes("may be written or not"), "the server is away, and the Save is not in doubt any more");
            return;
        }
        const isWrittenBefore = model.doubt.isWritten;
        model.doubt = null;
        if (!isWrittenBefore) return endSave(user, model, await judgeSave(user, model, "", mark));
        const sent = await user.sentSince(mark, "save_changes");
        user.expect(sent.length == 1 && sent[0].state == "done", "the Save was written, and the page says it failed: " + (await user.screen()).status);
        // (the table is the same: checkTables() says it after the act)
        await endSave(user, model, true);
    },
};

// *** THE ACTS

const openField = async function (user, row, columnIndex) {
    const model = user.model;
    const shownIndex = model.shownRows().indexOf(row);
    if (user.chance(0.7)) {
        await user.clickCell(shownIndex, columnIndex, { count: 2 });
    } else {
        await user.clickCell(shownIndex, columnIndex);
        await leaveField(user);
        await user.key(user.pick(["Enter", "F2"]));
    }
    await leaveField(user);
    model.editor = { row: row, column: model.columns[columnIndex], text: null };
};

const typeInField = async function (user) {
    const editor = user.model.editor;
    const text = user.pick(choicesOf(editor.column));
    await user.type(text);
    editor.text = text;
    user.note("   type " + JSON.stringify(text));
};

const endField = async function (user) {
    const model = user.model;
    const way = user.random();
    if (way < 0.3) return user.note("   the field stays open");
    if (way < 0.4) {
        await user.key("Escape");
        model.closeEditor(false);
        return user.note("   Escape");
    }
    if (way < 0.55 && model.rows.length) {
        const row = user.number(model.rows.length);
        await user.clickCell(row, 0);
        await leaveField(user);
        return user.note("   a press on row " + (row + 1));
    }
    const isRefused = model.isEditorRefused();
    await user.key("Enter");
    user.note("   Enter");
    if (!isRefused) model.closeEditor(true);
};

const pickWritableRow = function (user) {
    const model = user.model;
    const rows = model.shownRows().filter(function (row) { return !model.pending.deleted.includes(row); });
    return rows.length ? user.pick(rows) : null;
};

// WHY: the field of the condition has an undo of its own
const goToGrid = async function (user) {
    const isInWhere = await user.page.evaluate(function () { return App.activeTab.view.txtWhere.elem.contains(document.activeElement); });
    if (!isInWhere) return true;
    if (!user.model.shownRows().length) return false;
    await user.clickCell(0, 0);
    return true;
};

const pressKeyOf = async function (user, name) {
    if (name == "delete") await user.key(DELETE_KEY);
    if (name == "undo") await user.key("z", MOD_KEY);
    if (name == "redo") await user.key("Z", MOD_KEY, "Shift");
    if (name == "paste") await user.page.evaluate(function () { RandomUser.paste("pasted"); });
};

const ACTS = {

    async edit(user) {
        const row = pickWritableRow(user);
        if (row === null) return false;
        const columnIndex = pickColumn(user);
        user.note("edit " + user.model.columns[columnIndex].name + " of " + rowName(user, row));
        await openField(user, row, columnIndex);
        if (user.chance(0.9)) await typeInField(user);
        await endField(user);
    },

    async goOnTyping(user) {
        if (!user.model.editor) return false;
        user.note("the open field");
        // (a person writes over the text: all of it is selected first)
        await user.selectAll();
        await typeInField(user);
        await endField(user);
    },

    async addRow(user) {
        const model = user.model;
        if (model.pending.added.length >= MAX_NEW_ROWS) return false;
        user.note("Add row");
        await user.pressButton("btnAddRow");
        await leaveField(user);
        model.addRow();
        if (user.chance(0.85)) await typeInField(user);
        await endField(user);
    },

    async deleteRows(user) {
        const model = user.model;
        const rows = model.shownRows();
        if (!rows.length) return false;
        const first = user.number(rows.length);
        const last = user.chance(0.4) ? Math.min(rows.length - 1, first + 1 + user.number(3)) : first;
        user.note("the Delete key on the rows " + (first + 1) + "–" + (last + 1));
        await user.clickCell(first, 0);
        if (last != first) {
            await user.page.keyboard.down("Shift");
            await user.clickCell(last, 0);
            await user.page.keyboard.up("Shift");
        }
        await leaveField(user);
        await user.key(DELETE_KEY);
        model.toggleDelete(rows.slice(first, last + 1));
    },

    async undo(user) {
        const model = user.model;
        if (model.editor || user.chance(0.4)) {
            // (the button is there while something is changed)
            if (!model.countChanges()) return false;
            user.note("press Undo");
            await user.pressButton("btnUndo");
            await leaveField(user);
        } else {
            if (!(await goToGrid(user))) return false;
            user.note("⌘Z");
            await user.key("z", MOD_KEY);
        }
        model.undoStep();
    },

    async redo(user) {
        if (user.model.editor || !(await goToGrid(user))) return false;
        user.note("⇧⌘Z");
        await user.key("Z", MOD_KEY, "Shift");
        user.model.redoStep();
    },

    async discard(user) {
        const model = user.model;
        if (!model.countChanges()) return false;
        user.note("Discard");
        await user.pressButton("btnDiscard");
        await leaveField(user);
        model.discard();
    },

    async paste(user) {
        const model = user.model;
        const row = pickWritableRow(user);
        if (row === null) return false;
        const columnIndex = 1 + user.number(model.columns.length - 1);
        const column = model.columns[columnIndex];
        const isCopied = Boolean(user.copied) && user.chance(0.5);
        const text = isCopied ? user.copied.text : user.pick(TYPED[column.form]);
        user.note("paste " + (isCopied ? "the copied " : "") + JSON.stringify(text) + " into " + column.name + " of " + rowName(user, row));
        await user.clickCell(model.shownRows().indexOf(row), columnIndex);
        await leaveField(user);
        await user.page.evaluate(function (text) { RandomUser.paste(text); }, text);
        await user.settle();
        // (a text of the clipboard may be the copy of a NULL; a cell copied here that holds the word NULL is no NULL)
        const isKnown = Boolean(user.copied) && user.copied.text == text;
        const value = isKnown ? user.copied.value : text;
        const isNull = (value === null) || (!isKnown && column.form != "text" && value.trim().toUpperCase() == "NULL");
        const read = isNull ? { value: null, isRefused: !column.isNullable } : readTyped(column, value, user.kindName);
        if (!read.isRefused) model.write(row, column.name, read.value);
    },

    async copy(user) {
        const model = user.model;
        const rows = model.shownRows();
        if (!rows.length) return false;
        const row = user.pick(rows);
        const columnIndex = user.number(model.columns.length);
        user.note("copy " + model.columns[columnIndex].name + " of " + rowName(user, row));
        await user.clickCell(rows.indexOf(row), columnIndex);
        await leaveField(user);
        const isFast = user.chance(0.5);
        if (isFast) user.note("   and an arrow at once");
        await user.pressFast("c", MOD_KEY);
        if (isFast) await user.page.keyboard.press(user.pick(["ArrowDown", "ArrowUp", "ArrowRight"]));
        await user.settle();
        const value = model.valueOf(row, model.columns[columnIndex].name);
        user.copied = { text: model.shownTexts(row)[columnIndex], value: (value === undefined) ? null : value };
        const text = await user.page.evaluate(function () { return RandomUser.clipboard; });
        user.expect(text === user.copied.text, "the clipboard holds " + JSON.stringify(text) + ", not " + JSON.stringify(user.copied.text));
    },

    // The window of a whole value: what is applied is as if it was written into the cell
    async valueWindow(user) {
        const model = user.model;
        const row = pickWritableRow(user);
        if (row === null) return false;
        const column = model.columns[1 + user.number(2)];
        user.note("the window of " + column.name + " of " + rowName(user, row));
        await openMenu(user, row, column);
        await leaveField(user);
        if (!(await user.pressMenu("Open the value", true))) {
            await user.key("Escape");
            return false;
        }
        const text = user.pick(TEXTS.concat("two\nlines"));
        const isApplied = user.chance(0.7);
        await user.selectAll();
        await user.type(text);
        user.note("   type " + JSON.stringify(text) + ", " + (isApplied ? "Apply" : "Cancel"));
        await user.answer(isApplied ? "Apply" : "Cancel");
        // (an empty text over a NULL is no change)
        const isEmpty = (text == "" && (model.valueOf(row, column.name) === null || model.valueOf(row, column.name) === undefined));
        if (isApplied && !isEmpty) model.write(row, column.name, text);
    },

    // The menu of a cell: NULL, the change of the cell taken back, the row deleted
    async menu(user) {
        const model = user.model;
        const rows = model.shownRows();
        if (!rows.length) return false;
        const row = user.pick(rows);
        const column = model.columns[1 + user.number(model.columns.length - 1)];
        const isDeleted = model.pending.deleted.includes(row);
        const item = user.pick(["Set to NULL", "Undo the change", isDeleted ? "Keep the row" : "Delete the row"]);
        await openMenu(user, row, column);
        await leaveField(user);
        const value = model.valueOf(row, column.name);
        const isOn = {
            "Set to NULL": !isDeleted && column.isNullable && value !== null,
            "Undo the change": Boolean(model.findCell(row, column.name)),
        }[item];
        if (isOn === false) {
            await user.key("Escape");
            return false;
        }
        const isNew = model.pending.added.includes(row);
        await user.pressMenu(isNew && item == "Delete the row" ? "Keep the row" : item);
        user.note(item + ": " + column.name + " of " + rowName(user, row));
        if (item == "Set to NULL") model.write(row, column.name, null);
        else if (item == "Undo the change") model.revert(row, column.name);
        else model.toggleDelete([row]);
    },

    save: save,

    async turnPage(user) {
        const model = user.model;
        const last = Math.floor(Math.max(0, model.total - 1) / PAGE_SIZE) * PAGE_SIZE;
        const ways = { btnFirst: 0, btnPrevious: model.offset - PAGE_SIZE, btnNext: model.offset + PAGE_SIZE, btnLast: last };
        const name = user.pick(Object.keys(ways).filter(function (way) { return ways[way] >= 0 && ways[way] <= last && ways[way] != model.offset; }).concat("none"));
        if (name == "none") return false;
        user.note("turn the page (" + name + ")");
        await leaveRows(user, "another page", function () { return user.pressButton(name); }, function () { model.offset = ways[name]; });
    },

    async sort(user) {
        const model = user.model;
        const columnIndex = user.number(model.columns.length);
        const column = model.columns[columnIndex];
        const isDescending = Boolean(model.sort && model.sort.column == column && !model.sort.isDescending);
        user.note("sort by " + column.name + (isDescending ? " down" : ""));
        await leaveRows(user, "a sort", async function () { await user.click(await user.placeOf("titlePlace", columnIndex)); }, function () {
            model.sort = { column: column, isDescending: isDescending };
            model.offset = 0;
        });
    },

    async filter(user) {
        const model = user.model;
        const filter = user.pick(FILTERS);
        user.note("WHERE " + (filter.sql || "nothing"));
        await leaveRows(user, "a condition", async function () {
            await user.click(await user.placeOf("wherePlace"));
            await user.selectAll();
            await user.type(filter.sql);
            await user.key("Enter");
        }, function () {
            model.filter = filter;
            model.offset = 0;
        });
    },

    async refresh(user) {
        user.note("F5");
        await leaveRows(user, "F5", function () { return user.key("F5"); }, function () {});
    },

    async switchTab(user) {
        if (user.tabs.length < 2) return false;
        const index = (user.tabs.indexOf(user.model) + 1) % user.tabs.length;
        user.note("the tab of " + user.tabs[index].table);
        await user.click(await user.placeOf("tabPlace", index, false));
        await leaveField(user);
        user.model = user.tabs[index];
        if (!user.model.toRead) return;
        const rows = user.model.toRead;
        user.model.toRead = null;
        await readNow(user, user.model, rows);
    },

    async closeAndOpenTab(user) {
        const model = user.model;
        const index = user.tabs.indexOf(model);
        const isChanged = model.countChanges() > 0 || (model.isEditorChanged() && !model.isEditorRefused());
        user.note("close the tab of " + model.table);
        await user.click(await user.placeOf("tabPlace", index, true));
        await leaveField(user);
        if (isChanged && model.countChanges()) {
            const seen = await user.screen();
            user.expect(seen.dialog.includes("Discard"), "the tab closes with " + model.countChanges() + " changes and no question");
            const isLeft = user.chance(0.3);
            await user.answer(isLeft ? "Discard" : "Cancel");
            user.note("   the question: " + (isLeft ? "Discard" : "Cancel"));
            if (!isLeft) return;
        }
        user.tabs.splice(index, 1);
        await user.openTab(model.table);
    },

    async structure(user) {
        user.note("Structure, then Rows");
        await user.page.evaluate(function () { App.activeTab.view.modeTabs.setValue("structure"); });
        await user.settle();
        await leaveField(user);
        await user.page.evaluate(function () { App.activeTab.view.modeTabs.setValue("rows"); });
        await user.settle();
    },

    // The red button of the window, or Quit: it must ask while something is not saved (the person stays here)
    async closeWindow(user) {
        const changed = user.tabs.filter(function (model) { return model.countChanges() > 0 || model.isEditorChanged(); });
        user.note("the window is asked to close (" + changed.length + " changed tabs)");
        await user.page.evaluate(function () {
            RandomUser.isClosed = null;
            RandomUser.closeWindow().then(function (isClosed) { RandomUser.isClosed = isClosed; });
        });
        const seen = await user.screen();
        if (!changed.length) return user.expect(seen.dialog == "", "the window asks though everything is saved");
        user.expect(seen.dialog != "", "the window closes with a change that is not saved" + (user.model.isEditorChanged() ? " (a text in an open field)" : ""));
        await user.answer("Cancel");
        // (a question takes the focus from the field)
        const field = await user.page.evaluate(function () { return Boolean(App.activeTab.view.editor); });
        if (user.model.editor && !field) await leaveField(user);
        else if (field) await user.page.evaluate(function () { App.activeTab.view.editor.textElem.focus(); });
        user.expect(await user.page.evaluate(function () { return RandomUser.isClosed === false; }), "the window closed though the person stayed");
    },

    // Another session changes the same table
    async another(user) {
        const name = user.pick(Object.keys(TABLES));
        const rows = user.table[name];
        const key = TABLES[name][0].name;
        const way = user.random();
        if (way < 0.2) {
            const free = user.pick(["70", "71", "72", "73", "74"]);
            const newKey = (name == "person") ? free : "k" + free;
            if (rows.some(function (row) { return row[key] == newKey; })) return false;
            user.note("another session adds " + newKey + " to " + name);
            await user.insert(name, newKey, user.randomRow(user.number(10)));
        } else if (!rows.length) {
            return false;
        } else {
            const row = user.pick(rows);
            const where = " WHERE " + key + " = " + user.quote(row[key]);
            if (way < 0.35) {
                user.note("another session deletes " + row[key] + " of " + name);
                await user.sql("DELETE FROM " + name + where);
            } else {
                const column = user.pick(TABLES[name].slice(1));
                const value = user.randomRow(user.number(10))[column.name];
                user.note("another session writes " + JSON.stringify(value) + " into " + column.name + " of " + row[key] + " of " + name);
                await user.sql("UPDATE " + name + " SET " + column.name + " = " + user.quote(value) + where);
            }
        }
        user.table[name] = await user.readTable(name);
    },
};

const openMenu = async function (user, row, column) {
    const index = user.model.shownRows().indexOf(row);
    // (a menu on one of more selected rows is about them all)
    await user.clickCell(index, 0);
    await user.clickCell(index, user.model.columns.indexOf(column), { button: "right" });
};

// *** WHILE A COMMAND IS ON ITS WAY (the rows of the tab, or its Save)

const HELD_ACTS = {

    async edit(user) {
        const rows = user.model.shownRows();
        if (!rows.length || user.held.model != user.model) return false;
        user.note("(waiting) edit a cell");
        await user.clickCell(user.number(rows.length), 2, { count: 2 });
        const seen = await user.screen();
        user.expect(seen.dialog == "", "a window opened over a cell: " + seen.dialog);
    },

    async keys(user) {
        if (user.held.model != user.model) return false;
        const name = user.pick(["delete", "undo", "redo", "paste"]);
        user.note("(waiting) " + name);
        await pressKeyOf(user, name);
    },

    async buttons(user) {
        if (user.held.model != user.model) return false;
        const name = user.pick(["btnAddRow", "btnDiscard", "btnUndo"]);
        user.note("(waiting) press " + name);
        await user.pressButton(name);
    },

    async save(user) {
        if (user.held.model != user.model) return false;
        user.note("(waiting) ⌘S");
        const mark = await user.markSent();
        await user.key("s", MOD_KEY);
        const sent = await user.sentSince(mark, "save_changes");
        user.expect(sent.length == 0, (user.held.kind == "save") ? "a second Save was sent while the first is on its way" : "changes the person let go were sent to the server");
    },

    async another(user) { return ACTS.another(user); },

    // The rows are not let go while a Save is on its way; another page asked while one comes takes its place
    async leave(user) {
        const held = user.held;
        const model = user.model;
        if (held.model != model) return false;
        const way = user.pick(["F5", "a sort", "Discard"]);
        if (held.kind == "load" && way != "F5") return false;
        user.note("(waiting) " + way);
        if (way == "F5") await user.key("F5");
        if (way == "a sort") await user.click(await user.placeOf("titlePlace", 1));
        if (way == "Discard") await user.pressButton("btnDiscard");
        // (a Save ends when its rows came again: until then the page stays)
        if (held.kind == "save" || held.isAfterSave) return;
        // (the changes were let go for the page that did not come yet: the question comes again)
        if (model.countChanges()) await user.answer("Discard");
        user.held = null;
        await readNow(user, model, user.table[model.table]);
        await user.page.evaluate(function () { RandomUser.release(); });
    },

    // Stop: the rows read before stay, with the changes on them; after a Save they are old, so none is shown
    async stop(user) {
        const held = user.held;
        const model = held.model;
        if (held.kind != "load" || model != user.model) return false;
        user.note("(waiting) Stop");
        await user.page.waitForFunction(function () { return RandomUser.buttonPlace("btnStopLoad") !== null; }, { timeout: 5000 });
        await user.pressButton("btnStopLoad");
        Object.assign(model, model.shownWith);
        if (held.isAfterSave) model.empty();
        user.held = null;
        await user.page.evaluate(function () { RandomUser.release(); });
        await user.settle();
    },

    // The tab is closed while its Save is on its way: a question of its own, then the Save ends without the tab
    async closeTab(user) {
        const held = user.held;
        const model = user.model;
        if (held.kind != "save" || held.model != model || held.isTabGone) return false;
        const index = user.tabs.indexOf(model);
        user.note("(waiting) close the tab");
        await user.click(await user.placeOf("tabPlace", index, true));
        const seen = await user.screen();
        user.expect(seen.dialog.startsWith("Leave while a Save"), "the tab closes in the middle of its Save with no question");
        const isLeft = user.chance(0.5);
        await user.answer(isLeft ? "Leave" : "Cancel");
        user.note("   the question: " + (isLeft ? "Leave" : "Cancel"));
        if (!isLeft) return;
        held.isTabGone = true;
        user.tabs.splice(index, 1);
        await user.openTab(model.table);
    },

    async closeWindow(user) {
        user.note("(waiting) the window is asked to close");
        if (user.held.kind != "save" || user.held.isTabGone) return false;
        await user.page.evaluate(function () { RandomUser.closeWindow(); });
        const seen = await user.screen();
        // (what the other tabs lose is named, and the Save beside it)
        const others = user.tabs.filter(function (model) { return model != user.held.model; });
        const lostCount = others.reduce(function (sum, model) { return sum + model.countChanges(); }, 0);
        const lostText = "Discard " + lostCount + " changed cell" + (lostCount == 1 ? "?" : "s?");
        const isTold = lostCount ? (seen.dialog.startsWith(lostText) && seen.dialog.includes("may be written or not")) : seen.dialog.startsWith("Leave while a Save");
        user.expect(isTold, "the window closes in the middle of a Save, the other tabs lose " + lostCount + ": " + JSON.stringify(seen.dialog));
        await user.answer("Cancel");
    },

    async wait(user) {
        user.note("(waiting) half a second");
        await new Promise(function (resolve) { setTimeout(resolve, 500); });
    },

    // A menu opened on the old rows, pressed when the new ones are there: it is about the row it was opened on
    async lateMenu(user) {
        const held = user.held;
        const rows = held.model.shownRows();
        if (held.kind != "load" || held.model != user.model || !rows.length) return false;
        const row = user.pick(rows);
        const item = user.pick(["Open the value", "Delete", "Set to NULL", "Keep"]);
        user.note("(waiting) a menu on row " + (row + 1) + ", the rows come, then \"" + item + "\"");
        await openMenu(user, row, held.model.columns[1]);
        await release(user);
        const isPressed = await user.pressMenu(item, true);
        if (!isPressed) await user.key("Escape");
        // (a window of the value is closed as it was)
        await user.page.evaluate(function () { if (ValueDialog.current) ValueDialog.current.dialog.close(); });
        await user.settle();
    },

    // The window of a value opened on an old row: Apply must not write into the row that came to its place
    async lateValue(user) {
        const held = user.held;
        const model = held.model;
        if (held.kind != "load" || model != user.model || !model.rows.length) return false;
        const rows = model.rows.map(function (item, index) { return index; }).filter(function (row) { return !model.pending.deleted.includes(row); });
        if (!rows.length) return false;
        const row = user.pick(rows);
        user.note("(waiting) the window of name of row " + (row + 1) + ", the rows come, then Apply");
        await openMenu(user, row, model.columns[1]);
        if (!(await user.pressMenu("Open the value", true))) {
            await user.key("Escape");
            return;
        }
        await release(user, true);
        await user.selectAll();
        await user.type("from the window");
        const apply = await user.placeOf("dialogButtonPlace", "Apply");
        if (apply) await user.click(apply);
        await user.page.evaluate(function () { if (ValueDialog.current) ValueDialog.current.dialog.close(); });
        await user.settle();
        if (held.rows === undefined) return;
        await afterRelease(user, held);
    },
};

const afterRelease = async function (user, held) {
    const model = held.model;
    const rows = held.rows || user.table[model.table];
    if (user.model != model) {
        model.toRead = rows;
        return;
    }
    await readNow(user, model, rows);
};

// The network goes on. isOnlyLet: the act reads what came by itself
const release = async function (user, isOnlyLet = false) {
    const held = user.held;
    user.held = null;
    await user.page.evaluate(function () { RandomUser.release(); });
    await user.settle();
    if (isOnlyLet) return;
    if (held.kind == "load") return afterRelease(user, held);
    const isWritten = (held.isWritten === null) ? await judgeSave(user, held.model, "", held.mark) : held.isWritten;
    if (held.isTabGone) return user.closeError();
    await endSave(user, held.model, isWritten);
};

// *** THE PLAY

const WEIGHTS = {
    edit: 30, goOnTyping: 10, addRow: 8, deleteRows: 8, undo: 9, redo: 6, discard: 2, paste: 6, copy: 4, valueWindow: 3, menu: 6, save: 12, turnPage: 5, sort: 3,
    filter: 3, refresh: 4, switchTab: 4, closeAndOpenTab: 1, structure: 1, closeWindow: 2, another: 7,
};

const pickAct = function (user) {
    const names = Object.keys(WEIGHTS);
    let rest = user.random() * names.reduce(function (sum, name) { return sum + WEIGHTS[name]; }, 0);
    return names.find(function (name) {
        rest -= WEIGHTS[name];
        return rest < 0;
    });
};

const playOne = async function (user) {
    if (user.model.doubt) {
        const name = user.pick(Object.keys(DOUBT_ACTS));
        const isDone = await DOUBT_ACTS[name](user);
        if (isDone !== false) user.count("in doubt " + name);
        return isDone;
    }
    if (user.isCut) await user.mend();
    if (user.held) {
        if (user.chance(0.35)) {
            user.note("the network goes on");
            return release(user);
        }
        const name = user.pick(Object.keys(HELD_ACTS));
        const isDone = await HELD_ACTS[name](user);
        if (isDone !== false) user.count("waiting " + name);
        return isDone;
    }
    const name = pickAct(user);
    const isDone = await ACTS[name](user);
    if (isDone !== false) user.count(name);
    return isDone;
};

const play = async function (user, count) {
    await user.check();
    for (let step = 0; step < count; step++) {
        await playOne(user);
        await user.check();
    }
    if (user.held) await release(user);
    await user.check();
};

module.exports = { play };
