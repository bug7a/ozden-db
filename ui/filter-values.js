/* Bismillah */

/*

filter-values.js - Ozden DB v0.4

THE LIST OF THE VALUES of a condition "in a list" (filter-dialog.js): the values of the column, each once, with a check
box, or the rows of the other table for a foreign key (the key in a pill and the name of the row). The server reads the
first FILTER_VALUES.limit of them and searches the others; a long read counts its seconds and can be stopped. The values
chosen that are not among them stay at the top. NULL is the last one, for a column that can be NULL.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const FILTER_VALUES = { width: 326, listHeight: 250, padding: 4, limit: 200, searchWait: 250, footHeight: 28 };
const READING_TEXT = "Reading the values…";
const SEARCH_VALUES_TEXT = "Search the values";
const NULL_KEY = "null"; // the key of NULL in the list; a value has "v" before it ("vnull" is a text)

const FilterValues = { count: 0 };

FilterValues.toggle = function (filter, condition) {
    if (Tooltip.isPopoverOf(condition.parts.btnValues)) Tooltip.closePopover();
    else FilterValues.open(filter, condition);
};

FilterValues.open = function (filter, condition) {
    const view = filter.view;
    const columnIndex = view.info.columns.findIndex(function (column) { return column.name == condition.column; });
    const link = TableTab.findLinkOfColumn(view, columnIndex);
    const values = {
        filter: filter,
        condition: condition,
        column: view.info.columns[columnIndex],
        // WHY not a key that compares its values another way (SQLite, NOCASE): "abc" points at the row of "ABC", and the
        // condition would look for "ABC" only. The list has the values of the column itself then
        link: (link && link.comparesAsReferenced) ? null : link,
        labelColumn: "", // the column that names a row of the other table
        labels: new Map(), // a key of the other table -> the name of its row
        hasTwins: false, // SQLite: two rows of the other table may show one key (5 and '5'), so no name is shown
        isWholeRead: false, // every key of the other table was in one answer
        found: [], // the values the server sent last
        hasMore: false,
        text: "", // what they were searched with
        readNumber: 0,
        cancelKey: "", // the key of the read that is asked and not come yet ("": none)
        askedAt: 0,
        error: "",
        isStopped: false,
        searchTimer: null,
        isOpen: true,
    };
    const look = Object.assign({}, Tooltip.looks[STYLE_NAME], { padding: FILTER_VALUES.padding, contentGap: 2, gap: 4 });
    const bubble = Tooltip.openPopover(condition.parts.btnValues, function (box) { FilterValues.createContent(values, box); }, look, "bottom", "", {
        onClose: function () { FilterValues.close(values); },
    });
    bubble.aria = { label: "The values of " + condition.column };
    // WHY: the Tab of the dialog under it would take the focus out of the list
    bubble.on("keydown", function (self, event) { if (event.key == "Tab") event.stopPropagation(); });
    values.txtSearch.focus();
    FilterValues.read(values, "");
    values.list.every(TABLE_LOAD_COUNT_STEP, function () { if (values.cancelKey) FilterValues.paintFoot(values); });
};

FilterValues.close = function (values) {
    clearTimeout(values.searchTimer);
    values.isOpen = false;
    FilterValues.stop(values);
};

// *** THE VIEW

FilterValues.createContent = function (values) {

    values.txtSearch = SearchInput({
        width: FILTER_VALUES.width,
        styleName: STYLE_NAME,
        placeholder: values.link ? "Search " + values.link.referencedTable : SEARCH_VALUES_TEXT,
        onChange: function (self) {
            values.searchTimer = waitAndRun(values.searchTimer, function () { FilterValues.read(values, self.value); }, FILTER_VALUES.searchWait);
        },
    });
    values.txtSearch.txtSearch.on("keydown", function (self, event) {
        if (event.key != "ArrowDown" || !values.list.getItems().length) return;
        event.preventDefault();
        values.list.focusItem(FilterValues.keyOf(values.list.getItems()[0]));
    });

    // ITEMLIST: The values with their check boxes
    values.list = ItemList({
        width: FILTER_VALUES.width,
        height: FILTER_VALUES.listHeight,
        styleName: STYLE_NAME,
        // WHY no line of its own around a chosen row: its check box says it
        style: { box: { border: 0, padding: 0 }, selected: { borderColor: "transparent" }, check: { visible: 0 } },
        selection: "multiple",
        scrollToSelected: 0,
        items: [],
        emptyText: "",
        ariaLabel: "The values of " + values.column.name,
        createItemView: function (item, row) { FilterValues.createRow(values, item, row); },
        onChange: function (self, items) { FilterValues.choose(values, items); },
    });

    // GROUP: How many are chosen, and what can be done
    const foot = HGroup({ width: FILTER_VALUES.width, height: FILTER_VALUES.footHeight, align: "left center", gap: 8, padding: [8, 0], clipContent: 0 });
    foot.css = { borderTop: LINE };
        values.lblFoot = Label({ width: 1, grow: 1, fontSize: SIZE.small, textColor: COLORS.softText, ellipsis: 1 });
        values.lblAction = createTextLink("", function () { values.onAction(); });
    endGroup();

};

// GROUP: The check box and the value (a key of another table: its pill and the name of its row)
FilterValues.createRow = function (values, item, row) {
    row.checkMark = createCheckMark(FilterValues.isChosen(values, item));
    if (item.isNull) {
        Label({ text: "NULL", fontSize: SIZE.text, textColor: COLORS.faintText, italic: 1 });
        return;
    }
    if (values.link) {
        TableTab.createLinkedView({ value: item.value, label: item.value, description: values.labels.get(item.value) || "" }, values.pillWidth);
        return;
    }
    const isEmpty = (item.value === "");
    Label({ plainText: isEmpty ? "(empty)" : TableTab.shortenLabel(item.value), width: 1, grow: 1, fontSize: SIZE.text, textColor: isEmpty ? COLORS.faintText : COLORS.text, ellipsis: 1 });
};

// *** THE VALUES CHOSEN

FilterValues.keyOf = function (item) {
    return item.key;
};

FilterValues.isChosen = function (values, item) {
    const condition = values.condition;
    return item.isNull ? condition.withNull : condition.values.includes(item.value);
};

// The values of the list: the chosen ones that are not among the found ones first (not while something is searched),
// NULL last
FilterValues.makeItems = function (values) {
    const condition = values.condition;
    const isSearched = (values.text.trim() != "");
    const others = isSearched ? [] : condition.values.filter(function (value) { return !values.found.includes(value); });
    const items = others.concat(values.found).map(function (value) { return { key: "v" + value, value: value }; });
    // WHY not for "not in a list": NULL is never in it, and the note under the row says what becomes of its rows
    const hasNull = values.column.isNullable && condition.ask == "inList" && !isSearched;
    if (hasNull) items.push({ key: NULL_KEY, value: "", isNull: true });
    return items;
};

FilterValues.showItems = function (values) {
    const items = FilterValues.makeItems(values);
    if (values.link) values.pillWidth = TableTab.findPillWidth(items.map(function (item) { return { label: item.value }; }));
    values.list.emptyText = values.cancelKey ? "" : "No values";
    values.list.setItems(items);
    const chosen = items.filter(function (item) { return FilterValues.isChosen(values, item); });
    values.list.setSelected(chosen.map(FilterValues.keyOf), 1);
};

// items: the rows that are checked now. The chosen values that are not in the list stay
FilterValues.choose = function (values, items) {
    const condition = values.condition;
    const shown = values.list.getItems().filter(function (item) { return !item.isNull; }).map(function (item) { return item.value; });
    const checked = items.filter(function (item) { return !item.isNull; }).map(function (item) { return item.value; });
    const kept = condition.values.filter(function (value) { return !shown.includes(value) || checked.includes(value); });
    condition.values = kept.concat(checked.filter(function (value) { return !kept.includes(value); }));
    if (values.list.getItem(NULL_KEY)) condition.withNull = items.some(function (item) { return item.isNull; });
    FilterValues.onChosen(values);
};

FilterValues.onChosen = function (values) {
    values.list.getItems().forEach(function (item) {
        values.list.getRow(item.key).checkMark.setOn(FilterValues.isChosen(values, item));
    });
    FilterValues.paintFoot(values);
    FilterDialog.paintValues(values.condition);
    FilterDialog.refresh(values.filter);
};

FilterValues.clear = function (values) {
    values.condition.values = [];
    if (values.condition.ask == "inList") values.condition.withNull = false;
    values.list.setSelected([], 1);
    FilterValues.onChosen(values);
};

// *** THE FOOT: what is read or chosen, and one thing to do

FilterValues.paintFoot = function (values) {
    const set = function (text, color, actionText, onAction) {
        values.lblFoot.plainText = text;
        values.lblFoot.textColor = color;
        values.lblAction.plainText = actionText;
        values.lblAction.visible = actionText ? 1 : 0;
        values.onAction = onAction;
    };
    const readAgain = function () { FilterValues.read(values, values.txtSearch.value); };
    if (values.cancelKey) {
        const seconds = Math.round((Date.now() - values.askedAt) / 1000);
        set(READING_TEXT + (seconds ? " " + seconds + " s" : ""), COLORS.softText, "Stop", function () { FilterValues.stop(values); });
        return;
    }
    if (values.error) return set(values.error, COLORS.danger, "Read again", readAgain);
    if (values.isStopped) return set("Stopped: the values were not read.", COLORS.softText, "Read again", readAgain);
    const count = values.condition.values.length + (values.condition.withNull && values.condition.ask == "inList" ? 1 : 0);
    const parts = [count ? formatCount(count) + " chosen" : "None chosen"];
    if (values.hasMore) parts.push("the first " + FILTER_VALUES.limit + " values");
    if (values.hasTwins) parts.push("no names: 5 and '5' may be two rows");
    set(parts.join(" · "), COLORS.softText, count ? "Clear" : "", function () { FilterValues.clear(values); });
};

// *** THE READ

FilterValues.read = async function (values, text) {
    FilterValues.stop(values);
    const number = ++values.readNumber;
    const key = "values-" + (++FilterValues.count);
    values.cancelKey = key;
    values.askedAt = Date.now();
    values.error = "";
    values.isStopped = false;
    FilterValues.paintFoot(values);
    const hadLabel = Boolean(values.labelColumn);
    TableTab.waitedKeys.add(key);
    let answer = null;
    let error = "";
    try {
        answer = await (values.link ? FilterValues.askLinked(values, text, key) : FilterValues.askValues(values, text, key));
    } catch (reason) {
        error = String(reason);
    }
    TableTab.waitedKeys.delete(key);
    // WHY the number: an older answer that comes late must not cover a newer one
    if (number != values.readNumber || !values.isOpen) return;
    values.cancelKey = "";
    values.error = error;
    // WHY again: a text written before the first list came was looked for in the keys alone, not in the names
    if (answer && values.link && !hadLabel && values.labelColumn && text.trim()) return FilterValues.read(values, text);
    if (answer) {
        values.found = answer.values;
        values.hasMore = answer.hasMore;
        values.text = text;
        FilterValues.showItems(values);
    }
    FilterValues.paintFoot(values);
};

FilterValues.askValues = function (values, text, key) {
    const view = values.filter.view;
    return Backend.columnValues(values.filter.handle, { database: view.database, table: view.table, column: values.column.name, search: text, limit: FILTER_VALUES.limit, cancelKey: key });
};

// The rows of the other table a foreign key can point at (as the list of its cell: TableTab.searchLinkedRows). WHY no names
// when a key of them may be there as a number and as a text: the condition finds both 5 and '5', so a name would stand for
// the rows of another one too
FilterValues.askLinked = async function (values, text, key) {
    const handle = values.filter.handle;
    const keyColumn = values.link.referencedColumns[0];
    const columns = values.labelColumn ? [keyColumn, values.labelColumn] : [keyColumn];
    const filter = await Backend.searchFilter(handle, columns, text);
    const page = await TableTab.askLinkedPage(handle, values, filter, FILTER_VALUES.limit, key);
    if (!values.labelColumn) values.labelColumn = TableTab.findLabelColumn(page.info, keyColumn);
    const rows = TableTab.readLinkedRows(page, keyColumn, values.labelColumn);
    if (!text.trim() && page.rows.length < FILTER_VALUES.limit) values.isWholeRead = true;
    const referenced = page.info.columns.find(function (column) { return column.name == keyColumn; });
    const mayHaveTwins = !values.isWholeRead && TableTab.keepsBoth(referenced.typeName);
    if (rows.some(function (row) { return row.isText || (mayHaveTwins && TableTab.isShownNumber(row.key)); })) {
        values.link = null;
        values.hasTwins = true;
        values.txtSearch.setPlaceholder(SEARCH_VALUES_TEXT);
        return FilterValues.askValues(values, text, key);
    }
    rows.forEach(function (row) { values.labels.set(row.key, row.label); });
    return { values: rows.map(function (row) { return row.key; }), hasMore: page.rows.length >= FILTER_VALUES.limit };
};

FilterValues.stop = function (values) {
    if (!values.cancelKey) return;
    TableTab.stopQuery(values.filter.handle, values.cancelKey);
    values.readNumber++;
    values.cancelKey = "";
    values.isStopped = true;
    if (values.isOpen) FilterValues.paintFoot(values);
};
