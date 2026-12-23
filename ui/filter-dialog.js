/* Bismillah */

/*

filter-dialog.js - Ozden DB v0.4

THE WINDOW OF THE CONDITIONS: the WHERE of a table made with rows in place of SQL. It opens from the first button in the
WHERE field and from the menu of a cell (Filter between..., Filter by a list...).
- A condition is a row, changed in its place: AND / OR, the column, what is asked of it (by the kind of the column), the
  value, a cross. A condition written by hand that is none of these stays as it was, in a row of SQL.
- Conditions joined with AND stand in a frame when there is an OR: a frame is a pair of parentheses.
- Rust writes the SQL (Backend.filterText: the page never builds SQL) and reads it back into rows (Backend.filterRows);
  the preview shows it while the rows change. Apply puts it into the WHERE field and reads the rows.
- What a person may not expect is said under its row: the rows with NULL a "not equal" leaves out (one press takes them
  in), the hours of the last day of a range.
- "In a list": the values of the column (the rows of the other table for a foreign key: the key and the name), searched
  on the server, in filter-values.js.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const FILTER_DIALOG = { width: 720, previewDelay: 200, rowsMaxHeight: 284, rowGap: 8, barRoom: 12, quietPadding: 10 };
const FILTER_ROW = { gap: 6, noteGap: 4, joinWidth: 76, columnWidth: 140, askWidth: 116, calendarRoom: 32 };
const FILTER_FRAME = { padding: 8, gap: 8 };
const FILTER_LIST_WIDTH = { column: 260, ask: 140 };
const FILTER_LIST_HEIGHT = 400; // px: every ask of a column is seen without a scroll
const SQL_COLUMN = "\u0000SQL"; // the choice "Write SQL…" of the list of the columns (no column has this name)

// What can be asked (FilterAsk of Rust), as it stands in a row
const ASK_LABELS = {
    equals: "=", notEquals: "≠", less: "<", lessOrEqual: "≤", greater: ">", greaterOrEqual: "≥", between: "between",
    contains: "contains", startsWith: "starts with", endsWith: "ends with", inList: "in a list", notInList: "not in a list",
    isNull: "is NULL", isNotNull: "is not NULL",
};
// The asks of each kind of column (Rust takes the same: filter.rs)
const ASKS_OF_ORDER = ["equals", "notEquals", "less", "lessOrEqual", "greater", "greaterOrEqual", "between", "inList", "notInList", "isNull", "isNotNull"];
const ASKS_OF_NULL = ["isNull", "isNotNull"];
const ASKS_OF_KIND = {
    text: ["equals", "notEquals", "contains", "startsWith", "endsWith", "inList", "notInList", "isNull", "isNotNull"],
    number: ASKS_OF_ORDER,
    date: ASKS_OF_ORDER,
    json: ASKS_OF_NULL,
    binary: ASKS_OF_NULL,
};
const LIST_ASKS = ["inList", "notInList"];
const PART_ASKS = ["contains", "startsWith", "endsWith"];
const NOT_ASKS = ["notEquals", "notInList"];

const FilterDialog = { opened: null };

// *** OPEN

// The conditions of the field (also a text not applied yet). newCondition: a row to add (the menu of a cell), or null
FilterDialog.open = async function (view, newCondition = null) {
    if (FilterDialog.opened) return;
    if (!view.info) {
        setStatus("The columns of the table are not read yet.", "warn", EDIT_WARNING_MS);
        return;
    }
    const handle = App.open.handle;
    const columns = view.info.columns.map(function (column) { return { name: column.name, kind: column.kind, typeName: column.typeName, baseType: column.baseType }; });
    let conditions = [];
    try {
        conditions = await Backend.filterRows(handle, columns, view.txtWhere.value);
    } catch (error) {
        showError(error);
        return;
    }
    if (!isOpenHandle(handle) || FilterDialog.opened) return;
    if (newCondition) conditions.push(newCondition);
    if (!conditions.length) conditions.push(FilterDialog.makeCondition());
    const filter = { view: view, handle: handle, columns: columns, conditions: conditions, previewTimer: null, previewNumber: 0, rowErrors: [] };
    FilterDialog.opened = filter;
    FilterDialog.createDialog(filter);
    if (newCondition) FilterDialog.focusNew(newCondition);
    else if (!conditions[0].column && conditions[0].ask != "sql") conditions[0].parts.selColumn.focus();
};

FilterDialog.makeCondition = function (changes = {}) {
    return Object.assign({ isOr: false, column: "", ask: "equals", values: [], withNull: false }, changes);
};

// What the two lines of the menu of a cell add: the value of the cell is the first one of a range, or chosen in a list
FilterDialog.makeRange = function (column, value) {
    // WHY only the day of a date: a range of days takes their hours in
    const day = (column.kind == "date") ? CellValues.readDatePart(value) : "";
    return FilterDialog.makeCondition({ column: column.name, ask: "between", values: [day || value, ""] });
};

FilterDialog.makeList = function (column, value) {
    const isNull = (value === null);
    return FilterDialog.makeCondition({ column: column.name, ask: "inList", values: isNull ? [] : [value], withNull: isNull });
};

FilterDialog.focusNew = function (condition) {
    const parts = condition.parts;
    if (parts.btnValues) FilterValues.open(FilterDialog.opened, condition);
    else if (parts.fields.length) parts.fields[parts.fields.length - 1].focus();
};

// *** THE WINDOW

FilterDialog.createDialog = function (filter) {
    filter.dialog = Dialog({
        styleName: STYLE_NAME,
        width: FILTER_DIALOG.width,
        titleText: "The rows of " + filter.view.table + " where…",
        content: function () {
            // GROUP: The conditions (more than fit: they scroll, the preview and the buttons stay)
            filter.frame = VGroup({ width: "100%", height: "auto", align: "left top", gap: 0, clipContent: 0 });
            endGroup();
            filter.btnAdd = createQuietButton("Add a condition", "plus", function () { FilterDialog.addCondition(filter); });
            // WHY: its line comes only under the mouse, so its icon stands under the rows
            filter.btnAdd.css = { alignSelf: "flex-start", marginLeft: "-" + FILTER_DIALOG.quietPadding + "px" };
            FilterDialog.createPreview(filter);
        },
        buttons: [
            { key: "clear", text: "Clear all", type: "secondary", align: "left", onClick: function () { return FilterDialog.clearAll(filter); } },
            { key: "cancel", text: "Cancel", type: "secondary" },
            { key: "apply", text: "Apply", type: "primary", onClick: function () { return FilterDialog.apply(filter); } },
        ],
        onClose: function () { FilterDialog.forget(filter); },
    });
    FilterDialog.drawConditions(filter);
    FilterDialog.refresh(filter);
    const openedConditions = FilterDialog.describeConditions(filter);
    askBeforeTextIsLost(filter.dialog, function () { return FilterDialog.describeConditions(filter) != openedConditions; }, confirmFieldsLost);
};

// The conditions as one text, to see whether they were changed. WHY not the empty ones: a condition added and left with
// no column is nothing written
FilterDialog.describeConditions = function (filter) {
    const written = filter.conditions.filter(function (condition) { return condition.column || (condition.ask == "sql" && condition.values[0]); });
    return JSON.stringify(written.map(function (condition) {
        return [condition.isOr, condition.column, condition.ask, condition.values, condition.withNull];
    }));
};

FilterDialog.forget = function (filter) {
    Tooltip.closePopover();
    clearTimeout(filter.previewTimer);
    filter.previewNumber++;
    if (FilterDialog.opened === filter) FilterDialog.opened = null;
};

// LABEL: The SQL Rust wrote from the rows, in its colors, or why there is none
FilterDialog.createPreview = function (filter) {
    filter.lblPreview = Label({
        width: "100%",
        padding: [10, 8],
        fontSize: SIZE.small,
        fontFamily: CODE_FONT,
        textColor: COLORS.text,
        color: COLORS.hover,
        round: 4,
        lineHeight: "1.5",
        selectable: 1,
    });
    filter.lblPreview.css = { whiteSpace: "pre-wrap", wordBreak: "break-word", boxSizing: "border-box", flexShrink: "0" };
};

FilterDialog.addCondition = function (filter) {
    const condition = FilterDialog.makeCondition();
    filter.conditions.push(condition);
    FilterDialog.drawConditions(filter);
    FilterDialog.refresh(filter);
    filter.rowsBox.elem.scrollTop = filter.rowsBox.elem.scrollHeight;
    condition.parts.selColumn.open();
};

FilterDialog.removeCondition = function (filter, condition) {
    filter.conditions = filter.conditions.filter(function (one) { return one !== condition; });
    FilterDialog.drawConditions(filter);
    FilterDialog.refresh(filter);
    filter.btnAdd.elem.focus();
};

// (false: the window stays open)
FilterDialog.clearAll = function (filter) {
    filter.conditions = [];
    FilterDialog.drawConditions(filter);
    FilterDialog.refresh(filter);
    return false;
};

// The text goes into the WHERE field and is applied, as Enter in the field does
FilterDialog.apply = async function (filter) {
    const text = await FilterDialog.writeText(filter);
    if (text === null) return false;
    const view = filter.view;
    TableTab.setWhereText(view, text);
    // WHY after: this window closes first, then the rows ask about changes not saved
    view.box.after(0, function () { TableTab.applyFilter(view, text); });
    return true;
};

// *** THE ROWS

FilterDialog.drawConditions = function (filter) {
    Tooltip.closePopover();
    const scrollTop = filter.rowsBox ? filter.rowsBox.elem.scrollTop : 0;
    if (filter.rowsBar) filter.rowsBar.destroy();
    if (filter.rowsBox) filter.rowsBox.remove();
    const groups = FilterDialog.groupConditions(filter.conditions);
    createIn(filter.frame, function () {
        filter.rowsBox = VGroup({ width: "100%", height: "auto", align: "left top", gap: FILTER_DIALOG.rowGap, visible: filter.conditions.length ? 1 : 0 });
        filter.rowsBox.scrollY = 1;
            groups.forEach(function (conditions) {
                if (groups.length > 1) FilterDialog.drawFrame(filter, conditions);
                else FilterDialog.drawRows(filter, conditions);
            });
        endGroup();
        filter.rowsBox.css = { maxHeight: FILTER_DIALOG.rowsMaxHeight + "px" };
    });
    const isScrolling = (filter.rowsBox.elem.scrollHeight > filter.rowsBox.elem.clientHeight);
    // WHY: the crosses at the end of the rows stand beside the bar, not under it
    if (isScrolling) filter.rowsBox.css = { paddingRight: FILTER_DIALOG.barRoom + "px" };
    filter.rowsBar = createIn(filter.frame, function () {
        return ScrollBar(Object.assign({ scrollableBox: filter.rowsBox }, ItemList.styles[STYLE_NAME].scrollBar));
    });
    filter.rowsBox.elem.scrollTop = scrollTop;
};

// [[the conditions joined with AND], ...]: an OR starts a new group
FilterDialog.groupConditions = function (conditions) {
    const groups = [];
    conditions.forEach(function (condition, index) {
        if (index == 0 || condition.isOr) groups.push([]);
        groups[groups.length - 1].push(condition);
    });
    return groups;
};

// GROUP: The conditions that go together beside an OR (a pair of parentheses in the SQL)
FilterDialog.drawFrame = function (filter, conditions) {
    VGroup({ width: "100%", height: "auto", align: "left top", gap: FILTER_FRAME.gap, padding: FILTER_FRAME.padding, round: 4, border: SIZE.line, borderColor: COLORS.line, shrink: 0, clipContent: 0 });
        FilterDialog.drawRows(filter, conditions);
    endGroup();
};

FilterDialog.drawRows = function (filter, conditions) {
    conditions.forEach(function (condition) { FilterDialog.drawCondition(filter, condition); });
};

// GROUP: A condition and, under its value, what is said about it. condition.parts: the objects of its row
FilterDialog.drawCondition = function (filter, condition) {
    const parts = { fields: [], btnValues: null, selColumn: null };
    condition.parts = parts;
    VGroup({ width: "100%", height: "auto", align: "left top", gap: FILTER_ROW.noteGap, shrink: 0, clipContent: 0 });
        parts.row = HGroup({ width: "100%", height: "auto", align: "left center", gap: FILTER_ROW.gap, clipContent: 0 });
            FilterDialog.drawJoin(filter, condition);
            parts.selColumn = FilterDialog.drawColumn(filter, condition);
            if (condition.ask == "sql") FilterDialog.drawSqlField(filter, condition);
            else if (condition.column) FilterDialog.drawAskAndValue(filter, condition);
            else FilterDialog.drawRoom();
            FilterDialog.createQuietIcon("cross", "Remove the condition", function () { FilterDialog.removeCondition(filter, condition); });
        endGroup();
        FilterDialog.createNote(filter, condition);
    endGroup();
};

// SMARTBUTTON: An icon with no line around it (the line comes under the mouse)
FilterDialog.createQuietIcon = function (iconName, name, onClick) {
    const button = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon(iconName), ariaLabel: name, style: { box: { borderColor: "transparent" } }, onClick: onClick });
    button.tooltip = Tooltip({ target: button, hintText: name, hintPosition: "bottom", styleName: STYLE_NAME });
    button.shrink = 0;
    return button;
};

// BOX: The room that pushes the cross to the end of the row
FilterDialog.drawRoom = function () {
    return Box({ width: 1, height: 1, grow: 1, color: "transparent" });
};

// The word before a condition: WHERE at the first one, else AND / OR to choose
FilterDialog.drawJoin = function (filter, condition) {
    if (filter.conditions[0] === condition) {
        Label({ text: "WHERE", width: FILTER_ROW.joinWidth, fontSize: SIZE.small, fontFamily: CODE_FONT, textColor: COLORS.keyword, shrink: 0 });
        return;
    }
    const select = SelectBox({
        width: FILTER_ROW.joinWidth,
        styleName: STYLE_NAME,
        searchable: 0,
        panelMinWidth: FILTER_ROW.joinWidth,
        options: [{ value: "and", label: "AND" }, { value: "or", label: "OR" }],
        value: condition.isOr ? "or" : "and",
        ariaLabel: "AND or OR",
        onChange: function (self) {
            condition.isOr = (self.value == "or");
            FilterDialog.redrawLater(filter);
        },
    });
    select.shrink = 0;
};

// WHY later: a row is drawn again after the list whose choice changed it is closed
FilterDialog.redrawLater = function (filter, onDrawn = null) {
    filter.frame.after(0, function () {
        FilterDialog.drawConditions(filter);
        FilterDialog.refresh(filter);
        if (onDrawn) onDrawn();
    });
};

// SELECTBOX: The columns of the table with their types, and the choice to write SQL
FilterDialog.drawColumn = function (filter, condition) {
    const options = filter.view.info.columns.map(function (column) {
        return { value: column.name, label: column.name, typeName: column.typeName, isKey: column.isKey };
    });
    options.push({ value: SQL_COLUMN, label: "Write SQL…", typeName: "" });
    const isSql = (condition.ask == "sql");
    const select = SelectBox({
        width: FILTER_ROW.columnWidth,
        styleName: STYLE_NAME,
        options: options,
        value: isSql ? SQL_COLUMN : (condition.column || null),
        placeholder: "Column",
        panelMinWidth: FILTER_LIST_WIDTH.column,
        ariaLabel: "Column",
        createItemView: FilterDialog.createColumnRow,
        createValueView: function (option) {
            Label({ plainText: (option.value == SQL_COLUMN) ? "SQL" : option.label, width: 1, grow: 1, fontSize: SIZE.text, textColor: COLORS.text, ellipsis: 1 });
        },
        onChange: function (self) { FilterDialog.chooseColumn(filter, condition, self.value); },
    });
    select.shrink = 0;
    return select;
};

FilterDialog.createColumnRow = function (option) {
    const isSql = (option.value == SQL_COLUMN);
    if (option.isKey) {
        const icon = Icon({ width: SIZE.iconSize, height: SIZE.iconSize, shrink: 0 });
        icon.load(lineIcon("key", TableTab.keyIconColor()));
    }
    Label({ plainText: option.label, width: 1, grow: 1, fontSize: SIZE.text, textColor: isSql ? COLORS.softText : COLORS.text, ellipsis: 1 });
    Label({ plainText: option.typeName, fontSize: SIZE.small, textColor: COLORS.faintText, shrink: 0 });
};

// Another column: what is asked stays when the new column takes it, and its values when they are of the same kind
FilterDialog.chooseColumn = function (filter, condition, name) {
    const oldColumn = FilterDialog.findColumn(filter, condition.column);
    if (name == SQL_COLUMN) {
        Object.assign(condition, { column: "", ask: "sql", values: [""], withNull: false });
    } else {
        const column = FilterDialog.findColumn(filter, name);
        const asks = ASKS_OF_KIND[column.kind];
        const isSameKind = Boolean(oldColumn) && oldColumn.kind == column.kind;
        const isList = LIST_ASKS.includes(condition.ask);
        condition.column = name;
        if (!asks.includes(condition.ask)) condition.ask = asks.includes("equals") ? "equals" : "isNotNull";
        // WHY not the values of a list: they are the ones of the other column
        if (!isSameKind || isList) condition.values = [];
        condition.withNull = false;
    }
    FilterDialog.redrawLater(filter, function () { FilterDialog.focusValue(condition); });
};

FilterDialog.findColumn = function (filter, name) {
    return filter.view.info.columns.find(function (column) { return column.name == name; }) || null;
};

FilterDialog.focusValue = function (condition) {
    const parts = condition.parts;
    if (parts.fields.length) parts.fields[0].focus();
    else if (parts.btnValues) parts.btnValues.elem.focus();
    else if (parts.selAsk) parts.selAsk.focus();
};

FilterDialog.drawAskAndValue = function (filter, condition) {
    const column = FilterDialog.findColumn(filter, condition.column);
    condition.parts.selAsk = FilterDialog.drawAsk(filter, condition, column);
    if (ASKS_OF_NULL.includes(condition.ask)) return FilterDialog.drawRoom();
    if (LIST_ASKS.includes(condition.ask)) return FilterDialog.drawValuesButton(filter, condition);
    const choices = CellValues.readChoices(column, TableTab.connectionKind());
    const isEquality = (condition.ask == "equals" || condition.ask == "notEquals");
    if (isEquality && choices.length) return FilterDialog.drawChoice(filter, condition, choices);
    FilterDialog.drawField(filter, condition, column, 0);
    if (condition.ask != "between") return;
    Label({ text: "and", fontSize: SIZE.small, textColor: COLORS.softText, shrink: 0 });
    FilterDialog.drawField(filter, condition, column, 1);
};

// SELECTBOX: What is asked of the column
FilterDialog.drawAsk = function (filter, condition, column) {
    const select = SelectBox({
        width: FILTER_ROW.askWidth,
        styleName: STYLE_NAME,
        searchable: 0,
        panelMinWidth: FILTER_LIST_WIDTH.ask,
        panelMaxHeight: FILTER_LIST_HEIGHT,
        options: ASKS_OF_KIND[column.kind].map(function (ask) { return { value: ask, label: ASK_LABELS[ask] }; }),
        value: condition.ask,
        ariaLabel: "What is asked of " + column.name,
        onChange: function (self) { FilterDialog.chooseAsk(filter, condition, self.value); },
    });
    select.shrink = 0;
    return select;
};

FilterDialog.chooseAsk = function (filter, condition, ask) {
    const wasList = LIST_ASKS.includes(condition.ask);
    const isList = LIST_ASKS.includes(ask);
    const written = condition.values.filter(function (value) { return value !== ""; });
    // WHY: a value written stays the first one; many values of a list have no place in one field
    if (wasList && !isList) condition.values = (written.length == 1) ? written : [];
    if (!wasList && isList) condition.values = written;
    condition.ask = ask;
    condition.withNull = false;
    FilterDialog.redrawLater(filter, function () { FilterDialog.focusValue(condition); });
};

// SELECTBOX: The value of a column that has only a few (an ENUM, yes / no)
FilterDialog.drawChoice = function (filter, condition, choices) {
    const value = condition.values.length ? condition.values[0] : null;
    const isListed = choices.some(function (choice) { return choice.value === value; });
    const options = (value === null || isListed) ? choices : [{ value: value, label: value }].concat(choices);
    const select = SelectBox({
        width: 1,
        styleName: STYLE_NAME,
        options: options,
        value: value,
        ariaLabel: "The value of " + condition.column,
        onChange: function (self) {
            condition.values = [self.value];
            FilterDialog.refresh(filter);
        },
    });
    select.css = { flex: "1 1 0px", minWidth: "0px" };
    condition.parts.fields.push(select);
};

// BOX: A field of a value (index: the first or the second one of a range), the button of the calendar over its end
FilterDialog.drawField = function (filter, condition, column, index) {
    const hasCalendar = TableTab.hasCalendar(column) && !PART_ASKS.includes(condition.ask);
    const box = startBox({ width: "auto", height: SIZE.control, color: "transparent", clipContent: 0 });
    box.css = { flex: "1 1 0px", minWidth: "0px" };
        const field = FilterDialog.createTextField(filter, condition, index);
        if (hasCalendar) {
            field.input.inputElement.style.paddingRight = FILTER_ROW.calendarRoom + "px";
            FilterDialog.drawCalendarButton(field, column);
        }
    endBox();
    condition.parts.fields.push(FilterDialog.describeField(field));
};

// What a row asks of its field: the focus, and the red edge of a wrong value (why is under the row)
FilterDialog.describeField = function (field) {
    let isRight = true;
    field.isValid = function () { return isRight; };
    return {
        focus: function () { field.input.inputElement.focus(); },
        setWrong: function (isWrong) {
            isRight = !isWrong;
            field.showWarningIfNotValid(isRight);
            field.input.inputElement.setAttribute("aria-invalid", isWrong ? "true" : "false");
        },
    };
};

FilterDialog.createTextField = function (filter, condition, index) {
    const names = ["The value", "The last value"];
    const field = TextField({
        left: 0,
        top: 0,
        width: "100%",
        styleName: STYLE_NAME,
        titleText: "",
        titlePosition: "above",
        placeholder: "",
        value: condition.values[index] || "",
        maxLength: 0,
        warningText: "",
        warningBallSize: 0, // only its edge: the error stands under the row
        onChange: function (self) {
            condition.values[index] = self.value;
            FilterDialog.refresh(filter);
        },
    });
    const input = field.input.inputElement;
    // WHY: a value of a table is data, not prose: no lines under its words
    input.spellcheck = false;
    input.setAttribute("aria-label", names[index] + " of " + (condition.column || "SQL"));
    field.input.on("keydown", function (self, event) {
        if (event.key != "Enter" || event.isComposing) return;
        event.preventDefault();
        filter.dialog.getButton("apply").elem.click();
    });
    return field;
};

// TEXTFIELD: A condition of the person's own, as it was written
FilterDialog.drawSqlField = function (filter, condition) {
    const box = startBox({ width: "auto", height: SIZE.control, color: "transparent", clipContent: 0 });
    box.css = { flex: "1 1 0px", minWidth: "0px" };
        const field = FilterDialog.createTextField(filter, condition, 0);
        field.input.inputElement.style.fontFamily = CODE_FONT;
        field.input.inputElement.style.fontSize = SIZE.small + "px";
        field.setPlaceholder("Ex: id IN (SELECT customer_id FROM orders)");
    endBox();
    condition.parts.fields.push(FilterDialog.describeField(field));
};

// SMARTBUTTON: A day from a calendar; the time written after the day stays
FilterDialog.drawCalendarButton = function (field, column) {
    const button = FilterDialog.createQuietIcon("calendar", "Choose a day of " + column.name, function () {
        Tooltip.openPopover(button, function () {
            DatePicker({
                inline: 1,
                date: CellValues.readDatePart(field.value) || null,
                showClearButton: 0,
                styleName: STYLE_NAME,
                onChange: function (self) {
                    if (!self.value) return;
                    // WHY as a date: a day alone takes its hours in where it ends a range
                    field.setValue(CellValues.putDate(field.value, self.value, { form: "date" }));
                    field.onChange(field);
                    Tooltip.closePopover();
                    field.input.inputElement.focus();
                },
            });
        }, { padding: 0, border: 0, color: COLORS.ground, arrow: 0, round: 4 });
    });
    button.css = { position: "absolute", left: "auto", right: "0px", top: "0px" };
};

// GROUP: The values chosen in the list, and the arrow of a list (it opens filter-values.js)
FilterDialog.drawValuesButton = function (filter, condition) {
    const open = function () { FilterValues.toggle(filter, condition); };
    const button = HGroup({ width: "auto", height: SIZE.control, align: "left center", gap: FILTER_ROW.gap, padding: [10, 0], color: "transparent", round: 4, border: SIZE.line, borderColor: COLORS.edge, role: "button", tabIndex: 0 });
    button.css = { flex: "1 1 0px", minWidth: "0px", boxSizing: "border-box" };
    button.clickable = 1;
    button.cursor = "pointer";
        button.lblValues = Label({ width: 1, grow: 1, fontSize: SIZE.text, textColor: COLORS.text, ellipsis: 1 });
        const icon = Icon({ width: SIZE.iconSize, height: SIZE.iconSize, shrink: 0 });
        icon.load(lineIcon("chevronDown", COLORS.icon));
    endGroup();
    button.on("click", open);
    button.on("keydown", function (self, event) {
        if (!["Enter", " ", "ArrowDown"].includes(event.key)) return;
        event.preventDefault();
        open();
    });
    button.onHoverChange(function (self, isOver) { button.borderColor = isOver ? COLORS.text : COLORS.edge; });
    condition.parts.btnValues = button;
    FilterDialog.paintValues(condition);
};

FilterDialog.paintValues = function (condition) {
    const label = condition.parts.btnValues.lblValues;
    const shown = condition.values.map(function (value) { return (value === "") ? "(empty)" : value; });
    if (condition.withNull && condition.ask == "inList") shown.push("NULL");
    label.plainText = shown.length ? shown.join(", ") : "Choose the values";
    label.textColor = shown.length ? COLORS.text : COLORS.faintText;
    condition.parts.btnValues.aria = { label: "The values of " + condition.column + ": " + (shown.join(", ") || "none") };
};

// *** WHAT IS SAID UNDER A ROW

FilterDialog.createNote = function (filter, condition) {
    const parts = condition.parts;
    parts.note = HGroup({ width: "100%", height: "auto", align: "left center", gap: FILTER_ROW.gap, visible: 0, clipContent: 0 });
    parts.note.css = { paddingLeft: (FILTER_ROW.joinWidth + FILTER_ROW.gap) + "px" };
        parts.lblNote = Label({ fontSize: SIZE.small, textColor: COLORS.softText });
        parts.lblAction = createTextLink("", function () { if (parts.onAction) parts.onAction(); });
    endGroup();
};

// note: { text, isError, actionText, onAction } or null
FilterDialog.paintNote = function (condition, note) {
    const parts = condition.parts;
    parts.note.elem.style.display = note ? "flex" : "none";
    parts.note.visible = note ? 1 : 0;
    parts.fields.forEach(function (field) { if (field.setWrong) field.setWrong(Boolean(note && note.isError)); });
    if (!note) return;
    parts.lblNote.plainText = note.text;
    parts.lblNote.textColor = note.isError ? COLORS.danger : COLORS.softText;
    parts.lblAction.plainText = note.actionText || "";
    parts.lblAction.visible = note.actionText ? 1 : 0;
    parts.onAction = note.onAction || null;
};

FilterDialog.findNote = function (filter, condition, error) {
    if (error) return { text: error, isError: 1 };
    const column = FilterDialog.findColumn(filter, condition.column);
    if (!column || FilterDialog.isWaiting(filter, condition)) return null;
    return FilterDialog.findNullNote(filter, condition, column) || FilterDialog.findDayNote(filter, condition, column) || FilterDialog.findEmptyNote(condition, column);
};

// NULL is not equal and not different to any value: a "not equal" leaves its rows out without a word
FilterDialog.findNullNote = function (filter, condition, column) {
    const setWithNull = function (withNull) {
        condition.withNull = withNull;
        FilterDialog.refresh(filter);
    };
    if (condition.withNull && condition.ask != "inList") {
        return { text: "The rows whose " + column.name + " is NULL are shown too.", actionText: "Leave them out", onAction: function () { setWithNull(false); } };
    }
    if (!NOT_ASKS.includes(condition.ask) || !column.isNullable) return null;
    return { text: "The rows whose " + column.name + " is NULL are not shown.", actionText: "Show them too", onAction: function () { setWithNull(true); } };
};

// A day alone in a column that keeps the hours too: where the day begins and ends
FilterDialog.findDayNote = function (filter, condition, column) {
    if (CellValues.readType(column, TableTab.connectionKind()).form != "datetime") return null;
    const last = String(condition.values[condition.values.length - 1] || "").trim();
    const isDay = (CellValues.readDatePart(last) === last);
    if (!isDay) return null;
    if (condition.ask == "between") return { text: "To the end of " + last + ": its hours are in." };
    if (condition.ask == "lessOrEqual") return { text: "To the first moment of " + last + ": its hours are not in." };
    if (condition.ask == "greater") return { text: "From the first moment of " + last + " on: its hours are in." };
    if (condition.ask != "equals") return null;
    const showWholeDay = function () {
        Object.assign(condition, { ask: "between", values: [last, last] });
        FilterDialog.redrawLater(filter);
    };
    return { text: "Only the first moment of " + last + ", 00:00.", actionText: "The whole day", onAction: showWholeDay };
};

FilterDialog.findEmptyNote = function (condition, column) {
    const isEmpty = (condition.ask == "equals" || condition.ask == "notEquals") && !condition.values[0];
    return (isEmpty && column.kind == "text") ? { text: "An empty text: not NULL, and not a space." } : null;
};

// *** THE CHECK AND THE PREVIEW

// A row that is not whole yet: no column, no value. (An empty text is a value of a text: name = '')
FilterDialog.isWaiting = function (filter, condition) {
    const values = condition.values.map(function (value) { return String(value).trim(); });
    if (condition.ask == "sql") return !values[0];
    const column = FilterDialog.findColumn(filter, condition.column);
    if (!column) return true;
    if (ASKS_OF_NULL.includes(condition.ask)) return false;
    if (LIST_ASKS.includes(condition.ask)) return !values.length && !condition.withNull;
    if (condition.ask == "between") return !values[0] || !values[1];
    if (PART_ASKS.includes(condition.ask)) return !condition.values[0];
    const hasChoices = CellValues.readChoices(column, TableTab.connectionKind()).length > 0;
    return !values[0] && (column.kind != "text" || (hasChoices && !condition.values.length));
};

// "" or why a date is not one (Rust checks the numbers). WHY not the digits of a second: a moment between two that
// the column keeps is right to compare with
FilterDialog.checkDates = function (filter, condition) {
    const column = FilterDialog.findColumn(filter, condition.column);
    if (!column || column.kind != "date" || LIST_ASKS.includes(condition.ask) || ASKS_OF_NULL.includes(condition.ask)) return "";
    const type = Object.assign({}, CellValues.readType(column, TableTab.connectionKind()), { secondDigits: MOST_SECOND_DIGITS });
    if (type.form == "free" || type.form == "year") return "";
    const wrong = condition.values.find(function (value) { return value.trim() && CellValues.checkDate(value.trim(), type); });
    if (wrong === undefined) return "";
    return "\"" + wrong.trim() + "\" is not a value of " + column.name + ". " + CellValues.checkDate(wrong.trim(), type);
};

// After every change: the notes and Apply at once, the preview after the last letter
FilterDialog.refresh = function (filter) {
    filter.rowErrors = filter.conditions.map(function (condition) { return FilterDialog.checkDates(filter, condition); });
    FilterDialog.paintNotes(filter);
    filter.previewNumber++;
    clearTimeout(filter.previewTimer);
    const reason = FilterDialog.whyNoText(filter);
    if (reason) {
        FilterDialog.showPreview(filter, "", reason);
        return;
    }
    filter.previewTimer = setTimeout(function () { FilterDialog.writeText(filter); }, FILTER_DIALOG.previewDelay);
};

FilterDialog.paintNotes = function (filter) {
    filter.conditions.forEach(function (condition, index) {
        FilterDialog.paintNote(condition, FilterDialog.findNote(filter, condition, filter.rowErrors[index]));
    });
    FilterDialog.paintApply(filter);
};

// "" when Rust can write the text, else what the preview says
FilterDialog.whyNoText = function (filter) {
    const conditions = filter.conditions;
    const isNew = conditions.length == 0 || (conditions.length == 1 && !conditions[0].column && conditions[0].ask != "sql");
    if (isNew) return "No condition yet: every row is shown.";
    const isWhole = conditions.every(function (condition, index) { return !filter.rowErrors[index] && !FilterDialog.isWaiting(filter, condition); });
    return isWhole ? "" : "The preview comes when every row is right.";
};

FilterDialog.paintApply = function (filter) {
    const isRight = !filter.rowErrors.some(Boolean) && filter.conditions.every(function (condition) { return !FilterDialog.isWaiting(filter, condition); });
    filter.dialog.getButton("apply").setEnabled(isRight ? 1 : 0);
};

// Rust writes the text and says what is wrong. The answer: the text ("": every row), null when a row is wrong
FilterDialog.writeText = async function (filter) {
    clearTimeout(filter.previewTimer);
    const number = ++filter.previewNumber;
    if (!filter.conditions.length) return "";
    if (FilterDialog.whyNoText(filter)) return null;
    const rows = filter.conditions.map(FilterDialog.describeCondition);
    let answer = null;
    try {
        answer = await Backend.filterText(filter.handle, filter.columns, rows);
    } catch (error) {
        FilterDialog.showPreview(filter, "", String(error));
        return null;
    }
    // WHY the number: the answer of an older edit must not cover the newer one
    if (number != filter.previewNumber || FilterDialog.opened !== filter) return null;
    filter.rowErrors = answer.errors;
    FilterDialog.paintNotes(filter);
    const isWrong = answer.errors.some(Boolean);
    FilterDialog.showPreview(filter, answer.filter, isWrong ? "The preview comes when every row is right." : "");
    return isWrong ? null : answer.filter;
};

// A condition as Rust takes it (without the objects of its row)
FilterDialog.describeCondition = function (condition, index) {
    const hasValues = !ASKS_OF_NULL.includes(condition.ask);
    const count = (condition.ask == "between") ? 2 : 1;
    const isList = LIST_ASKS.includes(condition.ask);
    let values = isList ? condition.values.slice() : condition.values.slice(0, count);
    if (hasValues && !isList && !values.length) values = [""]; // an empty text
    return { isOr: index > 0 && condition.isOr, column: condition.column, ask: condition.ask, values: hasValues ? values : [], withNull: condition.withNull };
};

// WHY text (HTML): CodeEditor.colorHtml escapes every part (as in schema-dialog.js)
FilterDialog.showPreview = function (filter, sql, note) {
    const label = filter.lblPreview;
    label.textColor = note ? COLORS.softText : COLORS.text;
    label.fontFamily = note ? "opensans" : CODE_FONT;
    if (note) label.plainText = note;
    else label.text = CodeEditor.colorHtml(sql, "sql", STYLE_NAME);
};
