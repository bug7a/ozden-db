/* Bismillah */

/*

table-tab.js - Ozden DB v0.3

A TAB OF A TABLE: the rows of a table, a page of TABLE_PAGE_SIZE at a time, asked from the server in its order.
- WHERE: a condition of the rows (Enter applies it, Escape clears it; the last two buttons of its field do the same, the
  last in the main color while the text is not applied). The first one makes it with rows in place of SQL
  (filter-dialog.js), and the menu of a cell opens the same window. A click on a title orders by that column.
- A double click on a cell writes it (Enter keeps it, Escape leaves it); the right click: write, NULL, copy, undo.
  A changed cell is yellow until Save (⌘S) writes all the changes in one transaction, found by the primary key; until
  then ⌘Z takes them back step by step (table-undo.js).
- The cell of a foreign key opens the rows it may point at: the key in a round pill, the column that names the row
  beside it; what is typed there is searched on the server.
- The grid: the arrows and Tab go from cell to cell (Enter / F2 write the selected cell); Shift and ⌘ / Ctrl select
  more rows (⌘A all of them), Delete marks them; ⌘C copies the rows as TSV (one row: its cell); the edge of a title
  changes the width of its column (kept with the tab).
- A table with no primary key and a view are read only (the footer says why). A cell of bytes takes a file (Load from a
  file, kept by the app until Save) or NULL; Save to a file writes its whole value, a picture is shown in its window.
The values come as the server wrote them (texts): a BIGINT or a DECIMAL is never rounded by JavaScript.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const TABLE_PAGE_SIZE = 500; // the DataTable makes only the rows near the scroll: a big page costs little, and the person turns pages 5 times less
const TABLE_ROW_HEIGHT = 28;
const TABLE_LOAD_SHOWN_WAIT = 400; // ms: a page that takes longer shows that it is read, and Stop
const TABLE_LOAD_COVER = { minDuration: 300, fadeDuration: 0.2 }; // ms, s: short, the rows come at once after it
const TABLE_LOAD_TEXT = "Reading the rows…";
// WHY seconds and no spinner: an animation without end keeps the display link of WebKit running, and on a slow Mac (a
// VM, a runner of CI) the main thread then never rests: the events of Tauri (the answer of the page too) stop coming,
// so the cover waited for ever (macOS CI, 2026-12-07: the stacks of the window check). A text once a second does not
const TABLE_LOAD_COUNT_STEP = 1000; // ms
const TABLE_STOP = { attempts: 20, wait: 100 }; // the asks to stop a page (ms between two)
const COLUMN_WIDTHS = { number: 110, date: 160, json: 220, binary: 180 }; // a text column takes what is left
const COLUMN_MIN_WIDTH = 120;
const WHERE_BAR = { height: 40, padding: [10, 6], gap: 8 };
// The field of the condition: where its text starts, and the buttons over its right end (room: what the text leaves them)
const WHERE_BUTTONS = { textLeft: 10, size: 22, gap: 2, margin: 3, room: 78 };
const TABLE_FOOTER = { height: 40, padding: [10, 0], gap: 8, narrowGap: 4 }; // narrowGap: a narrow tab (BUTTON_ICONS_WIDTH)
// Under this width of the tab its named buttons (Open as SQL above, Add row, Import and Export below) show only their
// icons, their names in a bubble: the field of the condition keeps its room, and in the footer a change not saved and
// the pages fill it (the narrowest window cut the buttons: "Ac", "In"). The footer with a change not saved and the
// names needs about 860 px (the tab of a window of 1100 px is 869): with 780 a window of 1020 px cut the pages
// ("1–500 of 1" and smaller arrows)
const BUTTON_ICONS_WIDTH = 860;
const CELL_EDITOR_MIN_WIDTH = 260; // px: a long value is seen while it is written (the cell may be narrower)
const NULL_CHOICE = "\u0000NULL"; // the value of NULL in the list of a cell (no value of a column has it)
// SQLite: a whole number as the app shows it, and a text a column of numbers makes a number of
const WHOLE_NUMBER = /^(0|-?[1-9]\d{0,18})$/;
const READS_AS_NUMBER = /^\s*[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?\s*$/i;
const ENDLESS_NUMBER = /^-?1e999$/;
const REAL_E_FROM = 1e16; // a REAL is shown with an e from here (1e16), and under REAL_E_UNDER (1e-5)
const REAL_E_UNDER = 1e-4;
const REAL_TEXT_DIGITS = 15; // SQLite rounds a REAL to so many digits when it compares it with a text
const TEXT_CHOICE = "\u0000TEXT"; // before a key that is a text and reads as a number ('5' beside 5: another row)
const CALENDAR_GAP = 4; // px between the field of a date and its calendar
const SCREEN_EDGE = 8; // px: the calendar keeps this far from the edge of the window
const EDIT_WARNING_MS = 6000;
const LINK_LIST_LIMIT = 50; // the rows of the list of a foreign key (a search finds the others)
const LINK_SEARCH_WAIT_MS = 200; // ms after the last letter typed in the list of a foreign key
const LINK_LABEL_LENGTH = 60; // the letters of the column that names a row, in that list
// The key of a row in that list: a round pill, as wide as the longest key of the list up to maxWidth (a UUID is cut
// when a name stands beside it). listWidth: the list is at least so wide
const LINK_PILL = { height: 20, paddingX: 7, maxWidth: 150, listWidth: 300 };
const LABEL_COLUMN_NAMES = ["name", "title", "label", "full_name", "fullname", "username", "email", "code"];
const NEEDS_VALUE_TEXT = "The column needs a value (it takes no NULL)."; // ms: why a text of a cell is not kept, in the status bar
const CELL_AREA = { minWidth: 360, height: 120 }; // px: the field of a value of more lines (about 6 lines)
const LINK_VALUE_LENGTH = 24; // the letters of a value in the menu item of a link
const BUSY_NOTE_MS = 3000; // ms: the note that the cells wait for a Save or for the rows
// The starts of two errors of a Save (core/src/grid.rs): the server was lost at its end, so it may be written or not; a
// table that can not take changes back holds the ones before the failed one
const SAVE_IN_DOUBT = "SAVE_IN_DOUBT ";
const SAVE_PART_WRITTEN = "SAVE_PART_WRITTEN ";
// What a Save does to the rows of other tables that point at a deleted row or at a changed key (ON DELETE / ON
// UPDATE): the end of "The rows of orders that point at the deleted rows ..."; " in": the columns come after it
const LINKED_CHANGE_TEXTS = {
    "CASCADE": { delete: "are deleted too", update: "take the new value in" },
    "SET NULL": { delete: "get NULL in", update: "get NULL in" },
    "SET DEFAULT": { delete: "get the default in", update: "get the default in" },
};
const STRUCTURE = { firstSize: "55%", minHeight: 80, idIndex: 7 };
// The foreign keys under the columns: as many rows as there are, up to shownRows (then it scrolls)
const LINKS = { titleRowHeight: 30, shownRows: 4, idIndex: 5, gap: 0 };
const LINK_COLUMNS = [
    { key: "name", title: "Foreign key", width: "auto", minWidth: 140 },
    { key: "columns", title: "Columns", width: "auto", minWidth: 160 },
    { key: "points", title: "Point at", width: "auto", minWidth: 160 },
    { key: "onDelete", title: "On delete", width: 100 },
    { key: "onUpdate", title: "On update", width: 100 },
];
const STRUCTURE_COLUMNS = [
    { key: "name", title: "Column", width: "auto", minWidth: 140 },
    { key: "type", title: "Type", width: 170 },
    { key: "nullable", title: "Null", width: 70 },
    { key: "key", title: "Key", width: 80 },
    { key: "default", title: "Default", width: 150 },
    { key: "extra", title: "Extra", width: "auto", minWidth: 140 },
    { key: "comment", title: "Comment", width: "auto", minWidth: 120 },
];

// filter: the condition the rows are shown with at first (a link of a foreign key), "": all of them
const TableTab = function (database, table, filter = "") {

    const view = {
        database: database,
        table: table,
        info: null, // the table: its columns, its key, if it can be changed
        rows: [], // the rows of the page, as the server sent them (a cell: a text, null or { binary, hex })
        total: 0,
        knownTotal: null, // the count of the rows of the condition, sent with a page turn (null: the server counts them)
        offset: 0,
        filter: filter,
        orderBy: "",
        descending: false,
        changes: new Map(), // the index of a row -> Map(the name of a column -> its new value; null: NULL)
        textCells: new Set(), // SQLite: "row:column" of the texts that read as a number in a column without a type ('5')
        added: new Set(), // the indexes of the new rows (at the end of rows; a value not given yet: undefined)
        deleted: new Set(), // the indexes of the rows Save deletes
        undoSteps: [], // the steps ⌘Z takes back (table-undo.js), the last one at the end
        redoSteps: [], // the ones taken back, to do again
        openStep: null, // the step that is being made: the index of a row -> what it was before
        isSaving: false, // a Save is on its way (its questions, then the server)
        isWritten: false, // the changes are in the table, and its rows were not read again yet (they hold the old values)
        isInDoubt: false, // the server was lost at the end of the last Save: its changes may be written or not
        isClosed: false, // the tab is gone (an answer that comes late changes nothing)
        serverRowCount: 0, // the rows of the page the server sent (the new ones come after them)
        numbersText: "", // the right side of the status bar while the tab is shown
        dataTable: null,
        columnsSignature: "", // the DataTable is made again when the columns change
        editor: null, // the field over a cell while it is written: { field, textElem, rowIndex, columnIndex, lineBreak }
        menuCell: null, // the cell of the right click: { rowIndex, columnIndex }
        menuLinks: [], // the links of the row of the right click: [{ database, table, columns, values }]
        loadNumber: 0,
        rowsNumber: 0, // which rows are shown: one more each time rows came (WHY not loadNumber: it counts the pages asked)
        waitedLoad: 0, // the number of the page that is asked and not come yet (0: none)
        loadKey: "", // the key Stop names the query of that page by (cancel_query)
        shown: null, // what the rows shown were read with: { filter, orderBy, descending, offset } (null: none yet)
        mode: "rows", // "rows" or "structure"
        isNarrow: 0, // 1: the tab is narrower than BUTTON_ICONS_WIDTH (its named buttons are icons)
        footerMeasuredWith: "", // what the footer was fitted for (fitFooter): the same is not measured again
        structureNumber: 0,
        waitedStructure: 0, // the number of the structure that is asked and not come yet (0: none)
        structureTable: null, // the view of the structure, made the first time it is shown
        structureEditor: null,
        structure: null, // the structure as it was last loaded (its columns, indexes and CREATE statement)
        links: [], // the foreign keys the structure shows, in the order of their rows
        menuColumn: null, // the column of the right click on the structure
        isStale: 0, // 1: the structure changed, the rows are loaded again when they are shown
        columnWidths: {}, // the widths a drag gave to the columns: the name of a column -> px (kept with the tab)
    };

    // BOX: The view of the tab
    view.box = startBox(0, 0, "100%", "100%", { color: "transparent" });

        VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "left top", gap: 0 });

            TableTab.createWhereBar(view);

            // LABEL: An error of the condition or of the server
            view.lblError = Label({ width: "100%", padding: [12, 8], fontSize: SIZE.small, fontFamily: CODE_FONT, textColor: COLORS.danger, visible: 0, selectable: 1 });
            view.lblError.css = { whiteSpace: "pre-wrap", flexShrink: "0" };

            // BOX: The place of the DataTable (made when the columns come)
            view.tableHolder = Box({ width: "100%", height: "auto", grow: 1, color: "transparent" });
            view.tableHolder.css = { flexBasis: "0px", minHeight: "0px" };

                // A page that takes long: it covers the rows while they are read (open() brings it over the DataTable)
                view.loadingCover = createIn(view.tableHolder, function () {
                    return LoadingScreen({
                        styleName: STYLE_NAME,
                        messageText: TABLE_LOAD_TEXT,
                        spinnerType: "none",
                        opened: 0,
                        minDuration: TABLE_LOAD_COVER.minDuration,
                        fadeDuration: TABLE_LOAD_COVER.fadeDuration,
                    });
                });

            // BOX: The place of the structure (its columns and its CREATE statement)
            view.structureBox = Box({ width: "100%", height: "auto", grow: 1, color: "transparent", visible: 0 });
            view.structureBox.css = { flexBasis: "0px", minHeight: "0px" };

            view.footer = TableTab.createFooter(view);

        endGroup();

    endBox();

    view.namedButtons = [view.btnOpenSql, view.btnAddRow, view.btnShowSql, view.btnImport, view.btnExport];
    view.namedButtons.concat(view.btnDiscard, view.btnSave).forEach(function (button) { button.ariaLabel = button.labelText; });
    view.box.onResize(function () {
        TableTab.fitButtons(view);
        TableTab.fitFooter(view);
    });

    view.menu = TableTab.createCellMenu(view);
    TableTab.setWhereText(view, filter);

    // WHY: a press on them would take the focus from an open field, and a text its column does not take would go before
    // the Save could refuse it
    [view.btnSave, view.btnShowSql].forEach(function (button) {
        view.box.listenTo(button.elem, "mousedown", function (self, event) { if (view.editor) event.preventDefault(); });
    });

    // *** WHAT app.js CALLS

    view.onShow = function () {
        setNumbers(view.numbersText);
    };
    view.refresh = function () {
        view.knownTotal = null;
        if (view.mode == "structure") TableTab.loadStructure(view);
        else TableTab.leavePage(view, view.offset);
    };
    view.hasChanges = function () {
        return view.getUnsavedCount() > 0;
    };
    // The changes, and the text written in a field over a cell that is still open (a close of the window leaves it so)
    view.getUnsavedCount = function () {
        const count = view.getChangeCount();
        const editor = view.editor;
        if (!editor || TableTab.readEditor(view, editor).isSame) return count;
        const isCounted = view.added.has(editor.rowIndex) || TableTab.isChanged(view, editor.rowIndex, editor.columnIndex);
        return isCounted ? count : count + 1;
    };
    // A changed cell, a new row and a deleted row count one each (the changed cells of a deleted row are not saved)
    view.getChangeCount = function () {
        if (view.isWritten) return 0;
        let count = view.added.size + view.deleted.size;
        view.changes.forEach(function (edits, rowIndex) {
            if (!view.added.has(rowIndex) && !view.deleted.has(rowIndex)) count += edits.size;
        });
        return count;
    };
    view.save = function () {
        return TableTab.saveChanges(view);
    };
    view.confirmClose = function () {
        return view.isSaving ? confirmLeaveSave() : TableTab.confirmLetGo(view);
    };
    view.close = function () {
        TableTab.finishEdit(view, 0);
        // WHY: the query of a page still read must not run on for a tab that is gone
        if (view.waitedLoad && App.open) TableTab.stopQuery(App.open.handle, view.loadKey);
        view.loadNumber++;
        view.isClosed = true;
    };
    // After a change of the structure: the changes were let go before it (SchemaDialog.askAboutChanges)
    view.reloadAfterSchemaChange = function () {
        TableTab.finishEdit(view, 0);
        view.knownTotal = null;
        TableTab.forgetChanges(view);
        if (view.mode == "structure") {
            view.isStale = 1;
            TableTab.loadStructure(view);
            return;
        }
        TableTab.loadPage(view);
    };
    view.showStructure = function () {
        view.modeTabs.setValue("structure");
    };
    view.isLoading = function () {
        return view.waitedLoad != 0 || view.waitedStructure != 0;
    };

    TableTab.loadPage(view);
    return view;

};

// *** THE VIEW

// GROUP: WHERE and the field of the condition
TableTab.createWhereBar = function (view) {

    const bar = HGroup({ width: "100%", height: WHERE_BAR.height, align: "left center", gap: WHERE_BAR.gap, padding: WHERE_BAR.padding, shrink: 0 });
    bar.css = { borderBottom: LINE };

        view.lblWhere = Label({ text: "WHERE", fontSize: SIZE.small, fontFamily: CODE_FONT, textColor: COLORS.keyword });

        // BOX: The field of the condition, its buttons over its right end
        view.whereBox = startBox({ width: "auto", height: SIZE.control, grow: 1, color: "transparent" });
        view.whereBox.css = { minWidth: "0px" };
        view.txtWhere = Input({
            left: 0,
            top: 0,
            width: "100%",
            height: SIZE.control,
            placeholder: "a condition, Ex: city = 'İzmir' AND email IS NOT NULL",
            fontSize: SIZE.small,
            fontFamily: CODE_FONT,
            textColor: COLORS.text,
            color: "transparent",
            border: SIZE.line,
            borderColor: COLORS.edge,
            round: 4,
        });
        // WHY the element: the padding of an Input is around its field, not around its text
        view.txtWhere.inputElement.style.padding = "0px " + WHERE_BUTTONS.room + "px 0px " + WHERE_BUTTONS.textLeft + "px";
        view.txtWhere.on("keydown", function (self, event) {
            if (event.key == "Enter") TableTab.applyFilter(view, view.txtWhere.value);
            if (event.key == "Escape") TableTab.clearFilter(view);
        });
        view.txtWhere.on("input", function () { TableTab.paintWhereButtons(view); });
        TableTab.createWhereButtons(view);
        endBox();

        // BUTTON: The SELECT of the rows shown, in a new SQL tab (WHY here: the field of the condition gives it its room)
        view.btnOpenSql = createQuietButton("Open as SQL", "query", function () { TableTab.openAsSql(view); });

        // LABEL: What the structure shows (in the place of the condition)
        view.lblStructure = Label({ text: "", fontSize: SIZE.small, textColor: COLORS.softText, grow: 1, visible: 0 });

        view.schemaMenu = ContextMenu({ styleName: STYLE_NAME, items: [], onClick: function (self, item) { TableTab.onSchemaMenuClick(view, item.key); } });
        view.box.own(view.schemaMenu);
        view.btnChange = createQuietButton("Change", "edit", function () { TableTab.openSchemaMenu(view); });
        view.btnChange.visible = 0;

        view.modeTabs = Tabs({
            tabs: [{ key: "rows", text: "Rows" }, { key: "structure", text: "Structure" }],
            value: "rows",
            variant: "pill",
            styleName: STYLE_NAME,
            shrink: 0,
            ariaLabel: "Rows or structure",
            onChange: function (self) { TableTab.showMode(view, self.value); },
        });

    endGroup();

    return bar;

};

// GROUP: The buttons in the field of the condition: its window (filter-dialog.js), clear (seen when there is a text),
// then apply at the end
TableTab.createWhereButtons = function (view) {
    const group = HGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "right center", gap: WHERE_BUTTONS.gap, padding: [WHERE_BUTTONS.margin, 0] });
        view.btnFilter = TableTab.createWhereButton("filter", "Make the condition with rows", function () { FilterDialog.open(view); });
        view.btnClearWhere = TableTab.createWhereButton("cross", "Clear (Esc)", function () {
            TableTab.clearFilter(view);
            view.txtWhere.focus();
        });
        view.btnApplyWhere = TableTab.createWhereButton("enter", "Apply (Enter)", function () { TableTab.applyFilter(view, view.txtWhere.value); });
    endGroup();
    return group;
};

TableTab.createWhereButton = function (iconName, name, onClick) {
    const button = SmartButton({
        styleName: STYLE_NAME,
        width: WHERE_BUTTONS.size,
        height: WHERE_BUTTONS.size,
        labelText: "",
        iconFile: lineIcon(iconName),
        ariaLabel: name,
        style: { box: { borderColor: "transparent" } },
        onClick: onClick,
    });
    button.tooltip = Tooltip({ target: button, hintText: name, hintPosition: "bottom", styleName: STYLE_NAME });
    return button;
};

// Apply takes the main color while the text is not the condition of the rows yet
TableTab.paintWhereButtons = function (view) {
    const text = view.txtWhere.value;
    const tone = (text.trim() == view.filter) ? "" : INK_TONE;
    view.btnClearWhere.visible = text ? 1 : 0;
    if (tone != view.btnApplyWhere.tone) view.btnApplyWhere.setTone(tone);
};

TableTab.setWhereText = function (view, text) {
    view.txtWhere.value = text;
    TableTab.paintWhereButtons(view);
};

TableTab.clearFilter = function (view) {
    view.txtWhere.value = "";
    TableTab.applyFilter(view, "");
};

// GROUP: The changes and Save at the left, the pages at the right
TableTab.createFooter = function (view) {

    const footer = HGroup({ width: "100%", height: TABLE_FOOTER.height, align: "left center", gap: TABLE_FOOTER.gap, padding: TABLE_FOOTER.padding, shrink: 0, clipContent: 0 });
    footer.css = { borderTop: LINE };

        view.btnAddRow = createQuietButton("Add row", "plus", function () { TableTab.addRow(view); });
        view.btnAddRow.visible = 0;

        // GROUP: The unsaved changes (seen when there are some)
        view.changeGroup = HGroup({ hug: 1, align: "left center", gap: TABLE_FOOTER.gap, visible: 0, clipContent: 0 });
            Box({ width: SIZE.dot, height: SIZE.dot, round: SIZE.dot / 2, color: COLORS.changedDot });
            view.lblChanges = Label({ text: "", fontSize: SIZE.text, textColor: COLORS.text });
            view.btnUndo = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon("undo"), ariaLabel: "Undo", style: { box: { borderColor: "transparent" } }, onClick: function () { TableUndo.undo(view); } });
            Tooltip({ target: view.btnUndo, hintText: "Undo (" + UNDO_KEY_NAME + ")", hintPosition: "top", styleName: STYLE_NAME });
            view.btnShowSql = createQuietButton("Show SQL", "query", function () { TableTab.showSaveSql(view); });
            // (their icons are seen only when their names do not fit: fitFooter)
            view.btnDiscard = createQuietButton("Discard", "cross", function () { TableTab.discardChanges(view); });
            view.btnDiscard.icon.visible = 0;
            view.btnSave = SmartButton({ styleName: STYLE_NAME, tone: INK_TONE, labelText: "Save", iconFile: lineIcon("save"), onClick: function () { TableTab.saveChanges(view); } });
        endGroup();
        view.btnSave.icon.visible = 0;
        view.changeGroup.shrink = 0;

        // GROUP: Why the rows can not be changed
        view.readOnlyGroup = HGroup({ hug: 1, align: "left center", gap: 6, visible: 0 });
            const icon = Icon({ width: SIZE.iconSize, height: SIZE.iconSize });
            icon.load(lineIcon("lock", COLORS.icon));
            view.lblReadOnly = Label({ text: "", fontSize: SIZE.small, textColor: COLORS.softText });
        endGroup();

        // BOX: The room that pushes the pages to the right
        Box({ width: 1, height: 1, color: "transparent", grow: 1 });

        // BUTTON: Stop, while a page that takes long is read (with view.loadingCover)
        view.btnStopLoad = createQuietButton("Stop", "stop", function () { TableTab.stopLoad(view); });
        view.btnStopLoad.visible = 0;

        view.btnImport = createQuietButton("Import", "upload", function () { ImportDialog.start(view); });
        view.btnImport.visible = 0;
        view.btnExport = createExportButton(view.box, function (format) { TableTab.exportRows(view, format); }, function () {
            return (view.info.kind == "table") ? TABLE_EXPORT_FORMATS : EXPORT_FORMATS;
        });

        view.btnFirst = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon("chevronsLeft"), ariaLabel: "The first page", style: { box: { borderColor: "transparent" } }, onClick: function () { TableTab.leavePage(view, 0); } });
        view.btnPrevious = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon("chevronLeft"), ariaLabel: "The page before", style: { box: { borderColor: "transparent" } }, onClick: function () { TableTab.leavePage(view, view.offset - TABLE_PAGE_SIZE); } });
        // WHY nowrap: "1–500 of 1,284" in two lines made the footer taller and pushed its buttons
        view.lblPage = Label({ text: "", fontSize: SIZE.small, textColor: COLORS.softText, shrink: 0, css: { whiteSpace: "nowrap" } });
        view.btnNext = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon("chevronRight"), ariaLabel: "The next page", style: { box: { borderColor: "transparent" } }, onClick: function () { TableTab.leavePage(view, view.offset + TABLE_PAGE_SIZE); } });
        view.btnLast = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon("chevronsRight"), ariaLabel: "The last page", style: { box: { borderColor: "transparent" } }, onClick: function () { TableTab.leavePage(view, TableTab.lastPageOffset(view.total)); } });

        // WHY: a button gives no width away, so a footer without room is wider than its place (fitFooter measures it)
        [view.btnAddRow, view.btnStopLoad, view.btnImport, view.btnExport, view.btnFirst, view.btnPrevious, view.btnNext, view.btnLast].forEach(function (button) { button.shrink = 0; });

    endGroup();

    return footer;

};

// The DataTable of the columns of the table (made again when they change)
TableTab.createDataTable = function (view) {
    const columns = view.info.columns.map(function (column) { return TableTab.makeColumn(column, view.columnWidths[column.name]); });
    if (view.dataTable) view.dataTable.remove();
    view.dataTable = createIn(view.tableHolder, function () {
        return DataTable({
            left: 0,
            top: 0,
            width: "100%",
            height: "100%",
            columns: columns,
            idIndex: columns.length, // WHY: the row of a page is found by its index, the last value of its array
            rowHeight: TABLE_ROW_HEIGHT,
            sortKey: view.orderBy,
            sortDirection: view.descending ? "desc" : "asc",
            // WHY: the server orders the rows of every page (onSort reads them again); the page keeps its order
            sortRows: 0,
            multiple: 1,
            canSelectCell: 1,
            emptyText: "No rows.",
            styleName: STYLE_NAME,
            style: { box: { border: 0, round: 0 } },
            paintCell: function (cell, value, row, self) { TableTab.paintCell(view, cell, row, self); },
            onSort: function (self) { TableTab.onSort(view, self); },
            onCopy: function (self, text, copied) {
                TableTab.rememberCopy(text, copied, {
                    columns: self.columns,
                    textAt: function (rowIndex, columnIndex) { return view.rows[rowIndex] ? TableTab.getShownText(view, rowIndex, columnIndex) : null; },
                    valueAt: function (rowIndex, columnIndex) { return TableTab.getCellValue(view, rowIndex, columnIndex); },
                    isTextAt: function (rowIndex, columnIndex) { return TableTab.isTextCell(view, rowIndex, columnIndex); },
                });
            },
            onColumnResize: function (self, column) {
                view.columnWidths[column.key] = Math.round(column.width);
                rememberTabs();
            },
            onRowDoubleClick: function (self, row, column) {
                if (column) TableTab.startEdit(view, row.id, self.columns.indexOf(column));
            },
            onContextMenu: function (self, row, column, x, y) {
                TableTab.finishEdit(view, 1);
                const columnIndex = column ? self.columns.indexOf(column) : TableTab.findSelectedColumn(view);
                TableTab.openCellMenu(view, row.id, columnIndex, x, y);
            },
        });
    });
    // WHY: the keys write the selected cell, and the first one is the first a person writes (not an auto id)
    view.dataTable.selectedColumn = view.dataTable.columns[TableTab.findOwnColumn(view)] || null;
    view.dataTable.listenTo(view.dataTable.elem, "wheel", function () { TableTab.finishEdit(view, 1); });
    view.dataTable.listenTo(view.dataTable.elem, "keydown", function (self, event) { TableTab.onTableKey(view, event); });
    // WHY the document: with no text selected the browser sends the paste to the body (WebKit) or to the element in
    // focus (Chromium); beforepaste stopped says WebKit that the page takes a paste where nothing is editable
    view.dataTable.listenTo(document, "beforepaste", function (self, event) { if (TableTab.takesPaste(view)) event.preventDefault(); });
    view.dataTable.listenTo(document, "paste", function (self, event) { TableTab.onPasteEvent(view, event); });
};

// width: the width a drag gave it (undefined: the width of its kind)
TableTab.makeColumn = function (column, width) {
    const isNumber = (column.kind == "number");
    return {
        key: column.name,
        title: column.name,
        type: isNumber ? "number" : "text",
        align: isNumber ? "right" : "left",
        width: width || COLUMN_WIDTHS[column.kind] || "auto",
        minWidth: COLUMN_MIN_WIDTH,
        sortable: 1,
        resizable: 1,
        iconFile: column.isKey ? lineIcon("key", TableTab.keyIconColor()) : "",
    };
};

// The color of the key in the head of the grid. WHY the opposite on a dark window: the dark packages of DataTable turn
// the icons of its head over (filter: invert), so the key comes out in the color it says
TableTab.keyIconColor = function () {
    const color = getMeaningColor("key", COLORS.icon);
    return IS_DARK ? invertColor(color) : color;
};

// *** THE STRUCTURE

// "rows" or "structure": the parts of the other one are hidden
TableTab.showMode = function (view, mode) {
    TableTab.finishEdit(view, 1);
    view.mode = mode;
    const isStructure = (mode == "structure");
    view.lblWhere.visible = isStructure ? 0 : 1;
    view.whereBox.visible = isStructure ? 0 : 1;
    view.btnOpenSql.visible = isStructure ? 0 : 1;
    view.lblStructure.visible = isStructure ? 1 : 0;
    view.btnChange.visible = (isStructure && view.info && view.info.kind == "table" && !isReadOnlyConnection()) ? 1 : 0;
    view.tableHolder.visible = isStructure ? 0 : 1;
    view.footer.visible = isStructure ? 0 : 1;
    view.structureBox.visible = isStructure ? 1 : 0;
    view.lblError.visible = 0;
    if (!isStructure && view.isStale) {
        view.isStale = 0;
        TableTab.loadPage(view);
    }
    if (!isStructure) return;
    if (!view.structureTable) TableTab.createStructureView(view);
    TableTab.loadStructure(view);
};

// The columns over the CREATE statement (the indexes are in it)
TableTab.createStructureView = function (view) {
    createIn(view.structureBox, function () {
        view.structureSplit = Splitter({ direction: "vertical", firstSize: STRUCTURE.firstSize, minFirst: STRUCTURE.minHeight, minSecond: STRUCTURE.minHeight, styleName: STYLE_NAME });
    });
    createIn(view.structureSplit.first, function () {
        VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "left top", gap: LINKS.gap });
        view.structureTable = DataTable({
            width: "100%",
            height: "auto",
            grow: 1,
            columns: STRUCTURE_COLUMNS,
            idIndex: STRUCTURE.idIndex,
            rowHeight: TABLE_ROW_HEIGHT,
            emptyText: "No columns.",
            styleName: STYLE_NAME,
            style: { box: { border: 0, round: 0 } },
            onRowDoubleClick: function (self, row) { TableTab.onStructureDoubleClick(view, row); },
            onContextMenu: function (self, row, column, x, y) { TableTab.openColumnMenu(view, row, x, y); },
        });
        view.structureTable.css = { flexBasis: "0px", minHeight: "0px" };
        view.linksTable = TableTab.createLinksTable(view);
        endGroup();
    });
    view.columnMenu = ContextMenu({ styleName: STYLE_NAME, items: [], onClick: function (self, item) { TableTab.onColumnMenuClick(view, item.key); } });
    view.box.own(view.columnMenu);
    createIn(view.structureSplit.second, function () {
        view.structureEditor = CodeEditor({
            width: "100%",
            height: "100%",
            language: "sql",
            readOnly: 1,
            styleName: STYLE_NAME,
            style: { box: { border: 0, round: 0 } },
            ariaLabel: "The statement that makes the table",
        });
    });
};

// The foreign keys of the table and the ones that point at it (a double click opens the other table)
TableTab.createLinksTable = function (view) {
    const table = DataTable({
        width: "100%",
        height: 0,
        columns: LINK_COLUMNS,
        idIndex: LINKS.idIndex,
        rowHeight: TABLE_ROW_HEIGHT,
        styleName: STYLE_NAME,
        style: { box: { border: 0, round: 0 } },
        ariaLabel: "The foreign keys",
        visible: 0,
        onRowDoubleClick: function (self, row) { TableTab.onLinkDoubleClick(view, row); },
    });
    table.css = { flexShrink: "0", borderTop: LINE };
    return table;
};

// Ex: "orders.customer_id", "order_items (order_id, product_id)"; the database only when it is another one
TableTab.describeColumns = function (view, database, table, columns) {
    const name = (database == view.database) ? table : database + "." + table;
    if (columns.length == 1) return name + "." + columns[0];
    return name + " (" + columns.join(", ") + ")";
};

// The keys of the table first, then the ones of other tables (a key of the table that points at its own rows once)
TableTab.listLinks = function (structure) {
    const own = structure.foreignKeys || [];
    const others = (structure.referencedBy || []).filter(function (key) {
        return !own.some(function (item) { return item.database == key.database && item.table == key.table && item.name == key.name; });
    });
    return own.concat(others);
};

TableTab.showLinks = function (view, structure) {
    view.links = TableTab.listLinks(structure);
    const rows = view.links.map(function (key, index) {
        return [
            key.name,
            TableTab.describeColumns(view, key.database, key.table, key.columns),
            TableTab.describeColumns(view, key.referencedDatabase, key.referencedTable, key.referencedColumns),
            key.onDelete,
            key.onUpdate,
            index,
        ];
    });
    const shownRows = Math.min(rows.length, LINKS.shownRows);
    view.linksTable.visible = rows.length ? 1 : 0;
    view.linksTable.height = rows.length ? LINKS.titleRowHeight + shownRows * TABLE_ROW_HEIGHT + SIZE.line : 0;
    view.linksTable.setRows(rows);
};

// The other table of the key: the one it points at, or the one that points at this table
TableTab.onLinkDoubleClick = function (view, row) {
    const key = view.links[row.id];
    if (!key) return;
    const isOwn = (key.database == view.database && key.table == view.table);
    if (isOwn) openTableTab(key.referencedDatabase, key.referencedTable);
    else openTableTab(key.database, key.table);
};

TableTab.loadStructure = async function (view) {
    const handle = App.open.handle;
    const number = ++view.structureNumber;
    view.waitedStructure = number;
    let structure = null;
    let error = "";
    try {
        structure = await Backend.tableStructure(handle, view.database, view.table);
    } catch (answer) {
        error = answer;
    }
    // WHY the number: an older answer that comes late must not cover a newer one
    if (number != view.structureNumber || !isOpenHandle(handle)) return;
    view.waitedStructure = 0;
    view.lblError.plainText = String(error);
    view.lblError.visible = (error && view.mode == "structure") ? 1 : 0;
    if (!structure) return;
    view.structure = structure;
    TableTab.keepLinks(view, structure);
    view.btnChange.visible = (structure.kind == "table" && view.mode == "structure" && !isReadOnlyConnection()) ? 1 : 0;
    view.structureTable.setRows(structure.columns.map(TableTab.makeStructureRow));
    TableTab.showLinks(view, structure);
    view.structureEditor.setValue(structure.createSql, 1);
    const keyCount = view.links.length;
    const keysText = keyCount ? " · " + keyCount + (keyCount == 1 ? " foreign key" : " foreign keys") : "";
    view.lblStructure.plainText = structure.columns.length + (structure.columns.length == 1 ? " column" : " columns") + keysText + " · " + structure.kind;
};

// *** A CHANGE OF A LINKED TABLE (onSchemaChanged)

// true: a foreign key joins the two tables (or the keys are not known: the rows or the structure are still read)
TableTab.isLinkedTo = function (view, database, table) {
    if (!view.info) return true;
    const keys = (view.info.foreignKeys || []).concat(view.info.referencedBy || []);
    return keys.some(function (key) {
        const isOwner = (key.database == database && key.table == table);
        return isOwner || (key.referencedDatabase == database && key.referencedTable == table);
    });
};

// The foreign keys as they are now; the rows, the place and the unsaved changes of the tab stay
TableTab.refreshLinks = async function (view) {
    // WHY: the answer on its way may hold the old names (a tab that loads has no unsaved change)
    if (view.waitedLoad) TableTab.loadPage(view);
    if (view.mode == "structure") return TableTab.loadStructure(view);
    const handle = App.open.handle;
    const structure = await Backend.tableStructure(handle, view.database, view.table).catch(function () { return null; });
    if (structure && isOpenHandle(handle)) TableTab.keepLinks(view, structure);
};

TableTab.keepLinks = function (view, structure) {
    if (!view.info) return;
    view.info.foreignKeys = structure.foreignKeys;
    view.info.referencedBy = structure.referencedBy;
};

TableTab.makeStructureRow = function (column, index) {
    return [
        column.name,
        column.typeName,
        column.isNullable ? "yes" : "no",
        column.isKey ? "primary" : "",
        (column.defaultValue === null) ? "" : column.defaultValue,
        column.extra,
        column.comment,
        index,
    ];
};

// *** CHANGING THE STRUCTURE (the dialogs are in schema-dialog.js)

TableTab.openSchemaMenu = function (view) {
    if (!view.structure) return;
    const canDropIndex = SchemaDialog.getDroppableIndexes(view.structure).length > 0;
    view.schemaMenu.setItems([
        { key: "addColumn", text: "Add a column…" },
        { key: "addIndex", text: "Add an index…" },
        { key: "dropIndex", text: "Drop an index…", enabled: canDropIndex },
        "-",
        { key: "rename", text: "Rename the table…" },
        { key: "drop", text: "Drop the table…" },
    ]);
    view.schemaMenu.openBelow(view.btnChange);
};

TableTab.onSchemaMenuClick = function (view, key) {
    const structure = view.structure;
    if (!structure) return;
    if (key == "addColumn") SchemaDialog.openColumn(structure, null);
    if (key == "addIndex") SchemaDialog.addIndex(structure);
    if (key == "dropIndex") SchemaDialog.dropIndex(structure);
    if (key == "rename") SchemaDialog.renameTable(structure.database, structure.table);
    if (key == "drop") SchemaDialog.dropTable(structure.database, structure.table);
};

// The column of a row of the structure that may be changed (null: the one of a view, or of a read-only connection)
TableTab.findStructureColumn = function (view, row) {
    if (!view.structure || view.structure.kind != "table" || isReadOnlyConnection()) return null;
    return view.structure.columns[row.id] || null;
};

TableTab.onStructureDoubleClick = function (view, row) {
    const column = TableTab.findStructureColumn(view, row);
    if (column) SchemaDialog.openColumn(view.structure, column);
};

// x, y: the point of the screen the menu opens at
TableTab.openColumnMenu = function (view, row, x, y) {
    const column = TableTab.findStructureColumn(view, row);
    if (!column) return;
    view.menuColumn = column;
    view.columnMenu.setItems([
        { key: "edit", text: "Change the column…", enabled: Boolean(column.definition) },
        { key: "addAfter", text: "Add a column after it…" },
        "-",
        { key: "drop", text: "Drop the column…" },
    ]);
    view.columnMenu.openAt(x, y);
};

TableTab.onColumnMenuClick = function (view, key) {
    const column = view.menuColumn;
    if (!column || !view.structure) return;
    if (key == "edit") SchemaDialog.openColumn(view.structure, column);
    if (key == "addAfter") SchemaDialog.openColumn(view.structure, null, column.name);
    if (key == "drop") SchemaDialog.dropColumn(view.structure, column);
};

// *** THE PAGES

// The rows the table shows: its condition, its order and its page
TableTab.makeRequest = function (view) {
    return {
        database: view.database,
        table: view.table,
        filter: view.filter,
        orderBy: view.orderBy,
        descending: view.descending,
        offset: view.offset,
        limit: TABLE_PAGE_SIZE,
        knownTotal: view.knownTotal,
    };
};

// The offset of the last page of total rows
TableTab.lastPageOffset = function (total) {
    if (total == 0) return 0;
    return Math.floor((total - 1) / TABLE_PAGE_SIZE) * TABLE_PAGE_SIZE;
};

TableTab.pageCount = 0;
TableTab.waitedKeys = new Set(); // the keys of the pages asked whose answers have not come

TableTab.loadPage = async function (view) {

    const handle = App.open.handle;
    const loadNumber = ++view.loadNumber;
    const request = TableTab.makeRequest(view);
    // WHY: the answer of the page asked before is dropped (the number), so its query is stopped too, not left to run
    if (view.waitedLoad) TableTab.stopQuery(handle, view.loadKey);
    // WHY a key for each page: a Stop that comes late must not stop the next page
    request.cancelKey = "page-" + (++TableTab.pageCount);

    view.loadKey = request.cancelKey;
    view.waitedLoad = loadNumber;
    TableTab.showLoadingLater(view, loadNumber);
    TableTab.waitedKeys.add(request.cancelKey);
    let page = null;
    let error = "";
    try {
        page = await Backend.tablePage(handle, request);
    } catch (answer) {
        error = answer;
    }
    TableTab.waitedKeys.delete(request.cancelKey);
    // WHY the number: an older answer that comes late must not cover a newer one
    if (loadNumber != view.loadNumber || !isOpenHandle(handle)) return;
    view.waitedLoad = 0;
    TableTab.hideLoading(view);

    // WHY: the rows of a later page went (a Save, another session): the last page that has rows comes in its place,
    // not an empty "1,001–1,000 of 900"
    const lastOffset = page ? TableTab.lastPageOffset(page.total) : 0;
    if (page && page.rows.length == 0 && lastOffset < page.offset) {
        view.offset = lastOffset;
        return TableTab.loadPage(view);
    }
    TableTab.showError(view, error);
    if (!page && view.isWritten) return TableTab.dropWrittenRows(view, error);
    if (!page) return TableTab.backToShown(view);
    TableTab.showPage(view, page);
    const isOrderKept = (page.orderBy == request.orderBy);
    view.shown = { filter: request.filter, orderBy: page.orderBy, descending: isOrderKept && request.descending, offset: page.offset };

};

// The rows asked did not come (an error, a Stop): the ones read before stay, with the condition, the order and the place
// they were read with. WHY: they stood under a condition they were not read with, the Export took that one, and the next
// press of a page button passed over the page that did not come. (The field keeps the condition written, to be changed)
TableTab.backToShown = function (view) {
    const shown = view.shown;
    if (!shown) return;
    view.filter = shown.filter;
    TableTab.paintWhereButtons(view);
    view.orderBy = shown.orderBy;
    view.descending = shown.descending;
    view.offset = shown.offset;
    view.knownTotal = view.total;
    if (shown.orderBy) view.dataTable.sortBy(shown.orderBy, shown.descending ? "desc" : "asc");
    else view.dataTable.clearSort();
    TableTab.paintFooter(view);
};

// WHY later: a page that comes at once shows no cover (no flash)
TableTab.showLoadingLater = function (view, loadNumber) {
    view.box.after(TABLE_LOAD_SHOWN_WAIT, function () {
        if (view.waitedLoad != loadNumber) return;
        const askedAt = Date.now() - TABLE_LOAD_SHOWN_WAIT;
        view.loadingCover.setMessageText(TABLE_LOAD_TEXT);
        view.loadingCover.open();
        view.btnStopLoad.visible = 1;
        if (view.stopLoadCount) view.stopLoadCount();
        view.stopLoadCount = view.box.every(TABLE_LOAD_COUNT_STEP, function () {
            const seconds = Math.round((Date.now() - askedAt) / 1000);
            view.loadingCover.setMessageText(TABLE_LOAD_TEXT + " " + seconds + " s");
        });
    });
};

TableTab.hideLoading = function (view) {
    if (view.stopLoadCount) view.stopLoadCount();
    view.stopLoadCount = null;
    view.loadingCover.close();
    view.btnStopLoad.visible = 0;
};

// WHY again: a Stop that comes before the query reached the server finds nothing to stop (cancel_query: false)
TableTab.stopQuery = async function (handle, key) {
    for (let attempt = 0; attempt < TABLE_STOP.attempts; attempt++) {
        if (!TableTab.waitedKeys.has(key) || !isOpenHandle(handle)) return;
        const isStopped = await Backend.cancelQuery(handle, key).catch(function () { return true; });
        if (isStopped) return;
        await new Promise(function (resolve) { setTimeout(resolve, TABLE_STOP.wait); });
    }
};

// Stop: the page asked is let go (its answer dropped, its query stopped); the rows shown stay, with the condition,
// the order and the page they were read with (the field keeps the condition written, to be changed)
TableTab.stopLoad = function (view) {
    if (!view.waitedLoad || !App.open) return;
    TableTab.stopQuery(App.open.handle, view.loadKey);
    view.loadNumber++;
    view.waitedLoad = 0;
    TableTab.hideLoading(view);
    if (view.isWritten) return TableTab.dropWrittenRows(view, "");
    if (!view.shown) {
        TableTab.showError(view, "Stopped: the rows were not read. Refresh (F5) reads them again.");
        return;
    }
    TableTab.backToShown(view);
    setStatus("Stopped: the rows shown are the ones read before", "warn", 4000);
};

TableTab.showPage = function (view, page) {
    const signature = JSON.stringify(page.info.columns.map(function (column) { return [column.name, column.kind, column.isKey]; }));
    view.info = page.info;
    view.rows = page.rows;
    view.rowsNumber++;
    // WHY: an open menu is about a row that is gone (its Delete would mark the row that came to its place)
    view.menu.close();
    view.textCells = new Set((page.numberTexts || []).map(function (cell) { return cell[0] + ":" + cell[1]; }));
    view.serverRowCount = page.rows.length;
    view.total = page.total;
    view.knownTotal = page.total;
    view.offset = page.offset;
    TableTab.forgetChanges(view);
    // WHY: a column the table has no more (renamed or dropped since the tab was opened) orders nothing: the server
    // ordered the rows by the key, ascending, and the arrow goes
    if (page.orderBy != view.orderBy) {
        view.orderBy = page.orderBy;
        view.descending = false;
        if (view.dataTable) view.dataTable.clearSort();
    }
    if (signature != view.columnsSignature) {
        view.columnsSignature = signature;
        TableTab.createDataTable(view);
    }
    view.dataTable.setRows(view.rows.map(function (cells, rowIndex) { return TableTab.makeShownRow(view, rowIndex); }));
    TableTab.paintCells(view);
    TableTab.paintFooter(view);
    view.numbersText = view.table + " · " + formatCount(view.total) + (view.total == 1 ? " row · " : " rows · ") + page.millis + " ms";
    if (App.activeTab && App.activeTab.view == view) setNumbers(view.numbersText);
    // WHY here: the condition of the tab is kept once its rows came
    rememberTabs();
};

// The page goes, after the person lets its changes go. WHY not in a Save: they are on their way to the server, so the
// question "Discard?" would not be true
TableTab.leavePage = async function (view, offset) {
    if (view.isSaving) {
        TableTab.sayBusy(view);
        return false;
    }
    TableTab.finishEdit(view, 1);
    if (view.hasChanges() && !(await TableTab.confirmLetGo(view))) return false;
    view.offset = Math.max(0, offset);
    TableTab.loadPage(view);
    return true;
};

// The question before the changes of the tab go
TableTab.confirmLetGo = function (view) {
    if (!view.isInDoubt) return confirmDiscard(view.getUnsavedCount());
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Let the changes go?",
        messageText: "The answer of the last Save was lost: its changes may be in the table or not, and the rows will show it. Save asks the server again.",
        confirmText: "Let them go",
        danger: 1,
    });
};

TableTab.applyFilter = async function (view, filter) {
    // WHY here too: the condition that was written stays in its field
    if (view.isSaving) return TableTab.sayBusy(view);
    const oldFilter = view.filter;
    view.filter = filter.trim();
    view.knownTotal = null;
    TableTab.paintWhereButtons(view);
    const isLeft = await TableTab.leavePage(view, 0);
    if (isLeft) return;
    view.filter = oldFilter;
    // WHY: the field shows the condition of the rows (and of Export), not the one that was let go
    TableTab.setWhereText(view, oldFilter);
};

// DataTable ordered the rows of the page itself; the server orders all the pages (a page of the order from the first)
TableTab.onSort = async function (view, dataTable) {
    const old = { orderBy: view.orderBy, descending: view.descending };
    view.orderBy = dataTable.sortKey;
    view.descending = (dataTable.sortDirection == "desc");
    const isLeft = await TableTab.leavePage(view, 0);
    if (isLeft) return;
    view.orderBy = old.orderBy;
    view.descending = old.descending;
    if (old.orderBy) dataTable.sortBy(old.orderBy, old.descending ? "desc" : "asc");
    else dataTable.clearSort();
};

TableTab.showError = function (view, error) {
    view.lblError.plainText = String(error);
    view.lblError.visible = (error && view.mode == "rows") ? 1 : 0;
    if (error) setStatus("The rows of " + view.table + " could not be read", "error");
};

// In a narrow tab Open as SQL, Add row, Show SQL, Import and Export show only their icons (setLabelText("")), their names in a bubble
TableTab.fitButtons = function (view) {
    const width = view.box.width;
    if (!width) return; // WHY: a tab that is not shown has no width
    const isNarrow = (width < BUTTON_ICONS_WIDTH) ? 1 : 0;
    if (isNarrow == view.isNarrow) return;
    view.isNarrow = isNarrow;
    // WHY: in the narrowest window (820 px) the footer had 11 px too few and cut "1–500 of 1,284"
    view.footer.gap = isNarrow ? TABLE_FOOTER.narrowGap : TABLE_FOOTER.gap;
    view.changeGroup.gap = view.footer.gap;
    view.namedButtons.forEach(function (button) {
        // WHY below: the WHERE bar is at the top of the tab, a bubble above it would cover the names of the tabs
        TableTab.showButtonName(button, !isNarrow, (button == view.btnOpenSql) ? "bottom" : "top");
    });
};

// A button with its name in it, or only its icon and its name in a bubble
TableTab.showButtonName = function (button, isNamed, hintPosition) {
    if (isNamed == Boolean(button.labelText)) return;
    button.setLabelText(isNamed ? button.ariaLabel : "");
    if (button.tooltip) button.tooltip.remove();
    button.tooltip = isNamed ? null : createIn(button, function () {
        return Tooltip({ target: button, hintText: button.ariaLabel, hintPosition: hintPosition, styleName: STYLE_NAME });
    });
};

// The steps that give room to the footer, one after the other, until it fits: 1: Show SQL is an icon, 2: Discard too, 3:
// Save too, 4: only the number of the changes, and no arrow to the first and to the last page. WHY measured, not a width of the tab: the
// count of the changes and the numbers of the page are as long as the table is big
const FOOTER_STEP_COUNT = 4;

TableTab.fitFooter = function (view) {
    const footerElem = view.footer.elem;
    // WHY not in a Save: its button waits (its clock), and the footer is painted again after it
    if (!view.info || !footerElem.clientWidth || view.isSaving) return;
    const measuredWith = [footerElem.clientWidth, view.isNarrow, view.getChangeCount(), view.lblPage.text, view.btnStopLoad.visible].join(" ");
    if (view.footerMeasuredWith == measuredWith) return;
    view.footerMeasuredWith = measuredWith;
    for (let step = 0; step <= FOOTER_STEP_COUNT; step++) {
        TableTab.setFooterStep(view, step);
        if (footerElem.scrollWidth <= footerElem.clientWidth) return;
    }
};

TableTab.setFooterStep = function (view, step) {
    const count = view.getChangeCount();
    const countText = (count == 1) ? "1 change" : formatCount(count) + " changes";
    TableTab.showButtonName(view.btnShowSql, step < 1 && !view.isNarrow, "top");
    TableTab.showButtonName(view.btnDiscard, step < 2, "top");
    TableTab.showButtonName(view.btnSave, step < 3, "top");
    view.btnDiscard.icon.visible = (step < 2) ? 0 : 1;
    view.btnSave.icon.visible = (step < 3) ? 0 : 1;
    view.lblChanges.text = (step < 4) ? countText : formatCount(count);
    view.btnFirst.visible = (step < 4) ? 1 : 0;
    view.btnLast.visible = (step < 4) ? 1 : 0;
};

TableTab.paintFooter = function (view) {
    const count = view.getChangeCount();
    view.changeGroup.visible = (count > 0) ? 1 : 0;
    view.readOnlyGroup.visible = view.info.canEdit ? 0 : 1;
    view.btnAddRow.visible = view.info.canEdit ? 1 : 0;
    view.btnImport.visible = (view.info.kind == "table" && !isReadOnlyConnection()) ? 1 : 0;
    view.lblReadOnly.plainText = view.info.readOnlyReason;
    const first = (view.total == 0) ? 0 : view.offset + 1;
    const last = view.offset + view.serverRowCount;
    view.lblPage.text = formatCount(first) + "–" + formatCount(last) + " of " + formatCount(view.total);
    view.btnFirst.setEnabled(view.offset > 0 ? 1 : 0);
    view.btnPrevious.setEnabled(view.offset > 0 ? 1 : 0);
    view.btnNext.setEnabled(last < view.total ? 1 : 0);
    view.btnLast.setEnabled(last < view.total ? 1 : 0);
    TableTab.fitFooter(view);
};

// *** THE CELLS

// A value as the table shows it: NULL, the first bytes of a binary value, or the text
TableTab.toShownText = function (value) {
    if (value === null) return "NULL";
    if (typeof value == "object" && value.file) return "File " + value.name + " (" + formatCount(value.binary) + " bytes)";
    if (typeof value == "object") {
        const isCut = (value.hex.length / 2 < value.binary);
        return "0x" + value.hex + (isCut ? "…" : "") + " (" + formatCount(value.binary) + " bytes)";
    }
    return value;
};

// The text of a cell: its value, or what a new row takes for a value not given: "auto" (the server gives it),
// "DEFAULT" (the default of the column), "NULL", or "required" (Save needs a value)
TableTab.getShownText = function (view, rowIndex, columnIndex) {
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    if (value !== undefined) return TableTab.toShownText(value);
    const column = view.info.columns[columnIndex];
    if (column.isAuto) return "auto";
    if (column.defaultValue !== null) return "DEFAULT";
    if (column.isNullable) return "NULL";
    return "required";
};

// A value of a new row that Save needs and the row does not have yet
TableTab.isMissing = function (view, rowIndex, columnIndex) {
    return TableTab.getCellValue(view, rowIndex, columnIndex) === undefined && TableTab.getShownText(view, rowIndex, columnIndex) == "required";
};

// The value of a cell now: its change, else what the server sent (undefined: a value of a new row not given)
TableTab.getCellValue = function (view, rowIndex, columnIndex) {
    const edits = view.changes.get(rowIndex);
    const name = view.info.columns[columnIndex].name;
    if (edits && edits.has(name)) return edits.get(name);
    return view.rows[rowIndex][columnIndex];
};

TableTab.isChanged = function (view, rowIndex, columnIndex) {
    const edits = view.changes.get(rowIndex);
    return Boolean(edits && edits.has(view.info.columns[columnIndex].name));
};

// The array a row of the DataTable shows: the texts of its cells, then its index in the page
TableTab.makeShownRow = function (view, rowIndex) {
    const shown = view.info.columns.map(function (column, columnIndex) {
        return TableTab.getShownText(view, rowIndex, columnIndex);
    });
    shown.push(rowIndex);
    return shown;
};

// The colors of the cells again, after a change the rows of DataTable do not hold (the changes, the deleted rows)
TableTab.paintCells = function (view) {
    if (view.dataTable) view.dataTable.paintCells();
};

// A changed cell is yellow, a new row green, a row to delete red and crossed out; NULL, a binary value and a value
// a new row takes by itself are faint (NULL and that value also italic). (paintCell of DataTable: also the rows the
// scroll makes later)
TableTab.paintCell = function (view, cell, row, dataTable) {
    const rowIndex = row.id;
    const columnIndex = dataTable.columns.indexOf(cell.column);
    const isAdded = view.added.has(rowIndex);
    const isDeleted = view.deleted.has(rowIndex);
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const isTaken = (value === null || value === undefined);
    const isFaint = isTaken || typeof value == "object" || isDeleted;
    cell.color = TableTab.getCellColor(view, rowIndex, columnIndex, isAdded, isDeleted);
    cell.label.textColor = TableTab.getTextColor(view, rowIndex, columnIndex, isFaint);
    cell.label.italic = isTaken ? 1 : 0;
    cell.label.css = { textDecoration: isDeleted ? "line-through" : "none" };
};

// A value that is missing is red, a faint one faint; the others say their kind in the colored themes (a number, a date)
TableTab.getTextColor = function (view, rowIndex, columnIndex, isFaint) {
    if (TableTab.isMissing(view, rowIndex, columnIndex)) return COLORS.danger;
    if (isFaint) return COLORS.faintText;
    return getMeaningColor(view.info.columns[columnIndex].kind, COLORS.text);
};

TableTab.getCellColor = function (view, rowIndex, columnIndex, isAdded, isDeleted) {
    if (isDeleted) return COLORS.deleted;
    if (TableTab.isChanged(view, rowIndex, columnIndex) && !isAdded) return COLORS.changed;
    if (isAdded) return COLORS.added;
    return "transparent";
};

// Why a cell can not be written ("": it can)
TableTab.whyNotEditable = function (view, rowIndex, columnIndex) {
    const rowReason = TableTab.whyRowNotEditable(view, rowIndex);
    if (rowReason) return rowReason;
    if (view.info.columns[columnIndex].kind == "binary") return "A binary value is written from a file: Load from a file in the menu of the cell.";
    // WHY the value too: SQLite keeps bytes in a column of any type, and a field would write them as a text
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    if (value !== null && typeof value == "object") return "The cell holds bytes: a text can not show them, so they are changed in an SQL tab.";
    // WHY: the field gives every line break as "\n"; mixed ones would change without a word, even when nothing is written
    if (TableTab.findLineBreak(value) === null) return "A value with mixed line breaks is changed in an SQL tab.";
    return "";
};


// Why no cell of a row can be written ("": they can; a cell of bytes takes a file or NULL)
TableTab.whyRowNotEditable = function (view, rowIndex) {
    if (!view.info.canEdit) return view.info.readOnlyReason;
    if (view.deleted.has(rowIndex)) return "The row is deleted at Save: keep it to change it.";
    return "";
};

// *** A CELL OF BYTES: a file goes into it (the app keeps the file until the Save), its value goes to a file, a
// picture is shown in the window of the value

// The cell as the app finds it to read its whole value: { key, column, bytesStart }; null when it can not be found
// (a new row, a table with no key, a cell changed on the page, a value that is not bytes)
TableTab.findCellRequest = function (view, rowIndex, columnIndex) {
    if (rowIndex >= view.serverRowCount || !view.info.key.length) return null;
    if (TableTab.isChanged(view, rowIndex, columnIndex)) return null;
    const value = view.rows[rowIndex][columnIndex];
    if (value === null || typeof value != "object") return null;
    const key = view.info.key.map(function (name) {
        const keyIndex = view.info.columns.findIndex(function (column) { return column.name == name; });
        return view.rows[rowIndex][keyIndex];
    });
    if (key.some(function (part) { return typeof part != "string"; })) return null;
    return { key: key, column: view.info.columns[columnIndex].name, bytesStart: { binary: value.binary, hex: value.hex } };
};

// The rows of the page are the ones a file was chosen for (a file chosen while they were read again is not put
// into another row)
TableTab.isSameRows = function (view, handle, rowsNumber) {
    return isOpenHandle(handle) && view.rowsNumber == rowsNumber && !TableTab.isBusy(view);
};

// The open dialog of the system, then the file into the cell (as a change: Save writes it)
TableTab.loadFile = async function (view, rowIndex, columnIndex) {
    const handle = App.open.handle;
    const rowsNumber = view.rowsNumber;
    let chosen = null;
    try {
        const path = await Backend.chooseCellFile();
        if (!path) return;
        chosen = await Backend.keepCellFile(path);
    } catch (error) {
        showError(error);
        return;
    }
    if (!TableTab.isSameRows(view, handle, rowsNumber) || !view.rows[rowIndex]) {
        setStatus("Not loaded: the rows were read again or saved while the file was chosen", "warn", EDIT_WARNING_MS);
        return;
    }
    TableTab.setCell(view, rowIndex, columnIndex, { binary: chosen.binary, hex: chosen.hex, file: chosen.token, name: chosen.name });
    setStatus("The file " + chosen.name + " goes into the cell at Save", "", EDIT_WARNING_MS);
};

// The whole value of the cell into a file the person chooses
TableTab.saveFile = async function (view, rowIndex, columnIndex) {
    const handle = App.open.handle;
    const cell = TableTab.findCellRequest(view, rowIndex, columnIndex);
    if (!cell) return;
    const fileName = view.table + "-" + cell.column + TableTab.findFileEnding(view.rows[rowIndex][columnIndex]);
    try {
        const path = await Backend.chooseCellSavePath(fileName);
        if (!path) return;
        const size = await Backend.saveCellFile(handle, view.database, view.table, cell, path);
        setStatus("Saved " + formatCount(size) + " bytes to the file", "success", EDIT_WARNING_MS);
    } catch (error) {
        showError(error);
    }
};

// ".png" for a value whose first bytes say a picture of that type; else ".bin"
TableTab.findFileEnding = function (value) {
    const type = ValueDialog.findPictureType(value);
    if (!type) return ".bin";
    return "." + type.split("/")[1].replace("jpeg", "jpg");
};

// *** WRITING A CELL: a field over it, on the page

// WHY: when a Save ends or a page comes, the changes of the page are let go (the rows are read again), so a cell
// written, a row added or deleted while one waits would be lost without a word
TableTab.isBusy = function (view) {
    return view.isSaving || view.waitedLoad != 0 || view.isInDoubt;
};

// Why the rows can not be changed now, in the status bar
TableTab.sayBusy = function (view) {
    let text = "Reading the rows: they can be changed when they come";
    if (view.isInDoubt) text = "The answer of the last Save was lost: press Save to ask the server again";
    if (view.isSaving) text = "Saving: the rows can be changed when it ends";
    setStatus(text, "warn", BUSY_NOTE_MS);
};

// true (and the status says why) when the page can not be changed now
TableTab.refuseWhileBusy = function (view) {
    if (!TableTab.isBusy(view)) return false;
    TableTab.sayBusy(view);
    return true;
};

TableTab.startEdit = function (view, rowIndex, columnIndex) {

    if (!view.rows[rowIndex] || TableTab.refuseWhileBusy(view)) return;
    const reason = TableTab.whyNotEditable(view, rowIndex, columnIndex);
    // WHY a window: a cell that is only read can still be read whole; a JSON value is written over lines of its own
    if (reason || view.info.columns[columnIndex].kind == "json") {
        TableTab.openValue(view, rowIndex, columnIndex);
        return;
    }
    TableTab.finishEdit(view, 1);

    // (null: the row is not made, out of the view)
    const row = view.dataTable.getRow(rowIndex);
    if (!row) return;
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const lineBreak = TableTab.findLineBreak(value);
    const minWidth = lineBreak ? CELL_AREA.minWidth : CELL_EDITOR_MIN_WIDTH;
    const place = TableTab.findEditorPlace(view, row.cells[columnIndex].elem.getBoundingClientRect(), minWidth);

    const link = lineBreak ? null : TableTab.findLinkOfColumn(view, columnIndex);
    if (link) {
        TableTab.openLinkField(view, place, rowIndex, columnIndex, link);
        return;
    }
    const choices = lineBreak ? [] : TableTab.findChoices(view, rowIndex, columnIndex);
    if (choices.length) {
        TableTab.openChoiceField(view, place, rowIndex, columnIndex, choices);
        return;
    }
    const editor = lineBreak ? TableTab.createAreaField(place, value) : TableTab.createLineField(view, place, rowIndex, columnIndex);
    Object.assign(editor, { view: view, rowIndex: rowIndex, columnIndex: columnIndex, lineBreak: lineBreak });
    view.editor = editor;
    TableTab.listenToEditor(view, editor);
    // WHY preventScroll: a field that reaches the edge of the window would scroll the whole page aside (page never
    // scrolls, so it stayed there until the field was gone)
    editor.textElem.focus({ preventScroll: true });
    editor.textElem.select();

};

// The place of a field over a cell (rect: of the cell): the whole cell at least, wider when there is room; moved
// inside the table when the cell is cut by its edge (WHY: a field out of the window scrolled the whole page aside)
TableTab.findEditorPlace = function (view, rect, minWidth) {
    const tableRect = view.dataTable.elem.getBoundingClientRect();
    const wanted = Math.max(rect.width, Math.min(minWidth, tableRect.right - rect.left));
    const width = Math.min(wanted, tableRect.width);
    const left = Math.max(tableRect.left, Math.min(rect.left, tableRect.right - width));
    return { left: left, top: rect.top, width: width, height: rect.height };
};

// Enter keeps the text when its column takes it (else the field stays, with why), Escape leaves the cell as it was,
// the arrows change a whole number by one; leaving the field keeps a text the column takes
TableTab.listenToEditor = function (view, editor) {
    const column = view.info.columns[editor.columnIndex];
    const isWholeNumber = (CellValues.readType(column, TableTab.connectionKind()).form == "integer");
    editor.field.listenTo(editor.textElem, "keydown", function (self, event) {
        // WHY: in a value of more lines Shift+Enter writes a line break; Enter keeps the text in both fields
        if (editor.lineBreak && event.key == "Enter" && event.shiftKey) return;
        if (editor.calendarButton && event.altKey && event.key == "ArrowDown") {
            event.preventDefault();
            TableTab.toggleCalendar(editor, 1);
            return;
        }
        if (isWholeNumber && (event.key == "ArrowUp" || event.key == "ArrowDown")) {
            event.preventDefault();
            TableTab.stepNumber(editor, (event.key == "ArrowUp") ? 1 : -1);
            return;
        }
        if (event.key != "Enter" && event.key != "Escape") return;
        event.preventDefault();
        if (event.key == "Enter" && !TableTab.canKeepEdit(view, editor)) return;
        TableTab.finishEdit(view, (event.key == "Enter") ? 1 : 0);
        // WHY: the keys go on in the rows (an arrow to the next row, Enter to write it)
        view.dataTable.elem.focus({ preventScroll: true });
    });
    const onFocusOut = function (self, event) {
        // WHY: a part of the field (its calendar) takes the focus for a while
        if (TableTab.isInEditor(editor, event.relatedTarget)) return;
        TableTab.finishEdit(view, 1);
    };
    editor.field.listenTo(editor.textElem, "focusout", onFocusOut);
    editor.field.listenTo(document, "focusout", function (self, event) {
        if (editor.calendar && editor.calendar.elem.contains(event.target)) onFocusOut(self, event);
    });
};

// elem is the field, or a part of it (its button, its calendar)
TableTab.isInEditor = function (editor, elem) {
    if (!elem) return false;
    if (editor.field.elem.contains(elem)) return true;
    return (editor.parts || []).some(function (part) { return part.elem.contains(elem); });
};

TableTab.stepNumber = function (editor, step) {
    // (an empty field counts from 0)
    const stepped = CellValues.stepInteger(editor.textElem.value.trim() || "0", step);
    if (stepped === null) return;
    editor.textElem.value = stepped;
    editor.textElem.dispatchEvent(new Event("input", { bubbles: true }));
};

// true when the text of the field can be kept; else the field shows why (its warning dot, and the status bar)
TableTab.canKeepEdit = function (view, editor) {
    const read = TableTab.readEditor(view, editor);
    if (!read.reason) return true;
    // WHY two ways: the field shows no warning on an empty text (its mark of a required value says it)
    if (editor.field.required && editor.textElem.value == "") {
        editor.field.checkIfInputIsRequiredAndEmpty();
    } else {
        editor.field.setWarningText(read.reason);
        editor.field.showWarningIfNotValid(0);
    }
    setStatus(read.reason, "warn", EDIT_WARNING_MS);
    return false;
};

// The kind of the open connection ("mysql", "postgres", "sqlite")
TableTab.connectionKind = function () {
    return App.open ? App.open.connection.kind : "";
};

// The whole value of a cell in a window (value-dialog.js): written when the cell can be, else read with why not
TableTab.openValue = function (view, rowIndex, columnIndex) {
    TableTab.finishEdit(view, 1);
    const handle = App.open.handle;
    const column = view.info.columns[columnIndex];
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const reason = TableTab.whyNotEditable(view, rowIndex, columnIndex);
    const lineBreak = TableTab.findLineBreak(value);
    const rowsNumber = view.rowsNumber;
    // "": written; else why not (the window stays open with its text)
    const write = function (text) {
        if (!isOpenHandle(handle) || !view.rows[rowIndex]) return "The connection or the tab is closed.";
        // WHY: the row of rowIndex may be another one now
        if (view.rowsNumber != rowsNumber) return "The rows were read again: copy the text, close the window and open the cell again.";
        if (TableTab.isBusy(view)) return "The rows are saved or read now: Apply again when it ends.";
        // WHY: the editor gives its lines with "\n" only; a value of "\r\n" keeps its own
        const written = lineBreak ? text.split("\n").join(lineBreak) : text;
        // WHY the check of the cell: the window must not take what the cell refuses (12.345 in a DECIMAL(12,2): MySQL
        // and PostgreSQL would save 12.35 with no error, SQLite would keep a date that is not one)
        const read = TableTab.readPastedText(view, columnIndex, written);
        if (read.reason) return read.reason;
        TableTab.setCell(view, rowIndex, columnIndex, read.value);
        return "";
    };
    const cell = TableTab.findCellRequest(view, rowIndex, columnIndex);
    const loadPicture = function () {
        return Backend.cellPicture(handle, view.database, view.table, cell);
    };
    const canShowPicture = Boolean(cell) && Boolean(ValueDialog.findPictureType(value));
    ValueDialog.open({
        titleText: view.table + " · " + column.name,
        value: (value === undefined) ? null : value,
        loadPicture: canShowPicture ? loadPicture : null,
        isJson: (column.kind == "json"),
        note: reason,
        placeholder: TableTab.getShownText(view, rowIndex, columnIndex), // (NULL, required, DEFAULT...)
        onApply: reason ? null : write,
    });
};

// TEXTFIELD: The field of a value of one line, as high as its cell, with nothing around it (no title): its warning
// dot says why a text is not kept (CellValues). A number is written at the right, as in its cell. { field, textElem }
TableTab.createLineField = function (view, place, rowIndex, columnIndex) {
    const column = view.info.columns[columnIndex];
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const isEmpty = (value === null || value === undefined);
    const hasCalendar = TableTab.hasCalendar(column);
    const field = createIn(page, function () {
        return TextField({
            left: place.left,
            top: place.top,
            // WHY a cell high: the button of the calendar is as wide as it is high, next to the field
            width: hasCalendar ? place.width - place.height : place.width,
            styleName: STYLE_NAME,
            titleText: "",
            titlePosition: "above",
            placeholder: isEmpty ? TableTab.getShownText(view, rowIndex, columnIndex) : "",
            // WHY only a number or a date: an empty text is a value, an empty number is NULL (readTypedValue)
            // (not over a value a new row takes: empty, it is the default of the column)
            required: (TableTab.needsValue(column) && value !== undefined) ? 1 : 0,
            requiredText: NEEDS_VALUE_TEXT,
            maxLength: 0,
            // WHY a ground: minimal is transparent (a field on its page), and this one lies over the cells
            backgroundColor: COLORS.ground,
            focusBackgroundColor: COLORS.ground,
            value: isEmpty ? "" : value,
        });
    });
    field.input.textAlign = (column.kind == "number") ? "right" : "left";
    // WHY: a value of a table is data, not prose: no lines under its words
    field.input.inputElement.spellcheck = false;
    const editor = { field: field, textElem: field.input.inputElement, parts: [] };
    if (hasCalendar) TableTab.addCalendarButton(editor, place);
    return editor;
};

// A number or a date of a NOT NULL column: an empty field is no value
TableTab.needsValue = function (column) {
    return !column.isNullable && (column.kind == "number" || column.kind == "date");
};

// A date or a date with its time (not a time alone, a year or a span): a day is chosen from a calendar
TableTab.hasCalendar = function (column) {
    const form = CellValues.readType(column, TableTab.connectionKind()).form;
    return form == "date" || form == "datetime";
};

// SMARTBUTTON: the button of the calendar, right of the field. WHY no focus of its own: the field keeps the text and
// the keys while the calendar is open (a day chosen goes into the field)
TableTab.addCalendarButton = function (editor, place) {
    const button = createIn(page, function () {
        return SmartButton({
            left: place.left + place.width - place.height,
            top: place.top,
            width: place.height,
            height: place.height,
            styleName: STYLE_NAME,
            labelText: "",
            iconFile: lineIcon("calendar"),
            // WHY a ground: the button lies over the cells, as the field
            style: { box: { color: COLORS.ground }, hover: { color: COLORS.ground } },
            ariaLabel: "Choose a day (Alt+↓)",
            onClick: function () { TableTab.toggleCalendar(editor); },
        });
    });
    button.on("mousedown", function (self, event) { event.preventDefault(); });
    editor.calendarButton = button;
    editor.parts.push(button);
};

// DATEPICKER: the calendar of a field of a date, under it (above it when there is no room). A day chosen changes only
// the date of the text (its time stays); Enter keeps it, as a text written
TableTab.toggleCalendar = function (editor, withKeys = 0) {
    if (editor.calendar) {
        TableTab.closeCalendar(editor);
        return;
    }
    const text = editor.textElem.value;
    const calendar = createIn(page, function () {
        return DatePicker({
            left: 0,
            top: 0,
            inline: 1,
            date: CellValues.readDatePart(text) || null,
            showClearButton: 0,
            styleName: STYLE_NAME,
            onChange: function (self) { TableTab.putChosenDay(editor, self.value); },
        });
    });
    editor.calendar = calendar;
    editor.parts.push(calendar);
    TableTab.placeCalendar(editor);
    calendar.panel.on("keydown", function (self, event) {
        if (event.key != "Escape") return;
        event.preventDefault();
        TableTab.closeCalendar(editor);
    });
    if (withKeys) calendar.panel.elem.focus({ preventScroll: true });
};

TableTab.placeCalendar = function (editor) {
    const fieldRect = editor.field.elem.getBoundingClientRect();
    const right = editor.calendarButton.elem.getBoundingClientRect().right;
    const width = editor.calendar.elem.offsetWidth;
    const height = editor.calendar.elem.offsetHeight;
    const below = fieldRect.bottom + CALENDAR_GAP;
    const hasRoomBelow = (below + height <= page.height - SCREEN_EDGE);
    editor.calendar.top = withPageZoom(hasRoomBelow ? below : fieldRect.top - CALENDAR_GAP - height);
    editor.calendar.left = withPageZoom(Math.max(SCREEN_EDGE, right - width));
};

TableTab.closeCalendar = function (editor) {
    const calendar = editor.calendar;
    if (!calendar) return;
    editor.calendar = null;
    editor.parts = editor.parts.filter(function (part) { return part !== calendar; });
    const hadFocus = calendar.elem.contains(document.activeElement);
    calendar.remove();
    if (hadFocus) editor.textElem.focus({ preventScroll: true });
};

// day: "YYYY-MM-DD"
TableTab.putChosenDay = function (editor, day) {
    if (!day) return;
    const column = editor.view.info.columns[editor.columnIndex];
    const type = CellValues.readType(column, TableTab.connectionKind());
    editor.textElem.value = CellValues.putDate(editor.textElem.value, day, type);
    editor.textElem.dispatchEvent(new Event("input", { bubbles: true }));
    TableTab.closeCalendar(editor);
    editor.textElem.focus({ preventScroll: true });
};

// The values a cell is chosen from ([{ value, label }]: an ENUM, a yes / no, with NULL when the column takes it); []
// when it is written. WHY [] for a yes / no that holds another number (a tinyint(1) may keep 5): a list would hide it.
TableTab.findChoices = function (view, rowIndex, columnIndex) {
    const column = view.info.columns[columnIndex];
    const choices = CellValues.readChoices(column, TableTab.connectionKind());
    if (!choices.length) return [];
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const isListed = (value === null || value === undefined) || choices.some(function (choice) { return choice.value === value; });
    if (!isListed && !(column.choices || []).length) return [];
    if (column.isNullable) choices.push({ value: NULL_CHOICE, label: "NULL" });
    return choices;
};

// SELECTBOX: A list of the values of the column over the cell, open at once: a value chosen is kept, Escape or a click
// out of it leaves the cell as it was. (The field goes with the list: it is a cell, not a form.)
TableTab.openChoiceField = function (view, place, rowIndex, columnIndex, choices) {
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const editor = { kind: "choice", rowIndex: rowIndex, columnIndex: columnIndex, lineBreak: "", chosen: undefined };
    editor.field = createIn(page, function () {
        return SelectBox({
            left: place.left,
            top: place.top,
            width: place.width,
            height: place.height,
            styleName: STYLE_NAME,
            // WHY a ground: the field lies over the cells
            style: { field: { color: COLORS.ground } },
            options: choices,
            value: (value === null) ? NULL_CHOICE : value,
            ariaLabel: view.info.columns[columnIndex].name,
            onChange: function (self) { editor.chosen = self.value; },
            // WHY after: a choice closes the list first, then says onChange
            onClose: function () { view.box.after(0, function () { TableTab.finishChoice(view, editor); }); },
        });
    });
    view.editor = editor;
    editor.field.open();
};

// The foreign key of one column a cell is in (its value points at a row of another table), or null
TableTab.findLinkOfColumn = function (view, columnIndex) {
    const name = view.info.columns[columnIndex].name;
    const keys = view.info.foreignKeys || [];
    return keys.find(function (key) { return key.columns.length == 1 && key.columns[0] == name; }) || null;
};

// SELECTBOX: the rows a foreign key can point at, found by the server while a person types (onSearch): the value of
// their key in a pill, and a column that names them (name, title...) beside it. A row chosen is kept, as in the list of
// an ENUM.
TableTab.openLinkField = function (view, place, rowIndex, columnIndex, link) {
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const editor = { kind: "choice", rowIndex: rowIndex, columnIndex: columnIndex, lineBreak: "", chosen: undefined };
    // rows, text: the rows found and their text; valueLabel: the name of the row of the cell when it is not one of them
    editor.search = { link: link, labelColumn: "", count: 0, timer: null, rows: [], text: "", valueLabel: "", isValueAsked: false, pillWidth: LINK_PILL.height };
    editor.field = createIn(page, function () {
        return SelectBox({
            left: place.left,
            top: place.top,
            width: place.width,
            height: place.height,
            styleName: STYLE_NAME,
            style: { field: { color: COLORS.ground } },
            options: TableTab.makeLinkOptions(view, editor),
            value: TableTab.makeChoice(value, TableTab.isTextCell(view, rowIndex, columnIndex)),
            panelMinWidth: LINK_PILL.listWidth,
            createItemView: function (option) { TableTab.createLinkedView(option, editor.search.pillWidth); },
            createValueView: function (option) { TableTab.createLinkedView(option, LINK_PILL.height); },
            searchPlaceholder: "Search " + link.referencedTable + "...",
            emptyText: "No rows",
            ariaLabel: view.info.columns[columnIndex].name,
            onSearch: function (self, text) { TableTab.waitAndSearchRows(view, editor, text); },
            onChange: function (self) { editor.chosen = self.value; },
            onClose: function () { view.box.after(0, function () { TableTab.finishChoice(view, editor); }); },
        });
    });
    view.editor = editor;
    editor.field.open();
};

// WHY a wait: a person types a few letters in a row; the server is asked once, after them (the first list at once)
TableTab.waitAndSearchRows = function (view, editor, text) {
    const wait = editor.search.count ? LINK_SEARCH_WAIT_MS : 0;
    editor.search.timer = waitAndRun(editor.search.timer, function () { TableTab.searchLinkedRows(view, editor, text); }, wait);
};

// The first rows of the other table that hold the text (in their key, or in the column that names them)
TableTab.searchLinkedRows = async function (view, editor, text) {
    const search = editor.search;
    const count = ++search.count;
    const handle = App.open.handle;
    const keyColumn = search.link.referencedColumns[0];
    const isKeyAlone = !search.labelColumn;
    const columns = isKeyAlone ? [keyColumn] : [keyColumn, search.labelColumn];
    let page = null;
    try {
        const filter = await Backend.searchFilter(handle, columns, text);
        page = await TableTab.askLinkedPage(handle, search, filter, LINK_LIST_LIMIT);
    } catch (error) {
        setStatus(String(error), "warn", EDIT_WARNING_MS);
        return;
    }
    // (the list closed while the server answered)
    if (view.editor !== editor) return;
    // WHY of an older search too: it is known then before the answer of the newer one comes
    if (!search.labelColumn) search.labelColumn = TableTab.findLabelColumn(page.info, keyColumn);
    if (count != search.count) return;
    // WHY again: a text written before the first list came was looked for in the keys alone, not in the names
    if (isKeyAlone && search.labelColumn && text.trim()) {
        TableTab.searchLinkedRows(view, editor, text);
        return;
    }
    const column = view.info.columns[editor.columnIndex];
    const rows = TableTab.readLinkedRows(page, keyColumn, search.labelColumn);
    const referenced = page.info.columns.find(function (item) { return item.name == keyColumn; });
    search.rows = TableTab.keepReachedRows(rows, search.link, column.typeName, referenced.typeName);
    search.text = text;
    editor.field.setOptions(TableTab.makeLinkOptions(view, editor));
    TableTab.readValueLabel(view, editor, handle);
};

// search: { link, labelColumn }; cancelKey: the key cancel_query stops it by ("": none)
TableTab.askLinkedPage = function (handle, search, filter, limit, cancelKey = "") {
    return Backend.tablePage(handle, {
        database: search.link.referencedDatabase,
        table: search.link.referencedTable,
        filter: filter,
        orderBy: search.labelColumn,
        descending: false,
        offset: 0,
        limit: limit,
        knownTotal: null,
        cancelKey: cancelKey,
        skipCount: true,
    });
};

// The name of the row the cell points at, asked by its key once, when that row is not one of the first rows
TableTab.readValueLabel = async function (view, editor, handle) {
    const search = editor.search;
    const value = TableTab.getCellValue(view, editor.rowIndex, editor.columnIndex);
    const isText = TableTab.isTextCell(view, editor.rowIndex, editor.columnIndex);
    const isListed = search.rows.some(function (row) { return row.key === value && row.isText == isText; });
    if (search.isValueAsked || !search.labelColumn || typeof value != "string" || isListed) return;
    search.isValueAsked = true;
    const keyColumn = search.link.referencedColumns[0];
    const type = isText ? "TEXT" : view.info.columns[editor.columnIndex].typeName;
    let page = null;
    try {
        page = await TableTab.askLinkedPage(handle, search, await Backend.rowFilter(handle, [keyColumn], [value], [type]), 1);
    } catch (error) {
        console.error(error); // WHY no word: the list works without the name
        return;
    }
    const row = TableTab.readLinkedRows(page, keyColumn, search.labelColumn)[0];
    if (view.editor !== editor || !row) return;
    search.valueLabel = row.label;
    editor.field.setOptions(TableTab.makeLinkOptions(view, editor));
};

// The column that names a row: a text column with a name a person reads (name, title...), else the first text
// column; "" when there is none (the list shows the key alone)
TableTab.findLabelColumn = function (info, keyColumn) {
    const texts = info.columns.filter(function (column) { return column.kind == "text" && column.name != keyColumn; });
    const named = texts.find(function (column) { return LABEL_COLUMN_NAMES.includes(column.name.toLowerCase()); });
    const column = named || texts[0];
    return column ? column.name : "";
};

// [{ key, isText, label }] of the rows of a page (a key of bytes can not be chosen). isText: SQLite, the key is a text that
// reads as a number, and the page shows it as the number (TableTab.isTextCell)
TableTab.readLinkedRows = function (page, keyColumn, labelColumn) {
    const keyIndex = page.info.columns.findIndex(function (column) { return column.name == keyColumn; });
    const labelIndex = page.info.columns.findIndex(function (column) { return column.name == labelColumn; });
    const textRows = new Set((page.numberTexts || []).filter(function (cell) { return cell[1] == keyIndex; }).map(function (cell) { return cell[0]; }));
    return page.rows.map(function (row, rowIndex) {
        const label = (labelIndex == -1) ? "" : TableTab.shortenLabel(row[labelIndex]);
        return { key: row[keyIndex], isText: textRows.has(rowIndex), label: label };
    }).filter(function (row) {
        return typeof row.key == "string";
    });
};

// What a column of SQLite makes of a value, by its type ("INT" is looked for first): "whole" (a number), "real" (a number
// with a point), "text", or "none" (5 and '5' are kept apart)
TableTab.affinityOf = function (typeName) {
    if (/int/i.test(typeName)) return "whole";
    if (/char|clob|text/i.test(typeName)) return "text";
    if (/^\s*$|^any$|blob/i.test(typeName)) return "none";
    return /real|floa|doub/i.test(typeName) ? "real" : "whole";
};

TableTab.keepsBoth = function (typeName) {
    return TableTab.affinityOf(typeName) == "none";
};

// Is it a number the way the app shows one (value_of and real_text of core/src/sqlite.rs)? "05", "5.50" and "1e3" are
// texts. WHY a number of JavaScript here: it is only compared with the text, and never kept
TableTab.isShownNumber = function (text) {
    if (WHOLE_NUMBER.test(text)) return BigInt.asIntN(64, BigInt(text)) == BigInt(text);
    if (!READS_AS_NUMBER.test(text)) return false;
    const number = Number(text);
    if (!Number.isFinite(number)) return ENDLESS_NUMBER.test(text);
    const size = Math.abs(number);
    if (size >= REAL_E_FROM || (size > 0 && size < REAL_E_UNDER)) return text == number.toExponential().replace("e+", "e");
    const shown = Object.is(number, -0) ? "-0" : String(number);
    return text == (Number.isInteger(number) ? shown + ".0" : shown);
};

// The rows a column of one type can point at. WHY not all of them: a column of SQLite with a type makes 5 of a '5' or a
// '05' (or '5' of a 5), so the key of one row would be saved as the key of another one
TableTab.keepReachedRows = function (rows, link, typeName, referencedTypeName) {
    const own = TableTab.affinityOf(typeName);
    const referenced = TableTab.affinityOf(referencedTypeName);
    const comparesAlike = !link.comparesAsReferenced || own == referenced;
    return rows.filter(function (row) {
        const isRounded = own == "real" && WHOLE_NUMBER.test(row.key) && !Number.isSafeInteger(Number(row.key));
        if (isRounded) return false;
        if (comparesAlike) return true;
        if (referenced == "text") return TableTab.reachesText(row.key, own);
        return referenced != "none" || TableTab.reachesUntyped(row, own);
    });
};

// Is the key of a column without a type still itself in a column of the type?
TableTab.reachesUntyped = function (row, affinity) {
    const isNumber = !row.isText && TableTab.isShownNumber(row.key);
    return (affinity == "text") ? !isNumber : (isNumber || !READS_AS_NUMBER.test(row.key));
};

// Does a column of the type, which makes a number of the key, still find it in a column of texts? SQLite compares the
// text of the number there ('05' is 5, and then '5')
TableTab.reachesText = function (key, affinity) {
    const isShown = TableTab.isShownNumber(key);
    const staysText = (affinity == "none") ? !isShown : !READS_AS_NUMBER.test(key);
    if (staysText) return true;
    if (!isShown) return false;
    if (WHOLE_NUMBER.test(key)) return affinity != "real";
    const hasSameText = !key.includes("e") && key.replace(/\D/g, "").length <= REAL_TEXT_DIGITS;
    return hasSameText && (affinity != "whole" || !key.endsWith(".0"));
};

// A value of a cell as the value of an option (isText: as in readLinkedRows), and back: { value, isText }
TableTab.makeChoice = function (value, isText) {
    if (value === null) return NULL_CHOICE;
    return isText ? TEXT_CHOICE + value : value;
};

TableTab.readMadeChoice = function (choice) {
    if (choice === NULL_CHOICE) return { value: null, isText: false };
    const isText = choice.startsWith(TEXT_CHOICE);
    return { value: isText ? choice.slice(TEXT_CHOICE.length) : choice, isText: isText };
};

TableTab.shortenLabel = function (value) {
    const text = String(TableTab.toShownText(value)).split(/\s+/).join(" ");
    return (text.length <= LINK_LABEL_LENGTH) ? text : text.slice(0, LINK_LABEL_LENGTH - 1) + "…";
};

// The options of the list: the rows found, the value of the cell first when no text was searched (it may be past the
// first rows), NULL last when the column takes it
TableTab.makeLinkOptions = function (view, editor) {
    const search = editor.search;
    const value = TableTab.getCellValue(view, editor.rowIndex, editor.columnIndex);
    const options = search.rows.map(function (row) { return { value: TableTab.makeChoice(row.key, row.isText), label: row.key, description: row.label }; });
    const choice = TableTab.makeChoice(value, TableTab.isTextCell(view, editor.rowIndex, editor.columnIndex));
    const isValueListed = options.some(function (option) { return option.value === choice; });
    if (typeof value == "string" && !isValueListed && !search.text.trim()) options.unshift({ value: choice, label: value, description: search.valueLabel });
    search.pillWidth = TableTab.findPillWidth(options);
    if (view.info.columns[editor.columnIndex].isNullable) options.push({ value: NULL_CHOICE, label: "NULL" });
    return options;
};

// WHY one width for every key of the list: the names start at the same place
TableTab.findPillWidth = function (options) {
    const widths = options.map(function (option) { return Math.ceil(measureText(option.label, SIZE.small)) + 2 * LINK_PILL.paddingX; });
    return Math.min(LINK_PILL.maxWidth, Math.max(LINK_PILL.height, ...widths));
};

// A row of the other table: its key in a pill and its name (a row of the list, or the chosen one in the field)
TableTab.createLinkedView = function (option, pillWidth) {
    if (option.value == NULL_CHOICE) {
        Label({ text: "NULL", fontSize: SIZE.text, textColor: COLORS.faintText, italic: 1 });
        return;
    }
    const pill = Label({
        plainText: option.label,
        height: LINK_PILL.height,
        padding: [LINK_PILL.paddingX, 0],
        round: LINK_PILL.height / 2,
        color: COLORS.hover,
        fontSize: SIZE.small,
        textColor: COLORS.text,
        textAlign: "center",
        lineHeight: LINK_PILL.height + "px",
        ellipsis: 1,
        shrink: 0,
    });
    // WHY the whole width with no name: a key is all there is to choose by
    pill.css = { minWidth: pillWidth + "px", maxWidth: option.description ? LINK_PILL.maxWidth + "px" : "100%" };
    Label({ plainText: option.description, width: 1, grow: 1, fontSize: SIZE.text, textColor: COLORS.text, ellipsis: 1 });
};

TableTab.finishChoice = function (view, editor) {
    if (view.editor !== editor) return;
    const hadFocus = editor.field.elem.contains(document.activeElement) || document.activeElement == document.body;
    TableTab.finishEdit(view, 1);
    // WHY: the keys go on in the rows (as after Enter in a field)
    if (hadFocus) view.dataTable.elem.focus({ preventScroll: true });
};

// TEXTAREAFIELD: The field of a value of more lines, with nothing around it (no title, no count, no minimum, no limit:
// the text and the scroll bar of the minimal look), down from the cell (up when the window ends before it):
// { field, textElem }
TableTab.createAreaField = function (place, value) {
    const top = Math.max(0, Math.min(place.top, page.height - CELL_AREA.height));
    const field = createIn(page, function () {
        return TextAreaField({
            left: place.left,
            top: top,
            width: place.width,
            height: CELL_AREA.height,
            styleName: STYLE_NAME,
            titleText: "",
            titlePosition: "above",
            placeholder: "",
            required: 0,
            minCharCount: 0,
            showCount: 0,
            maxLength: 0,
            // WHY a ground: minimal is transparent (a field on its page), and this one lies over the cells
            backgroundColor: COLORS.ground,
            focusBackgroundColor: COLORS.ground,
            value: value,
        });
    });
    // WHY: a value of a table is data, not prose: no lines under its words
    field.textareaElem.spellcheck = false;
    return { field: field, textElem: field.textareaElem };
};

// The line break of a value: "" (one line), "\n" or "\r\n"; null when they are mixed (or a "\r" alone): a field
// would make them all "\n"
TableTab.findLineBreak = function (value) {
    if (typeof value != "string" || !/[\r\n]/.test(value)) return "";
    const withoutCrLf = value.split("\r\n").join("");
    if (!/[\r\n]/.test(withoutCrLf)) return "\r\n";
    if (!value.includes("\r")) return "\n";
    return null;
};

// isKept: 1 keeps the text as a change of the cell (when its column takes it: else the status says why), 0 leaves the
// cell as it was
TableTab.finishEdit = function (view, isKept) {
    const editor = view.editor;
    if (!editor) return;
    view.editor = null;
    const read = TableTab.readEditor(view, editor);
    (editor.parts || []).forEach(function (part) { part.remove(); });
    editor.field.remove();
    if (!isKept || read.isSame) return;
    if (read.reason) {
        setStatus("Not kept: " + read.reason, "warn", EDIT_WARNING_MS);
        return;
    }
    TableTab.setCell(view, editor.rowIndex, editor.columnIndex, read.value, read.isText);
};

// The text of a field as the value of its cell: { isSame, value, isText, reason } (isText: as setCell takes it; reason: why
// the column does not take it)
TableTab.readEditor = function (view, editor) {
    if (editor.kind == "choice") return TableTab.readChoice(view, editor);
    // WHY: a <textarea> gives its lines with "\n" only; a value of "\r\n" keeps its own (opened and closed: no change)
    const typed = editor.textElem.value;
    const text = editor.lineBreak ? typed.split("\n").join(editor.lineBreak) : typed;
    const old = TableTab.getCellValue(view, editor.rowIndex, editor.columnIndex);
    // WHY before readTypedValue: opened and closed is no change, also when the spaces around a date or a number would
    // go (an old SQLite file keeps " 2026-12-11 ", and a Save of its row would write it without them)
    if (text === old) return { isSame: true, value: old, reason: "" };
    // WHY: an empty field over a NULL (or a value a new row takes) keeps it (NULL is set with the menu)
    if ((old === null || old === undefined) && text == "") return { isSame: true, value: old, reason: "" };
    return Object.assign({ isSame: false }, TableTab.readTypedValue(view, editor.columnIndex, text));
};

TableTab.readChoice = function (view, editor) {
    const old = TableTab.getCellValue(view, editor.rowIndex, editor.columnIndex);
    const isOldText = TableTab.isTextCell(view, editor.rowIndex, editor.columnIndex);
    if (editor.chosen === undefined) return { isSame: true, value: old, isText: isOldText, reason: "" };
    const chosen = TableTab.readMadeChoice(editor.chosen);
    return { isSame: chosen.value === old && chosen.isText == isOldText, value: chosen.value, isText: chosen.isText, reason: "" };
};

// A text written or pasted into a cell as its value: { value, reason }. The spaces around a number or a date go; an
// empty one is NULL (a text column keeps an empty text)
TableTab.readTypedValue = function (view, columnIndex, text) {
    const column = view.info.columns[columnIndex];
    const clean = CellValues.cleanText(column, text);
    const isTyped = (column.kind == "number" || column.kind == "date");
    if (clean == "" && isTyped) {
        return { value: null, reason: column.isNullable ? "" : NEEDS_VALUE_TEXT };
    }
    if (clean == "") return { value: "", reason: "" };
    return { value: clean, reason: CellValues.check(column, clean, TableTab.connectionKind()) };
};

// The changes of a row -> the names of its cells whose new value is a copied text that reads as a number (setCell);
// WHY a WeakMap: they go with the changes, wherever these are cleared
TableTab.keptTexts = new WeakMap();

// true: the value of the cell now is a text that reads as a number, in a column of SQLite without a type ('5' beside 5)
TableTab.isTextCell = function (view, rowIndex, columnIndex) {
    const edits = view.changes.get(rowIndex);
    const name = view.info.columns[columnIndex].name;
    if (edits && edits.has(name)) return Boolean(TableTab.keptTexts.get(edits)?.has(name));
    return view.textCells.has(rowIndex + ":" + columnIndex);
};

// A new value of a cell (null: NULL). The value the server sent takes the change away. isText: a copy of a value of
// one cell: true, a text that reads as a number stays a text ('5'); false, a number (undefined: a text written here,
// read as its column reads it)
TableTab.setCell = function (view, rowIndex, columnIndex, value, isText) {
    if (TableTab.refuseWhileBusy(view)) return;
    TableUndo.asStep(view, function () { TableTab.writeCell(view, rowIndex, columnIndex, value, isText); });
};

TableTab.writeCell = function (view, rowIndex, columnIndex, value, isText) {
    TableUndo.rememberRow(view, rowIndex);
    const name = view.info.columns[columnIndex].name;
    const original = view.rows[rowIndex][columnIndex];
    const wasText = view.textCells.has(rowIndex + ":" + columnIndex);
    const isTextNow = (isText === undefined) ? (wasText && value === original) : Boolean(isText);
    const edits = view.changes.get(rowIndex) || new Map();
    // WHY the kind too: the number 5 pasted over the text '5' shows the same, and is a change
    if (value === original && isTextNow == wasText) edits.delete(name);
    else edits.set(name, value);
    TableTab.keepText(edits, name, edits.has(name) && isTextNow);
    if (edits.size) view.changes.set(rowIndex, edits);
    else view.changes.delete(rowIndex);
    view.dataTable.updateRow(TableTab.makeShownRow(view, rowIndex));
    TableTab.paintCells(view);
    TableTab.paintFooter(view);
};

TableTab.keepText = function (edits, name, isKept) {
    const names = TableTab.keptTexts.get(edits) || new Set();
    if (isKept) names.add(name);
    else names.delete(name);
    TableTab.keptTexts.set(edits, names);
};

// The changes and their steps (table-undo.js) go: the rows are read again, or were just read
TableTab.forgetChanges = function (view) {
    view.changes.clear();
    view.added.clear();
    view.deleted.clear();
    view.isInDoubt = false;
    view.isWritten = false;
    TableUndo.clear(view);
};

// The button Discard: one step, so ⌘Z brings the changes back
TableTab.discardChanges = async function (view) {
    if (view.isInDoubt) {
        // (only the table knows what is written: its rows are read again)
        if (await TableTab.confirmLetGo(view)) await TableTab.forgetChangesAndLoad(view);
        return;
    }
    if (TableTab.refuseWhileBusy(view)) return;
    // WHY kept: the text of an open field is a change too, and the undo of Discard must bring it back
    TableTab.finishEdit(view, 1);
    if (!view.hasChanges()) return;
    TableUndo.asStep(view, function () { TableTab.dropChanges(view); });
    setStatus("Discarded: " + UNDO_KEY_NAME + " brings the changes back", "", EDIT_WARNING_MS);
};

TableTab.dropChanges = function (view) {
    const rowIndexes = Array.from(view.changes.keys()).concat(Array.from(view.deleted));
    rowIndexes.concat(Array.from(view.added)).forEach(function (rowIndex) { TableUndo.rememberRow(view, rowIndex); });
    view.added.forEach(function (rowIndex) { view.dataTable.removeRow(rowIndex); });
    view.changes.clear();
    view.added.clear();
    view.deleted.clear();
    view.rows.length = view.serverRowCount;
    rowIndexes.forEach(function (rowIndex) {
        if (rowIndex < view.serverRowCount) view.dataTable.updateRow(TableTab.makeShownRow(view, rowIndex));
    });
    TableTab.paintCells(view);
    TableTab.paintFooter(view);
};

// *** NEW ROWS AND DELETED ROWS

// A new row at the end of the page; the first cell that needs a value is opened for writing
TableTab.addRow = function (view) {
    if (!view.info || !view.info.canEdit || TableTab.refuseWhileBusy(view)) return;
    TableTab.finishEdit(view, 1);
    const rowIndex = view.rows.length;
    view.rows.push(view.info.columns.map(function () { return undefined; }));
    TableUndo.asStep(view, function () {
        TableUndo.rememberRow(view, rowIndex);
        view.added.add(rowIndex);
    });
    view.dataTable.addRow(TableTab.makeShownRow(view, rowIndex));
    const columnIndex = TableTab.findFirstCellToWrite(view);
    view.dataTable.selectCell(rowIndex, view.info.columns[columnIndex].name, 1);
    TableTab.paintCells(view);
    TableTab.paintFooter(view);
    // WHY a frame: the row is placed (and scrolled to) before the field is put over its cell; the page may have
    // changed in that frame (Save, another page), so the row must still be the new one
    requestAnimationFrame(function () {
        if (view.added.has(rowIndex)) TableTab.startEdit(view, rowIndex, columnIndex);
    });
    return rowIndex;
};

// The first column with no value of its own (NOT NULL, no default, not given by the server), else the first that is
// not given by the server
TableTab.findFirstCellToWrite = function (view) {
    const columns = view.info.columns;
    const isWritable = function (column) { return !column.isAuto && column.kind != "binary"; };
    const needed = columns.findIndex(function (column) {
        return isWritable(column) && !column.isNullable && column.defaultValue === null;
    });
    if (needed != -1) return needed;
    return Math.max(0, columns.findIndex(isWritable));
};

// A row is deleted at Save, or kept again; a new row goes at once
TableTab.toggleDelete = function (view, rowIndex) {
    if (!view.info || !view.info.canEdit || TableTab.refuseWhileBusy(view)) return;
    TableTab.finishEdit(view, 1);
    TableUndo.asStep(view, function () { TableTab.markRow(view, rowIndex); });
};

TableTab.markRow = function (view, rowIndex) {
    TableUndo.rememberRow(view, rowIndex);
    // WHY the changed cells of a row marked deleted stay: Keep brings them back (Save leaves them out meanwhile)
    if (view.added.has(rowIndex)) {
        view.changes.delete(rowIndex);
        view.added.delete(rowIndex);
        view.dataTable.removeRow(rowIndex);
    } else if (view.deleted.has(rowIndex)) {
        view.deleted.delete(rowIndex);
        view.dataTable.updateRow(TableTab.makeShownRow(view, rowIndex));
    } else {
        view.deleted.add(rowIndex);
        view.dataTable.updateRow(TableTab.makeShownRow(view, rowIndex));
    }
    TableTab.paintCells(view);
    TableTab.paintFooter(view);
};

// The keys of the grid: Delete (or Backspace on a Mac) deletes the selected rows or keeps them again, Enter and F2
// write the selected cell. (The arrows, Tab, ⌘A, ⌘C and the menu key: DataTable.)
TableTab.onTableKey = function (view, event) {
    if (view.editor) return;
    const rowIndex = view.dataTable.getSelectedId();
    if (rowIndex === null) return;
    const isDeleteKey = (event.key == "Delete") || (IS_MAC && event.key == "Backspace");
    if (isDeleteKey) {
        event.preventDefault();
        TableTab.toggleDeleteRows(view, view.dataTable.getSelectedIds());
        return;
    }
    // WHY the table itself: Enter on the title of a column sorts by it
    if (event.target != view.dataTable.elem) return;
    if (event.key != "Enter" && event.key != "F2") return;
    event.preventDefault();
    // WHY scrollToRow: the row may be scrolled out of the view (by the wheel), and only the rows in it are made; the
    //     selected rows stay
    view.dataTable.scrollToRow(rowIndex);
    TableTab.startEdit(view, rowIndex, TableTab.findSelectedColumn(view));
};

// The column of the selected cell (the first one a person writes when none is selected)
TableTab.findSelectedColumn = function (view) {
    const selected = view.dataTable.selectedColumn;
    const index = selected ? view.info.columns.findIndex(function (column) { return column.name == selected.key; }) : -1;
    return (index == -1) ? TableTab.findOwnColumn(view) : index;
};

// The first column a person writes: not given by the server (an auto id) and not bytes; else the first
TableTab.findOwnColumn = function (view) {
    const own = view.info.columns.findIndex(function (column) { return !column.isAuto && column.kind != "binary"; });
    return Math.max(0, own);
};

// The selected rows are deleted at Save, or kept again when all of them are marked already; a new row goes at once
TableTab.toggleDeleteRows = function (view, rowIndexes) {
    if (!view.info || !view.info.canEdit || !rowIndexes.length || TableTab.refuseWhileBusy(view)) return;
    TableTab.finishEdit(view, 1);
    const isAllDeleted = rowIndexes.every(function (rowIndex) { return view.added.has(rowIndex) || view.deleted.has(rowIndex); });
    TableUndo.asStep(view, function () {
        rowIndexes.forEach(function (rowIndex) {
            const isMarked = view.deleted.has(rowIndex);
            if (view.added.has(rowIndex) || isMarked == isAllDeleted) TableTab.toggleDelete(view, rowIndex);
        });
    });
};

// The rows of a right click: the selected ones when the row is one of them, else the row alone (it is selected)
TableTab.findMenuRows = function (view, rowIndex) {
    const selected = view.dataTable.getSelectedIds();
    return selected.includes(rowIndex) ? selected : [rowIndex];
};

// The last value of one cell copied: { text (what the clipboard got), value (a text, null or bytes), mayBeOld (something
// else may have gone to the clipboard since) }, or null
TableTab.copied = null;

// Another window had the focus, or a text of the page was copied: the clipboard may hold another thing now
TableTab.doubtCopied = function () {
    if (TableTab.copied) TableTab.copied.mayBeOld = true;
};

TableTab.sayCopied = function () {
    setStatus("Copied", "success", 2000);
};

// *** SAVE

// What Save writes: the changed cells of the rows (each found by its key as the server sent it, with the values the
// cells had then: a cell another session changed since is not written over), the new rows, the deleted rows (with
// their values too: SQLite compares them when it finds a row by its rowid, which VACUUM may give to another row)
TableTab.makeEdits = function (view) {
    const keyIndexes = view.info.key.map(function (name) {
        return view.info.columns.findIndex(function (column) { return column.name == name; });
    });
    const keyOf = function (rowIndex) {
        return keyIndexes.map(function (columnIndex) { return view.rows[rowIndex][columnIndex]; });
    };
    // A file chosen for a cell goes as its token (the app keeps its bytes)
    const valuesOf = function (rowIndex) {
        const edits = view.changes.get(rowIndex) || new Map();
        return Array.from(edits, function (edit) {
            const value = edit[1];
            if (value !== null && typeof value == "object") return { column: edit[0], value: null, file: value.file };
            if (TableTab.keptTexts.get(edits)?.has(edit[0])) return { column: edit[0], value: value, isText: true };
            return { column: edit[0], value: value };
        });
    };
    // Every cell as the grid read it: Rust picks the ones it compares. Bytes by their size and first bytes, all the
    // page has of them
    const readValuesOf = function (rowIndex) {
        return view.info.columns.map(function (column, columnIndex) {
            const value = view.rows[rowIndex][columnIndex];
            if (value !== null && typeof value == "object") {
                return { column: column.name, value: null, bytesStart: { binary: value.binary, hex: value.hex } };
            }
            return { column: column.name, value: value };
        });
    };
    // WHY the names: the values of a key of two columns would be read in another order when the key changed meanwhile
    const edits = { keyColumns: view.info.key, updates: [], inserts: [], deletes: [], deletedOld: [] };
    view.changes.forEach(function (cells, rowIndex) {
        if (view.added.has(rowIndex) || view.deleted.has(rowIndex)) return;
        edits.updates.push({ key: keyOf(rowIndex), values: valuesOf(rowIndex), old: readValuesOf(rowIndex) });
    });
    view.deleted.forEach(function (rowIndex) {
        edits.deletes.push(keyOf(rowIndex));
        edits.deletedOld.push(readValuesOf(rowIndex));
    });
    view.added.forEach(function (rowIndex) { edits.inserts.push(valuesOf(rowIndex)); });
    return edits;
};

TableTab.saveChanges = async function (view) {
    // WHY: a second ⌘S while a Save waits (for its questions or for the server) would send the same changes again, a
    // new row twice; the Save button is off then, the key is not
    if (view.isSaving) return;
    // WHY: while the rows are read again the changes were let go, or the Save before wrote them
    if (view.waitedLoad) return TableTab.sayBusy(view);
    if (!TableTab.canCloseField(view)) return;
    TableTab.finishEdit(view, 1);
    if (!view.hasChanges()) return;
    view.isSaving = true;
    try {
        await TableTab.writeChanges(view);
    } finally {
        view.isSaving = false;
    }
};

// false: the open field holds a text its column does not take. WHY Save stops: the text would go, and "Saved" would
// stand over the word that says it
TableTab.canCloseField = function (view) {
    if (!view.editor || TableTab.canKeepEdit(view, view.editor)) return true;
    view.editor.textElem.focus({ preventScroll: true });
    return false;
};

// Show SQL: the statements a Save would run, with their values written in (written by Rust: save_sql), to be read or
// copied before they run; its Save button saves
TableTab.showSaveSql = async function (view) {
    if (!TableTab.canCloseField(view)) return;
    TableTab.finishEdit(view, 1);
    if (!view.hasChanges()) return;
    const handle = App.open.handle;
    const edits = TableTab.makeEdits(view);
    let sql = "";
    try {
        sql = await Backend.saveSql(handle, view.database, view.table, edits);
    } catch (error) {
        showError(error);
        return;
    }
    if (!isOpenHandle(handle) || view.isClosed || TableTab.isBusy(view)) return;
    // WHY: its Save button writes the changes there are now, so the text must be theirs
    if (JSON.stringify(TableTab.makeEdits(view)) != JSON.stringify(edits)) return TableTab.showSaveSql(view);
    ValueDialog.open({
        titleText: "What Save runs on " + view.table,
        value: sql,
        language: "sql",
        actionText: "Save",
        onAction: function () { TableTab.saveChanges(view); },
    });
};

TableTab.writeChanges = async function (view) {
    const handle = App.open.handle;
    const edits = TableTab.makeEdits(view);
    const isOneByOne = !view.info.isTransactional;
    // (nothing is changed on the page since the Save whose answer was lost: refuseWhileBusy)
    edits.isAgain = view.isInDoubt;
    if (!(await TableTab.confirmLinkedChanges(view, edits))) return;
    if (isOneByOne && !(await TableTab.confirmOneByOne(view, edits))) return;
    view.btnSave.setWaiting(1);
    try {
        const count = await Backend.saveChanges(handle, view.database, view.table, edits);
        setStatus("Saved: " + count + (count == 1 ? " row" : " rows") + " of " + view.table, "success", 4000);
        await TableTab.forgetChangesAndLoad(view);
    } catch (error) {
        const text = String(error);
        const isPartWritten = text.startsWith(SAVE_PART_WRITTEN);
        view.isInDoubt = text.startsWith(SAVE_IN_DOUBT);
        showError(text.replace(SAVE_IN_DOUBT, "").replace(SAVE_PART_WRITTEN, ""));
        // WHY: the changes before the failed one are written: the rows must show what is there now. (When none is, the
        // changes stay, to be put right and saved again.)
        if (isPartWritten) await TableTab.forgetChangesAndLoad(view);
    } finally {
        view.btnSave.setWaiting(0);
    }
};

// After a Save or an import: the rows are counted again. WHY the changes stay until the rows come: the grid shows them,
// and without them a copied cell would give its old value
TableTab.forgetChangesAndLoad = async function (view) {
    if (view.isClosed) return;
    view.knownTotal = null;
    view.isInDoubt = false;
    view.isWritten = true;
    TableTab.paintFooter(view);
    await TableTab.loadPage(view);
};

// The rows are in the table as they were saved, and the page could not read them (an error, Stop). WHY they go from the
// grid: the page knows them with the values and the keys from before the Save, so the next change would look for a row
// that is another one now
TableTab.dropWrittenRows = function (view, why) {
    TableTab.forgetChanges(view);
    view.rows = [];
    view.rowsNumber++;
    view.serverRowCount = 0;
    view.textCells = new Set();
    view.dataTable.setRows([]);
    view.menu.close();
    TableTab.paintFooter(view);
    TableTab.showError(view, "The rows were not read again after the Save: Refresh (F5) shows what is in the table." + (why ? "\n" + why : ""));
};

// WHY: the server deletes or changes the rows of other tables that point at a deleted row or at a changed key (ON
// DELETE CASCADE...), and the table shows none of them
TableTab.confirmLinkedChanges = function (view, edits) {
    const effects = TableTab.findLinkedChanges(view, edits);
    if (effects.length == 0) return Promise.resolve(true);
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Change the rows of other tables too?",
        messageText: effects.join(" ") + " The rows that point at those may change in the same way.",
        confirmText: "Save",
        danger: 1,
    });
};

// The sentences of what a Save does to the rows that point at its rows: [] when it changes none
TableTab.findLinkedChanges = function (view, edits) {
    const changedColumns = new Set();
    edits.updates.forEach(function (update) {
        update.values.forEach(function (edit) { changedColumns.add(edit.column); });
    });
    const effects = [];
    (view.info.referencedBy || []).forEach(function (key) {
        const isKeyChanged = key.referencedColumns.some(function (name) { return changedColumns.has(name); });
        if (edits.deletes.length && LINKED_CHANGE_TEXTS[key.onDelete]) effects.push(TableTab.describeLinkedChange(key, "delete"));
        if (isKeyChanged && LINKED_CHANGE_TEXTS[key.onUpdate]) effects.push(TableTab.describeLinkedChange(key, "update"));
    });
    return effects;
};

// Ex: "The rows of orders that point at the deleted rows are deleted too (ON DELETE CASCADE)."
TableTab.describeLinkedChange = function (key, action) {
    const rule = (action == "delete") ? key.onDelete : key.onUpdate;
    const rows = (action == "delete") ? "the deleted rows" : "the changed keys";
    let change = LINKED_CHANGE_TEXTS[rule][action];
    if (change.endsWith(" in")) change += " " + key.columns.join(", ");
    return "The rows of " + key.table + " that point at " + rows + " " + change + " (ON " + action.toUpperCase() + " " + rule + ").";
};

// WHY: a MyISAM table (and the like) can not take changes back, so a Save of more than one is not all or nothing
TableTab.confirmOneByOne = function (view, edits) {
    const count = edits.updates.length + edits.inserts.length + edits.deletes.length;
    if (count < 2) return Promise.resolve(true);
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Save " + count + " changes one by one?",
        messageText: "The table is " + view.info.engine + ": it can not take changes back. If one of them fails, the ones before it stay written and the rows are loaded again.",
        confirmText: "Save",
    });
};

// *** EXPORT

// Every row of the condition, in the order of the table (all the pages, not only this one); the server writes them as
// they are saved: the unsaved changes are not in the file
TableTab.exportRows = function (view, format) {
    const handle = App.open.handle;
    const request = TableTab.makeRequest(view);
    exportToFile(view.table, format, function (path) {
        return Backend.exportTable(handle, request, format, path);
    });
};

// Open as SQL: the SELECT of the rows shown (the condition applied, the order, the page), written by Rust, in a new
// SQL tab, to be changed there (a JOIN, other columns)
TableTab.openAsSql = async function (view) {
    const handle = App.open.handle;
    let sql = "";
    try {
        sql = await Backend.pageSql(handle, TableTab.makeRequest(view));
    } catch (error) {
        showError(error);
        return;
    }
    if (!isOpenHandle(handle)) return;
    const tab = openQueryTab(view.database);
    if (!tab) return;
    tab.view.editor.setValue(sql);
    tab.view.editor.focusEditor();
};

// *** THE MENU OF A CELL (the right click)

TableTab.createCellMenu = function (view) {
    const menu = ContextMenu({
        styleName: STYLE_NAME,
        items: [],
        onClick: function (self, item) { TableTab.onMenuClick(view, item.key); },
    });
    view.box.own(menu);
    return menu;
};

// The items of the menu of a cell (what it can do with this cell and its row)
TableTab.makeMenuItems = function (view, rowIndex, columnIndex) {
    const canEdit = !TableTab.whyNotEditable(view, rowIndex, columnIndex);
    const canWriteRow = !TableTab.whyRowNotEditable(view, rowIndex);
    const canEditRows = Boolean(view.info.canEdit);
    const column = view.info.columns[columnIndex];
    const value = TableTab.getCellValue(view, rowIndex, columnIndex);
    const rows = TableTab.findMenuRows(view, rowIndex);
    const rowsText = (rows.length == 1) ? "the row" : "the " + formatCount(rows.length) + " rows";
    const isDeleted = rows.every(function (index) { return view.deleted.has(index) || view.added.has(index); });
    view.menuLinks = TableTab.findRowLinks(view, rowIndex);
    const items = [
        { key: "edit", text: "Edit", enabled: canEdit },
        { key: "openValue", text: canEdit ? "Open the value…" : "Show the whole value…" },
        { key: "null", text: "Set to NULL", enabled: canWriteRow && column.isNullable && value !== null },
        { key: "revert", text: "Undo the change", enabled: TableTab.isChanged(view, rowIndex, columnIndex) },
        "-",
    ];
    if (column.kind == "binary") {
        items.push({ key: "loadFile", text: "Load from a file…", enabled: canWriteRow && CellValues.takesFile(column) });
        items.push({ key: "saveFile", text: "Save to a file…", enabled: Boolean(TableTab.findCellRequest(view, rowIndex, columnIndex)) });
        items.push("-");
    }
    items.push(
        { key: "copy", text: "Copy the value" },
        { key: "paste", text: TableTab.describePaste(), enabled: canEdit && TableTab.copied != null },
        { key: "copyRows", text: "Copy " + rowsText },
        { key: "copyRowsWithNames", text: "Copy " + rowsText + " with the column names" },
        "-",
        { key: "filterByValue", text: "Filter by this value", enabled: TableTab.canFilterByValue(view, rowIndex, columnIndex) }
    );
    // (what the window offers for the kind of the column: filter-dialog.js)
    const isSaved = (rowIndex < view.serverRowCount);
    if (ASKS_OF_KIND[column.kind].includes("between")) items.push({ key: "filterBetween", text: "Filter between…", enabled: isSaved && view.rows[rowIndex][columnIndex] !== null });
    if (ASKS_OF_KIND[column.kind].includes("inList")) items.push({ key: "filterByList", text: "Filter by a list…", enabled: isSaved });
    if (view.menuLinks.length) items.push("-");
    view.menuLinks.forEach(function (link, index) {
        items.push({ key: "link" + index, text: link.text, enabled: link.canOpen });
    });
    items.push("-");
    items.push({ key: "addRow", text: "Add a row", enabled: canEditRows });
    items.push({ key: "deleteRow", text: (isDeleted ? "Keep " : "Delete ") + rowsText, enabled: canEditRows });
    return items;
};

// The rows a row of the page links to (its foreign keys), then the rows of other tables that point at it. The saved
// values of the row: a new row has no links yet.
TableTab.findRowLinks = function (view, rowIndex) {
    if (rowIndex >= view.serverRowCount) return [];
    const valueOf = function (name) {
        const columnIndex = view.info.columns.findIndex(function (column) { return column.name == name; });
        return (columnIndex == -1) ? null : view.rows[rowIndex][columnIndex];
    };
    const typeOf = function (name) { return TableTab.findLinkType(view, rowIndex, name); };
    const links = [];
    (view.info.foreignKeys || []).forEach(function (key) {
        const link = TableTab.makeLink(key.referencedDatabase, key.referencedTable, key.referencedColumns, key.columns.map(valueOf));
        link.types = key.columns.map(typeOf);
        links.push(link);
    });
    (view.info.referencedBy || []).forEach(function (key) {
        const link = TableTab.makeLink(key.database, key.table, key.columns, key.referencedColumns.map(valueOf));
        link.types = key.referencedColumns.map(typeOf);
        link.key = key;
        links.push(link);
    });
    return links;
};

// The type of the saved value of a cell: the one of its column, and "TEXT" for a text in a column of SQLite without a type
// ('5' beside 5)
TableTab.findLinkType = function (view, rowIndex, name) {
    const columnIndex = view.info.columns.findIndex(function (column) { return column.name == name; });
    if (columnIndex == -1) return "";
    return view.textCells.has(rowIndex + ":" + columnIndex) ? "TEXT" : view.info.columns[columnIndex].typeName;
};

// A link: the table, its columns and the values they must have (a NULL value points at no row). key: the foreign key
// that points at this row (Rust compares the values as the key does)
TableTab.makeLink = function (database, table, columns, values) {
    const pairs = columns.map(function (name, index) {
        return name + " = " + TableTab.shortenValue(values[index]);
    });
    return {
        database: database,
        table: table,
        columns: columns,
        values: values,
        types: [],
        key: null,
        canOpen: !values.includes(null),
        text: "Open " + table + " where " + pairs.join(" and "),
    };
};

TableTab.shortenValue = function (value) {
    const text = String(TableTab.toShownText(value));
    if (text.length <= LINK_VALUE_LENGTH) return text;
    return text.slice(0, LINK_VALUE_LENGTH - 1) + "…";
};

// The linked rows in a tab of their own, found by the condition Rust writes from the values
TableTab.openLink = async function (link) {
    const handle = App.open.handle;
    let filter = "";
    try {
        filter = await Backend.rowFilter(handle, link.columns, link.values, link.types, link.key);
    } catch (error) {
        showError(error);
        return;
    }
    if (isOpenHandle(handle)) openLinkedRows(link.database, link.table, filter);
};

// x, y: the point of the screen the menu opens at
TableTab.openCellMenu = function (view, rowIndex, columnIndex, x, y) {
    view.menuCell = { rowIndex: rowIndex, columnIndex: columnIndex };
    view.menu.setItems(TableTab.makeMenuItems(view, rowIndex, columnIndex));
    view.menu.openAt(x, y);
};

TableTab.onMenuClick = function (view, key) {
    const cell = view.menuCell;
    if (!cell) return;
    if (key == "edit") TableTab.startEdit(view, cell.rowIndex, cell.columnIndex);
    if (key == "openValue") TableTab.openValue(view, cell.rowIndex, cell.columnIndex);
    if (key == "null") TableTab.setCell(view, cell.rowIndex, cell.columnIndex, null);
    if (key == "loadFile") TableTab.loadFile(view, cell.rowIndex, cell.columnIndex);
    if (key == "saveFile") TableTab.saveFile(view, cell.rowIndex, cell.columnIndex);
    if (key == "revert") TableTab.setCell(view, cell.rowIndex, cell.columnIndex, view.rows[cell.rowIndex][cell.columnIndex]);
    if (key == "copy") TableTab.copyValue(view, cell);
    if (key == "paste" && TableTab.copied) TableTab.pasteInto(view, cell.rowIndex, cell.columnIndex, { value: TableTab.copied.value, isText: TableTab.copied.isText });
    if (key == "copyRows" || key == "copyRowsWithNames") TableTab.copyRows(view, cell.rowIndex, (key == "copyRowsWithNames") ? 1 : 0);
    if (key == "addRow") TableTab.addRow(view);
    if (key == "deleteRow") TableTab.toggleDeleteRows(view, TableTab.findMenuRows(view, cell.rowIndex));
    if (key == "filterByValue") TableTab.filterByValue(view, cell);
    const column = view.info.columns[cell.columnIndex];
    if (key == "filterBetween") FilterDialog.open(view, FilterDialog.makeRange(column, view.rows[cell.rowIndex][cell.columnIndex]));
    if (key == "filterByList") FilterDialog.open(view, FilterDialog.makeList(column, view.rows[cell.rowIndex][cell.columnIndex]));
    if (key.startsWith("link")) TableTab.openLink(view.menuLinks[Number(key.slice(4))]);
};

// A saved value of the server: not a new row, not bytes cut by the page (their rows can not be found from them)
TableTab.canFilterByValue = function (view, rowIndex, columnIndex) {
    if (rowIndex >= view.serverRowCount) return false;
    const value = view.rows[rowIndex][columnIndex];
    if (value === null || typeof value != "object") return true;
    return value.hex.length == value.binary * 2;
};

// The rows whose column has the value the server sent for this cell, in the condition of the rows shown
TableTab.filterByValue = async function (view, cell) {
    const handle = App.open.handle;
    const column = view.info.columns[cell.columnIndex];
    const value = view.rows[cell.rowIndex][cell.columnIndex];
    let filter = "";
    try {
        filter = await Backend.valueFilter(handle, view.filter, column.name, column.baseType || column.typeName, value);
    } catch (error) {
        showError(error);
        return;
    }
    if (!isOpenHandle(handle)) return;
    if (filter == view.filter) {
        setStatus("The rows are already filtered by this value.", "info", BUSY_NOTE_MS);
        return;
    }
    view.txtWhere.value = filter;
    TableTab.applyFilter(view, filter);
};

TableTab.copyValue = function (view, cell) {
    const value = TableTab.getCellValue(view, cell.rowIndex, cell.columnIndex);
    const text = (typeof value == "object" && value !== null) ? "0x" + value.hex : TableTab.getShownText(view, cell.rowIndex, cell.columnIndex);
    const isText = TableTab.isTextCell(view, cell.rowIndex, cell.columnIndex);
    navigator.clipboard.writeText(text).then(function () {
        TableTab.copied = { text: text, value: (value === undefined) ? null : value, isText: isText };
        TableTab.sayCopied();
    }, function (error) {
        showError(error);
    });
};

// The text of one cell went to the clipboard (Cmd / Ctrl + C on a grid): its value is kept for Paste; rows are not.
// copied: { ids, column }, the cell of the press (WHY not the selected one: an arrow pressed at once selected another
// one before the clipboard answered). grid: { columns, textAt, valueAt, isTextAt }, its cells by (rowIndex,
// columnIndex); isTextAt: setCell's isText
TableTab.rememberCopy = function (text, copied, grid) {
    const rowIndex = copied.ids[0];
    const columnIndex = grid.columns.indexOf(copied.column);
    // WHY the text too: the rows may have been read again before the clipboard answered, and the cell is another one
    const isKept = (columnIndex != -1 && grid.textAt(rowIndex, columnIndex) === text);
    TableTab.copied = null;
    if (isKept) {
        const value = grid.valueAt(rowIndex, columnIndex);
        TableTab.copied = { text: text, value: (value === undefined) ? null : value, isText: grid.isTextAt(rowIndex, columnIndex) };
    }
    TableTab.sayCopied();
};

// *** PASTE: the value of one cell Ozden DB copied (the menu, or Cmd / Ctrl + V while the clipboard still holds its
// text: a NULL stays NULL, asked when the text may be from somewhere else), or a text of the clipboard; checked by the
// column it goes into, as a text written in it

// "Paste "Ankara"", "Paste NULL"; "Paste" when no value of one cell was copied
TableTab.describePaste = function () {
    if (!TableTab.copied) return "Paste";
    if (TableTab.copied.value === null) return "Paste NULL";
    return "Paste \"" + TableTab.shortenValue(TableTab.copied.value) + "\"";
};

// The rows of this tab are in focus, with no field over a cell
TableTab.takesPaste = function (view) {
    return Boolean(view.dataTable) && !view.editor && document.activeElement == view.dataTable.elem;
};

TableTab.onPasteEvent = function (view, event) {
    if (!TableTab.takesPaste(view) || !event.clipboardData) return;
    event.preventDefault();
    const rowIndex = view.dataTable.getSelectedId();
    if (rowIndex === null) return;
    const text = event.clipboardData.getData("text/plain");
    const columnIndex = TableTab.findSelectedColumn(view);
    const copied = TableTab.copied;
    if (!copied || copied.text != text) return TableTab.pasteInto(view, rowIndex, columnIndex, { text: text });
    if (TableTab.mayBeTheWordNull(view, rowIndex, columnIndex)) return TableTab.askWhichNull(view, rowIndex, columnIndex);
    TableTab.pasteInto(view, rowIndex, columnIndex, { value: copied.value, isText: copied.isText });
};

// A NULL cell copies the text "NULL", and another app may have copied that word since: true where both could be written
TableTab.mayBeTheWordNull = function (view, rowIndex, columnIndex) {
    const copied = TableTab.copied;
    if (copied.value !== null || !copied.mayBeOld) return false;
    if (!view.info.columns[columnIndex].isNullable || TableTab.whyNotEditable(view, rowIndex, columnIndex)) return false;
    const read = TableTab.readPasted(view, columnIndex, { text: copied.text });
    return !read.reason && read.value !== null;
};

TableTab.askWhichNull = function (view, rowIndex, columnIndex) {
    const rowsNumber = view.rowsNumber;
    const paste = function (pasted) {
        // WHY: the rows may have been read again while the question was open
        if (view.rowsNumber == rowsNumber) TableTab.pasteInto(view, rowIndex, columnIndex, pasted);
    };
    Dialog({
        styleName: STYLE_NAME,
        titleText: "Paste NULL or the word?",
        messageText: "The clipboard holds the text NULL. It may be the empty cell you copied here, or the word NULL copied somewhere else.",
        buttons: [
            { key: "cancel", text: "Cancel", type: "secondary" },
            { key: "word", text: "The word \"NULL\"", type: "secondary", onClick: function () { paste({ text: TableTab.copied.text }); } },
            { key: "null", text: "NULL (no value)", type: "primary", onClick: function () { paste({ value: null }); } },
        ],
    });
};

// pasted: { value, isText } (a value of a cell: a text, null or bytes; isText: setCell's) or { text } (the clipboard:
// read as a text written)
TableTab.pasteInto = function (view, rowIndex, columnIndex, pasted) {
    if (!view.rows[rowIndex] || TableTab.refuseWhileBusy(view)) return;
    const reason = TableTab.whyNotEditable(view, rowIndex, columnIndex);
    const read = reason ? { reason: reason } : TableTab.readPasted(view, columnIndex, pasted);
    if (read.reason) {
        setStatus("Not pasted: " + read.reason, "warn", EDIT_WARNING_MS);
        return;
    }
    TableTab.setCell(view, rowIndex, columnIndex, read.value, pasted.isText);
};

// { value, reason }: what a paste writes into a column, or why it does not
TableTab.readPasted = function (view, columnIndex, pasted) {
    const column = view.info.columns[columnIndex];
    const isTyped = (column.kind == "number" || column.kind == "date");
    if ("text" in pasted) {
        // WHY: a tab is a line of a spreadsheet or rows of a grid, not one value
        if (pasted.text.includes("\t")) return { reason: "The clipboard holds more than one value (a tab between them): a paste writes one cell." };
        // WHY: "NULL" is what a NULL cell copies, and a number or a date can not be that text
        if (isTyped && pasted.text.trim().toUpperCase() == "NULL") return TableTab.readPasted(view, columnIndex, { value: null });
        return TableTab.readPastedText(view, columnIndex, pasted.text);
    }
    const value = pasted.value;
    if (value === null) return column.isNullable ? { value: null } : { reason: "The column takes no NULL." };
    if (typeof value == "object") return { reason: "Bytes are not written into a cell by a paste." };
    return TableTab.readPastedText(view, columnIndex, value);
};

TableTab.readPastedText = function (view, columnIndex, text) {
    const column = view.info.columns[columnIndex];
    if (column.kind == "json") {
        const fault = ValueDialog.findJsonFault(text);
        return fault ? { reason: fault } : { value: text };
    }
    // WHY: a value of more lines keeps its line breaks, but they must be of one kind (whyNotEditable)
    if (TableTab.findLineBreak(text) === null) return { reason: "A value with mixed line breaks is written in an SQL tab." };
    return TableTab.readTypedValue(view, columnIndex, text);
};

// The rows of the menu as TSV (a spreadsheet takes them), with the column names in the first line or not
TableTab.copyRows = function (view, rowIndex, withNames) {
    if (!view.dataTable.getSelectedIds().includes(rowIndex)) view.dataTable.select(rowIndex, 1);
    view.dataTable.copySelection(withNames).catch(showError);
};
