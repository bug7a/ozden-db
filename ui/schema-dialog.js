/* Bismillah */

/*

schema-dialog.js - Ozden DB v0.4

THE CHANGES OF THE STRUCTURE: the dialogs of a column, an index, a new table and a new name of a table, and the
questions before a column, an index or a table is dropped. Every dialog shows the statement its change runs, as Rust
writes it (Backend.schemaSql: the page never builds SQL), in the colors of SQL, and the change runs only when its button
is pressed. A table
with unsaved changes asks about them first. What changes after it (the tree, the tabs) is in app.js
(onSchemaChanged).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const SCHEMA = { width: 520, smallWidth: 440, sqlHeight: 58, linesHeight: 84, previewDelay: 250, rowGap: 12, valueWidth: 170, titleGap: 4 };
const DEFAULT_KINDS = [
    { value: "none", label: "No default" },
    { value: "null", label: "NULL" },
    { value: "text", label: "A value" },
    { value: "expression", label: "The time of now" },
];
const NOW_TEXT = "CURRENT_TIMESTAMP";
// The list beside the field of a type, for each kind ("-": a line between two groups). The field stays free: a length,
// enum('a','b'), a type of the person. A chosen type with a length has its number selected, to be written over
const COMMON_TYPES = {
    mysql: [
        "int", "bigint", "int unsigned", "decimal(12,2)", "double", "tinyint(1)", "-",
        "varchar(255)", "char(10)", "text", "json", "-",
        "date", "datetime", "timestamp", "time", "-",
        "blob", "enum('a','b')",
    ],
    postgres: [
        "integer", "bigint", "smallint", "numeric(12,2)", "double precision", "boolean", "-",
        "varchar(255)", "char(10)", "text", "jsonb", "uuid", "-",
        "date", "timestamp", "timestamptz", "time", "-",
        "bytea", "text[]",
    ],
    sqlite: ["INTEGER", "REAL", "NUMERIC", "TEXT", "BLOB"],
};
const TYPE_LIST_GAP = 4;
// A DATETIME(3) or a TIMESTAMP(3) takes the time of now with the same digits of a second
const FRACTION_OF_TYPE = /^\s*(datetime|timestamp)\s*\(\s*(\d)\s*\)/i;

const SchemaDialog = {};

// *** THE DIALOG OF A CHANGE: its fields, the statement under them, and its button

// params: { database, table, titleText, messageText, width, confirmText, danger, createFields(fields, onEdit),
// readChange(fields) -> { change, table } (table: another one than params.table, the name of a new table) or { error } }
// A change that is not one of a table (database-dialog.js) gives its own calls too: getStatement(handle, read),
// runStatement(handle, read), onDone(read), onFailed()
SchemaDialog.open = function (params) {
    const handle = App.open.handle;
    const fields = {};
    let previewTimer = null;
    let previewNumber = 0;
    // The change of the statement shown (JSON), null while an edit waits for its own
    let shownChange = null;

    const showStatement = async function () {
        const number = ++previewNumber;
        shownChange = null;
        const read = params.readChange(fields);
        if (read.error) {
            SchemaDialog.showStatement(fields.sql, read.error, 1);
            shownChange = JSON.stringify(read);
            return;
        }
        let text = "";
        let isError = 0;
        try {
            text = await SchemaDialog.getStatement(params, handle, read);
        } catch (error) {
            text = String(error);
            isError = 1;
        }
        // WHY the number: the statement of an older edit must not cover the newer one
        if (number != previewNumber || !isOpenHandle(handle)) return;
        SchemaDialog.showStatement(fields.sql, text, isError);
        shownChange = JSON.stringify(read);
    };
    const onEdit = function () {
        shownChange = null;
        previewTimer = waitAndRun(previewTimer, showStatement, SCHEMA.previewDelay);
    };
    // WHY: the change runs only under the statement it shows. An edit whose statement did not come yet (its wait,
    // the answer of Rust) is shown first, and the button is pressed again after it is read
    const runShownChange = async function (dialog) {
        if (JSON.stringify(params.readChange(fields)) == shownChange) return SchemaDialog.runChange(dialog, params, fields, handle);
        clearTimeout(previewTimer);
        await showStatement();
        dialog.setStatus("The statement is new: read it, then press " + params.confirmText + " again.", "info");
        return false;
    };

    fields.dialog = Dialog({
        styleName: STYLE_NAME,
        width: params.width || SCHEMA.width,
        titleText: params.titleText,
        messageText: params.messageText || "",
        content: function () {
            if (params.createFields) params.createFields(fields, onEdit);
            // LABEL: The statement of the change, in the colors of SQL (showStatement). WHY a label and not a CodeEditor:
            // a long statement wraps, all of it seen, and the label is as tall as its text
            fields.sql = Label({
                width: "100%",
                padding: [10, 8],
                fontSize: SIZE.small,
                fontFamily: CODE_FONT,
                textColor: COLORS.text,
                border: SIZE.line,
                borderColor: COLORS.line,
                round: 4,
                selectable: 1,
            });
            fields.sql.css = { whiteSpace: "pre-wrap", wordBreak: "break-word", minHeight: SCHEMA.sqlHeight + "px", boxSizing: "border-box" };
        },
        buttons: [
            { key: "cancel", text: "Cancel", type: "secondary" },
            {
                key: "run",
                text: params.confirmText,
                type: params.danger ? "danger" : "primary",
                onClick: runShownChange,
            },
        ],
    });
    // WHY not a drop: all there is to write is the name of the thing that goes
    if (!params.danger) askBeforeFieldsAreLost(fields.dialog);
    showStatement();
};

// A statement in the colors of SQL, or why there is none yet (isNote: a plain text in the soft color).
// WHY text (HTML) and not plainText: CodeEditor.colorHtml escapes every part, so a name or a value the person wrote
// is shown as it is, and its colors are the ones of the SQL tab
SchemaDialog.showStatement = function (label, text, isNote) {
    label.textColor = isNote ? COLORS.softText : COLORS.text;
    if (isNote) {
        label.plainText = text;
        return;
    }
    label.text = CodeEditor.colorHtml(text, "sql", STYLE_NAME);
};

SchemaDialog.runChange = async function (dialog, params, fields, handle) {
    const read = params.readChange(fields);
    if (read.error) {
        dialog.setStatus(read.error, "error");
        return false;
    }
    const table = read.table || params.table;
    try {
        if (params.runStatement) await params.runStatement(handle, read);
        else await Backend.changeSchema(handle, params.database, table, read.change);
    } catch (error) {
        dialog.setStatus(String(error), "error");
        if (params.onFailed && isOpenHandle(handle)) params.onFailed();
        return false;
    }
    if (!isOpenHandle(handle)) return true;
    if (params.onDone) params.onDone(read);
    else onSchemaChanged(params.database, table, read.change);
    return true;
};

SchemaDialog.getStatement = function (params, handle, read) {
    if (params.getStatement) return params.getStatement(handle, read);
    return Backend.schemaSql(handle, params.database, read.table || params.table, read.change);
};

// WHY: a change of the structure loads the rows again, so unsaved changes of the table would be lost without a word
SchemaDialog.askAboutChanges = async function (database, table) {
    const changed = findTableTabs(database, table).filter(function (tab) { return tab.view.hasChanges(); });
    if (changed.length == 0) return true;
    return confirmDiscard(countChanges(changed));
};

SchemaDialog.createField = function (titleText, value, params = {}) {
    const field = TextField(SchemaDialog.makeFieldParams(titleText, value, params));
    SchemaDialog.keepGiven(field, value);
    return field;
};

SchemaDialog.makeFieldParams = function (titleText, value, params) {
    return Object.assign({
        width: "100%",
        styleName: STYLE_NAME,
        titleText: titleText,
        placeholder: "",
        value: value,
        maxLength: 255,
        required: 0,
        warningText: "",
    }, params);
};

// The field of a text that may have lines (a comment, a default): with lines in its text it is a field of lines
SchemaDialog.createTextField = function (titleText, value, params = {}) {
    if (!/[\r\n]/.test(value)) return SchemaDialog.createField(titleText, value, params);
    const field = TextAreaField(Object.assign(SchemaDialog.makeFieldParams(titleText, value, params), {
        height: SCHEMA.linesHeight,
        minCharCount: 0,
        showCount: 0,
    }));
    field.textareaElem.spellcheck = false;
    SchemaDialog.keepGiven(field, value);
    return field;
};

SchemaDialog.keepGiven = function (field, value) {
    field.givenText = value;
    field.shownText = field.getValue();
};

// The text of a field; the one it was given when nobody wrote in it. WHY: the field of one line drops the line breaks (of
// a type with an enum too), the one of lines makes "\r\n" a "\n", and the change would write that
SchemaDialog.readText = function (field) {
    const text = field.getValue();
    return (text === field.shownText) ? field.givenText : text;
};

// A field of a type, and beside it the button of the list of the common types of the kind
SchemaDialog.createTypeField = function (titleText, value, params, onEdit) {
    let field = null;
    // GROUP: The field and its button (at the bottom: the title of the field is over it)
    const group = HGroup({ width: "100%", height: "auto", align: "left bottom", gap: TYPE_LIST_GAP, clipContent: 0 });
        field = SchemaDialog.createField(titleText, value, Object.assign({ onChange: onEdit }, params));
        field.css = { minWidth: "0px", flex: "1 1 0px" };
        field.btnTypes = createIconButton("chevronDown", "Common types", function () { SchemaDialog.openTypeList(field, onEdit); });
    endGroup();
    field.typeGroup = group;
    return field;
};

SchemaDialog.openTypeList = function (field, onEdit) {
    if (!field.typeMenu) {
        field.typeMenu = createIn(page, function () {
            return ContextMenu({
                styleName: STYLE_NAME,
                items: [],
                ariaLabel: "Common types",
                onClick: function (self, item) { SchemaDialog.chooseType(field, item.key, onEdit); },
            });
        });
        field.own(field.typeMenu); // WHY: the menu is on the page: it goes with the field (the dialog)
    }
    const kind = App.open ? App.open.connection.kind : "";
    const types = COMMON_TYPES[kind] || COMMON_TYPES.mysql;
    field.typeMenu.setItems(types.map(function (type) { return (type == "-") ? "-" : { text: type, key: type }; }));
    field.typeMenu.openBelow(field.btnTypes);
};

// The type goes into the field; the number of its length (or the values of an enum) is selected
SchemaDialog.chooseType = function (field, type, onEdit) {
    field.setValue(type);
    onEdit();
    const input = field.input.inputElement;
    input.focus();
    const open = type.indexOf("(");
    const close = type.lastIndexOf(")");
    if (open >= 0 && close > open + 1) {
        input.setSelectionRange(open + 1, close);
        return;
    }
    input.setSelectionRange(type.length, type.length);
};

// A SelectBox with its title over it, as the title of a TextField of the minimal look
SchemaDialog.createSelect = function (titleText, width, params) {
    let select = null;
    // GROUP: The title and the box
    VGroup({ width: width, height: "auto", align: "left top", gap: SCHEMA.titleGap, clipContent: 0, shrink: 0 });
        Label({ text: titleText, fontSize: SIZE.small, textColor: COLORS.softText });
        select = SelectBox(Object.assign({ width: "100%", styleName: STYLE_NAME, searchable: 0, ariaLabel: titleText }, params));
    endGroup();
    return select;
};

// *** A COLUMN

// column: a column of the structure (null: a new one); structure: the table as Backend.tableStructure gave it;
// after: the name of the column a new one comes after ("": the first, null: at the end)
SchemaDialog.openColumn = async function (structure, column, after = null) {
    if (column && !column.definition) {
        Dialog.alert({ styleName: STYLE_NAME, titleText: "This column is changed in the SQL tab", messageText: column.lockedReason });
        return;
    }
    if (!await SchemaDialog.askAboutChanges(structure.database, structure.table)) return;
    const definition = column ? column.definition : SchemaDialog.NEW_COLUMN;
    SchemaDialog.open({
        database: structure.database,
        table: structure.table,
        titleText: column ? "Change the column " + column.name : "Add a column to " + structure.table,
        confirmText: column ? "Change" : "Add",
        createFields: function (fields, onEdit) { SchemaDialog.createColumnFields(fields, onEdit, structure, definition, column ? undefined : after); },
        readChange: function (fields) { return SchemaDialog.readColumn(fields, definition, column); },
    });
};

SchemaDialog.NEW_COLUMN = {
    name: "",
    typeName: "",
    isNullable: true,
    default: { kind: "null" },
    isAuto: false,
    onUpdate: "",
    comment: "",
    charset: "",
    collation: "",
};

// The open connection is a SQLite file: ALTER TABLE adds a column at the end and changes only the name of a column
SchemaDialog.isSqlite = function () {
    return Boolean(App.open) && App.open.connection.kind == "sqlite";
};

// The open connection is a PostgreSQL server: a column is added at the end, and has no ON UPDATE
SchemaDialog.isPostgres = function () {
    return Boolean(App.open) && App.open.connection.kind == "postgres";
};

// The examples of the field of a type, for the kind of the open connection
SchemaDialog.typeExamples = function () {
    if (SchemaDialog.isSqlite()) return "Ex: INTEGER, TEXT, REAL, NUMERIC, BLOB";
    if (SchemaDialog.isPostgres()) return "Ex: integer, text, varchar(80), numeric(12,2), timestamptz";
    return "Ex: varchar(80), int unsigned, decimal(12,2), datetime";
};

// after: undefined for a column that is changed (it stays in its place)
SchemaDialog.createColumnFields = function (fields, onEdit, structure, definition, after) {

    const isSqlite = SchemaDialog.isSqlite();
    const isPostgres = SchemaDialog.isPostgres();
    fields.name = SchemaDialog.createField("Name", definition.name, { maxLength: 64, onChange: onEdit });
    fields.type = SchemaDialog.createTypeField("Type", definition.typeName, { placeholder: SchemaDialog.typeExamples(), maxLength: 0 }, onEdit);

    // GROUP: NULL and AUTO_INCREMENT
    fields.nullRow = HGroup({ width: "100%", height: "auto", align: "left center", gap: SCHEMA.rowGap * 2, clipContent: 0 });
        fields.nullable = CheckBox({ styleName: STYLE_NAME, labelText: "Can be NULL", checked: definition.isNullable ? 1 : 0, onChange: onEdit });
        fields.auto = CheckBox({ styleName: STYLE_NAME, labelText: "Auto increment", checked: definition.isAuto ? 1 : 0, onChange: onEdit });
    endGroup();

    // GROUP: The default: its kind, and the value of "A value"
    fields.defaultRow = HGroup({ width: "100%", height: "auto", align: "left bottom", gap: SCHEMA.rowGap, clipContent: 0 });
        fields.defaultKind = SchemaDialog.createSelect("Default", SCHEMA.valueWidth, {
            options: DEFAULT_KINDS,
            value: definition.default.kind,
            onChange: function (self) {
                fields.defaultValue.visible = (self.value == "text") ? 1 : 0;
                onEdit();
            },
        });
        fields.defaultValue = SchemaDialog.createTextField("", (definition.default.kind == "text") ? definition.default.value : "", { placeholder: "The value", onChange: onEdit });
        fields.defaultValue.css = { minWidth: "0px", flex: "1 1 0px" };
        fields.defaultValue.visible = (definition.default.kind == "text") ? 1 : 0;
    endGroup();

    fields.onUpdate = CheckBox({ styleName: STYLE_NAME, labelText: "On a change of its row: the time of now", checked: definition.onUpdate ? 1 : 0, onChange: onEdit });
    fields.comment = SchemaDialog.createTextField("Comment", definition.comment, { maxLength: 1024, onChange: onEdit });

    // WHY not for SQLite and PostgreSQL: they add a column at the end of the table
    if (after !== undefined && !isSqlite && !isPostgres) fields.position = SchemaDialog.createPositionBox(structure, after, onEdit);

    if (definition.collation) {
        const keptText = definition.charset ? "Character set " + definition.charset + ", collation " + definition.collation + ": kept as they are." : "Collation " + definition.collation + ": kept as it is.";
        Label({ text: "", fontSize: SIZE.small, textColor: COLORS.softText }).plainText = keptText;
    }

    if (isSqlite) SchemaDialog.showSqliteFields(fields, after === undefined);
    if (isPostgres) fields.onUpdate.visible = 0;

};

// WHY hidden: SQLite has no AUTO_INCREMENT to add, no ON UPDATE and no comment of a column; a column it changes only
// gets a new name (the hidden fields keep their values, so the change is the name alone)
SchemaDialog.showSqliteFields = function (fields, isChanged) {
    fields.auto.visible = 0;
    fields.onUpdate.visible = 0;
    fields.comment.visible = 0;
    if (!isChanged) return;
    fields.type.typeGroup.visible = 0;
    fields.nullRow.visible = 0;
    fields.defaultRow.visible = 0;
    Label({
        width: "100%",
        text: "SQLite changes only the name of a column. A new type, NULL or default is a new table with the rows copied into it: write it in the SQL tab.",
        fontSize: SIZE.small,
        textColor: COLORS.softText,
        css: { whiteSpace: "normal" },
    });
};

// Where a new column goes: at the end, first, or after a column
SchemaDialog.createPositionBox = function (structure, after, onEdit) {
    const options = [{ value: "end", label: "At the end" }, { value: "first", label: "First" }];
    structure.columns.forEach(function (column) {
        options.push({ value: "after " + column.name, label: "After " + column.name });
    });
    let value = "end";
    if (after === "") value = "first";
    if (after) value = "after " + after;
    return SchemaDialog.createSelect("Place", "100%", { options: options, value: value, searchable: "auto", onChange: onEdit });
};

SchemaDialog.readColumn = function (fields, definition, column) {
    const typeName = SchemaDialog.readText(fields.type).trim();
    const kind = fields.defaultKind.value;
    const isNow = Boolean(fields.onUpdate.checked);
    const newColumn = {
        name: SchemaDialog.readText(fields.name),
        typeName: typeName,
        isNullable: Boolean(fields.nullable.checked),
        default: SchemaDialog.readDefault(fields, definition, typeName),
        isAuto: Boolean(fields.auto.checked),
        onUpdate: isNow ? (definition.onUpdate || SchemaDialog.nowFor(typeName)) : "",
        comment: SchemaDialog.readText(fields.comment),
        charset: definition.charset,
        collation: definition.collation,
    };
    if (!newColumn.name) return { error: "A column needs a name." };
    if (!typeName) return { error: "A column needs a type." };
    if (kind == "text" && SchemaDialog.readText(fields.defaultValue) === "" && !SchemaDialog.isTextType(typeName)) return { error: "Write the value of the default." };
    if (column) return { change: { action: "changeColumn", name: column.name, column: newColumn } };
    const after = fields.position ? SchemaDialog.readPosition(fields.position.value) : null;
    return { change: { action: "addColumn", column: newColumn, after: after } };
};

SchemaDialog.readDefault = function (fields, definition, typeName) {
    const kind = fields.defaultKind.value;
    if (kind == "text") return { kind: "text", value: SchemaDialog.readText(fields.defaultValue) };
    if (kind != "expression") return { kind: kind };
    // WHY the old one first: CURRENT_TIMESTAMP(3) stays as it was when the column keeps its type
    const old = (definition.default.kind == "expression") ? definition.default.value : "";
    return { kind: "expression", value: old || SchemaDialog.nowFor(typeName) };
};

SchemaDialog.nowFor = function (typeName) {
    const found = FRACTION_OF_TYPE.exec(typeName);
    return found ? NOW_TEXT + "(" + found[2] + ")" : NOW_TEXT;
};

SchemaDialog.isTextType = function (typeName) {
    return /^\s*(char|varchar|tinytext|text|mediumtext|longtext|character|bpchar|citext)\b/i.test(typeName);
};

SchemaDialog.readPosition = function (value) {
    if (value == "first") return "";
    if (value.startsWith("after ")) return value.slice("after ".length);
    return null;
};

SchemaDialog.dropColumn = async function (structure, column) {
    if (!await SchemaDialog.askAboutChanges(structure.database, structure.table)) return;
    SchemaDialog.open({
        database: structure.database,
        table: structure.table,
        width: SCHEMA.smallWidth,
        titleText: "Drop the column " + column.name + "?",
        messageText: "Its value in every row is lost. It can not be undone.",
        confirmText: "Drop",
        danger: 1,
        readChange: function () { return { change: { action: "dropColumn", name: column.name } }; },
    });
};

// *** AN INDEX

SchemaDialog.addIndex = async function (structure) {
    if (!await SchemaDialog.askAboutChanges(structure.database, structure.table)) return;
    SchemaDialog.open({
        database: structure.database,
        table: structure.table,
        titleText: "Add an index to " + structure.table,
        confirmText: "Add",
        createFields: function (fields, onEdit) {
            // WHY: only MySQL indexes the first characters of a column
            const hasPrefix = !SchemaDialog.isSqlite() && !SchemaDialog.isPostgres();
            fields.columns = SchemaDialog.createField("Columns", "", {
                placeholder: hasPrefix ? "Ex: city, name(10)" : "Ex: city, name",
                descriptionText: hasPrefix ? "In their order, with commas. name(10): the first 10 characters of a long text." : "In their order, with commas.",
                onChange: onEdit,
            });
            fields.name = SchemaDialog.createField("Name", "", { placeholder: "Empty: the server names it", maxLength: 64, onChange: onEdit });
            fields.unique = CheckBox({ styleName: STYLE_NAME, labelText: "Unique (two rows can not have the same values)", checked: 0, onChange: onEdit });
        },
        readChange: function (fields) {
            const columns = fields.columns.getValue().split(",").map(function (part) { return part.trim(); }).filter(Boolean);
            if (!columns.length) return { error: "Write the columns of the index." };
            return { change: { action: "addIndex", name: fields.name.getValue().trim(), columns: columns, isUnique: Boolean(fields.unique.checked) } };
        },
    });
};

// The indexes a person can drop here (not the primary key: the rows are found by it)
SchemaDialog.getDroppableIndexes = function (structure) {
    return structure.indexes.filter(function (index) { return index.name != "PRIMARY"; });
};

SchemaDialog.dropIndex = async function (structure) {
    const indexes = SchemaDialog.getDroppableIndexes(structure);
    if (!indexes.length) return;
    if (!await SchemaDialog.askAboutChanges(structure.database, structure.table)) return;
    SchemaDialog.open({
        database: structure.database,
        table: structure.table,
        width: SCHEMA.smallWidth,
        titleText: "Drop an index of " + structure.table,
        messageText: "The rows stay; a search on its columns may be slower.",
        confirmText: "Drop",
        danger: 1,
        createFields: function (fields, onEdit) {
            const options = indexes.map(function (index) {
                return { value: index.name, label: index.name + " (" + index.columns.join(", ") + ")" + (index.isUnique ? " unique" : "") };
            });
            fields.index = SchemaDialog.createSelect("Index", "100%", { options: options, value: indexes[0].name, onChange: onEdit });
        },
        readChange: function (fields) { return { change: { action: "dropIndex", name: fields.index.value } }; },
    });
};

// *** A TABLE

// The rows of the columns of a new table: two at first, "Add a column" adds one more
const NEW_TABLE = { firstRows: 2, nameWidth: 150, rowGap: 8 };

SchemaDialog.createTable = function (database) {
    SchemaDialog.open({
        database: database,
        table: "",
        titleText: "New table in " + database,
        messageText: "Its key is id, a number the server gives. Write its other columns here (an empty row is left out), or add them later in its Structure.",
        confirmText: "Make",
        createFields: function (fields, onEdit) {
            fields.name = SchemaDialog.createField("Name", "", { maxLength: 64, onChange: onEdit });
            SchemaDialog.createNewColumns(fields, onEdit);
        },
        readChange: function (fields) {
            const name = fields.name.getValue();
            if (!name) return { error: "A table needs a name." };
            const read = SchemaDialog.readNewColumns(fields.columnRows);
            if (read.error) return read;
            return { change: { action: "createTable", columns: read.columns }, table: name };
        },
    });
};

// The titles, the rows and the button that adds a row
SchemaDialog.createNewColumns = function (fields, onEdit) {
    fields.columnRows = [];

    // GROUP: The titles of the rows
    HGroup({ width: "100%", height: "auto", align: "left center", gap: SCHEMA.rowGap, clipContent: 0 });
        Label({ text: "Columns", width: NEW_TABLE.nameWidth, fontSize: SIZE.small, textColor: COLORS.softText });
        Label({ text: "", fontSize: SIZE.small, textColor: COLORS.softText }).plainText = SchemaDialog.typeExamples();
    endGroup();

    // GROUP: The rows
    fields.columnList = VGroup({ width: "100%", height: "auto", align: "left top", gap: NEW_TABLE.rowGap, clipContent: 0 });
    endGroup();

    const addRow = function () {
        return createIn(fields.columnList, function () { return SchemaDialog.createNewColumnRow(fields, onEdit); });
    };
    for (let i = 0; i < NEW_TABLE.firstRows; i++) addRow();

    fields.btnAddColumn = createQuietButton("Add a column", "plus", function () {
        const row = addRow();
        row.name.input.inputElement.focus();
    });
    // WHY: under the rows, at their left edge (the items of the dialog are centered)
    fields.btnAddColumn.css = { alignSelf: "flex-start" };
};

// One column: its name, its type, Required (NOT NULL) and a button that removes the row
SchemaDialog.createNewColumnRow = function (fields, onEdit) {
    const row = {};
    const number = fields.columnRows.length + 1;

    // GROUP: The row
    row.box = HGroup({ width: "100%", height: "auto", align: "left center", gap: SCHEMA.rowGap, clipContent: 0 });
        row.name = SchemaDialog.createField("", "", { width: NEW_TABLE.nameWidth, maxLength: 64, placeholder: "Name", onChange: onEdit });
        row.name.input.aria = { label: "The name of column " + number };
        row.type = SchemaDialog.createTypeField("", "", { placeholder: "Type" }, onEdit);
        row.type.typeGroup.css = { minWidth: "0px", flex: "1 1 0px" };
        row.type.input.aria = { label: "The type of column " + number };
        row.required = CheckBox({ styleName: STYLE_NAME, labelText: "Required", onChange: onEdit });
        row.btnRemove = createIconButton("trash", "Remove the row", function () {
            fields.columnRows.splice(fields.columnRows.indexOf(row), 1);
            row.box.remove();
            onEdit();
        });
    endGroup();

    fields.columnRows.push(row);
    return row;
};

// The columns of the rows that are filled in (a row with no name and no type is left out)
SchemaDialog.readNewColumns = function (rows) {
    const columns = [];
    for (const row of rows) {
        const name = row.name.getValue().trim();
        const typeName = row.type.getValue().trim();
        if (!name && !typeName) continue;
        if (!name) return { error: "The column of the type " + typeName + " needs a name." };
        if (!typeName) return { error: "The column " + name + " needs a type." };
        columns.push(Object.assign({}, SchemaDialog.NEW_COLUMN, {
            name: name,
            typeName: typeName,
            isNullable: !row.required.checked,
            default: { kind: "none" },
        }));
    }
    return { columns: columns };
};

SchemaDialog.renameTable = async function (database, table) {
    if (!await SchemaDialog.askAboutChanges(database, table)) return;
    SchemaDialog.open({
        database: database,
        table: table,
        width: SCHEMA.smallWidth,
        titleText: "Rename the table " + table,
        messageText: "A query or a routine that names it by its old name stops working.",
        confirmText: "Rename",
        createFields: function (fields, onEdit) {
            fields.name = SchemaDialog.createField("New name", table, { maxLength: 64, onChange: onEdit });
        },
        readChange: function (fields) {
            const name = fields.name.getValue();
            if (!name || name == table) return { error: "Write a new name." };
            return { change: { action: "renameTable", newName: name } };
        },
    });
};

// WHY its name is written: a table and all its rows go at once, so a click alone must not do it
SchemaDialog.dropTable = async function (database, table) {
    if (!await SchemaDialog.askAboutChanges(database, table)) return;
    SchemaDialog.open({
        database: database,
        table: table,
        width: SCHEMA.smallWidth,
        titleText: "Drop the table " + table + "?",
        messageText: "The table and all its rows are lost. It can not be undone.",
        confirmText: "Drop the table",
        danger: 1,
        createFields: function (fields, onEdit) {
            fields.name = SchemaDialog.createField("Write its name to drop it", "", { placeholder: table, onChange: onEdit });
        },
        readChange: function (fields) {
            if (fields.name.getValue() != table) return { error: "Write the name of the table to drop it: " + table };
            return { change: { action: "dropTable" } };
        },
    });
};
