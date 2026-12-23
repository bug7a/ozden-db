/* Bismillah */

/*

app.js - Ozden DB v0.4

THE WINDOW OF THE APP: a small editor of MySQL, PostgreSQL and SQLite databases, in the minimal theme of OzdenUI: light or
dark (as the system is when the app starts, or as Settings says), or one of the dark themes with meaningful colors,
Night blue, Warm brown, Forest green and Deep teal. The draft of its look: _designs/ozden-db.htm of the OzdenUI repository.
- The tool bar: the connection (a list of the saved ones), a new one, its settings, refresh, a new query; Run. Another
  connection closes the open one only when it has opened itself; one that does not open stays selected, with its error.
- The side: a filter and the tree of the databases and their tables (the tables are asked when a database opens).
- The main part: the tabs of the open tables (table-tab.js) and of the queries (query-tab.js).
- The status bar: the connection at the left, the numbers of the shown tab at the right.
The page never calls Rust itself: backend.js does (docs/api.md). The dialogs of a connection: connection-dialog.js.

KEYS: ⌘↵ (Ctrl+Enter) runs the query, ⌘S (Ctrl+S) saves the changed cells, ⌘Z / ⇧⌘Z (Ctrl+Z / Ctrl+Y) takes them back
step by step / does them again, ⌘T (Ctrl+T) a new query, F5 (⌘R) refresh, ⌘, (Ctrl+,) Settings, ⌘+ / ⌘− / ⌘0 the size of
the text.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

// *** THE LOOK (the tokens of _designs/minimal-theme.htm; the app's own at the end)

// The choices of Settings (settings-dialog.js) when the app started. Rust gives them before the scripts of the page
// (preferences.rs), so the theme is known before anything is drawn; a browser has none.
// openConnection: the connection that was open when the app was closed (not a choice: Rust keeps it, see below)
const PREFERENCES_AT_START = Object.assign({ theme: "system", zoom: 1, openConnection: "" }, window.OZDEN_DB_PREFERENCES);

// The themes of Settings ("system" is light or dark). The last four are dark, on a colored ground, with a color where
// it says something (_designs/ozden-db.htm of OzdenUI).
const THEME_NAMES = ["light", "dark", "nightBlue", "warmBrown", "forestGreen", "deepTeal"];

// ?dark / ?light / ?nightBlue... (a name of THEME_NAMES): a page in a browser can be drawn in another theme
const chooseTheme = function () {
    const params = new URLSearchParams(location.search);
    const asked = THEME_NAMES.find(function (name) { return params.has(name); });
    if (asked) return asked;
    if (THEME_NAMES.includes(PREFERENCES_AT_START.theme)) return PREFERENCES_AT_START.theme;
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
};

const PLATFORM = navigator.platform || "";
const IS_MAC = PLATFORM.startsWith("Mac");
const IS_WINDOWS = PLATFORM.startsWith("Win");
const THEME = chooseTheme();
const IS_DARK = (THEME != "light");

const LIGHT_COLORS = {
    ground: "#FFFFFF",
    text: Black(0.85),
    softText: Black(0.55),
    faintText: Black(0.54),
    line: Black(0.2),
    edge: Black(0.45),
    ink: "#1F1F1F",
    hover: Black(0.05),
    danger: "#C24A36",
    ok: "#2E9E74",
    icon: "#737373", // softText on the ground, as one color (an icon file can not take an alpha of the page)
    changed: "rgba(241, 199, 74, 0.28)", // a cell changed and not saved yet
    changedDot: "#E0A800",
    added: "rgba(46, 158, 116, 0.14)", // a new row, not saved yet
    deleted: "rgba(194, 74, 54, 0.12)", // a row to delete at Save
    keyword: "#8A2F8E", // the keywords of the code (CodeEditor minimal)
};
const DARK_COLORS = {
    ground: "#1A1A19",
    text: White(0.88),
    softText: White(0.55),
    faintText: White(0.48),
    line: White(0.18),
    edge: White(0.42),
    ink: "#EDEDEB",
    hover: White(0.07),
    danger: "#FF9F93",
    ok: "#7FE3B5",
    icon: "#989897",
    changed: "rgba(241, 199, 74, 0.2)",
    changedDot: "#F1C74A",
    added: "rgba(127, 227, 181, 0.12)",
    deleted: "rgba(255, 159, 147, 0.13)",
    keyword: "#D7A2E8",
};

// The colored themes: the colors of the dark one on another ground, the side a tone darker, an accent (the selected row
// and tab, the main button, a field while typing) and the colors of meaning. Every text and color reads on their
// grounds (4.5:1 at least). The title bar of macOS takes its own color from Rust (preferences.rs).
// WHY a theme moves some colors: a color says one thing. What was near its accent takes another color, in the grid
// (meaning), in the code (code: the kinds of CodeEditor) and in the states (colors).
const MEANING_COLORS = {
    number: "#F0B56A", // a number in the grid (the color of a number in the code)
    date: "#6FC6CD", // a date or a time (the color of a function in the code)
    json: "#F2A2C8", // a JSON value
    key: "#E5C07B", // the key of the primary key in the head of the grid
    database: "#C3A6FF", // a database (a schema of PostgreSQL) in the tree
};
const WARM_BLUE = "#8AB4F8";
const SKY_BLUE = "#8FC0F5";
const COLORED_THEMES = {
    nightBlue: { packageName: "minimalNightBlue", ground: "#161B27", sideGround: "#121722", accent: "#7AB8FF" },
    // The accent is the hue of cadetblue, lighter: a date had it, so a date is blue
    warmBrown: {
        packageName: "minimalWarmBrown", ground: "#201B15", sideGround: "#1A1611", accent: "#7FBFC2", ring: "#7FBFC2",
        meaning: { date: WARM_BLUE },
        code: { builtin: WARM_BLUE },
    },
    // The accent is gold: a number is blue and a change orange, not two more yellows
    forestGreen: {
        packageName: "minimalForestGreen", ground: "#14211A", sideGround: "#101B15", accent: "#E3C15A", ring: "#E3C15A",
        meaning: { number: SKY_BLUE },
        code: { number: SKY_BLUE },
        // WHY stronger than in the other themes: a thin red or orange over green turns gray, as a row under the mouse
        colors: { changed: "rgba(245, 150, 60, 0.26)", changedDot: "#F5A25D", deleted: "rgba(255, 110, 95, 0.24)" },
    },
    // The accent is yellow: a number is blue and a change orange, as on the forest green
    deepTeal: {
        packageName: "minimalDeepTeal", ground: "#0D2A35", sideGround: "#09202A", accent: "#D9B656", ring: "#D9B656",
        meaning: { number: SKY_BLUE },
        code: { number: SKY_BLUE },
        // WHY its own fills: over teal a thin orange or red turns gray, and the green of the others is the teal itself. Not
        // stronger than these: a NULL and a "required" are read on them
        colors: {
            changed: "rgba(255, 140, 50, 0.24)",
            changedDot: "#F79A52",
            added: "rgba(127, 227, 140, 0.12)",
            deleted: "rgba(255, 80, 70, 0.3)",
        },
    },
};

const makeColoredTheme = function (colored) {
    return Object.assign({}, DARK_COLORS, {
        ground: colored.ground,
        sideGround: colored.sideGround,
        ink: colored.accent,
        meaning: Object.assign({}, MEANING_COLORS, colored.meaning),
    }, colored.colors);
};

// The packages of the components in the colors of the theme: { light: "", dark: their name }
const addColoredLook = function (colored) {
    return MinimalAccent.addPackages(colored.packageName, {
        dark: { accent: colored.accent, ground: colored.ground, focus: colored.ring, code: colored.code },
    });
};

const COLORED = COLORED_THEMES[THEME] || null;
// WHY here: the packages of MinimalAccent are made from the components loaded before this file (components.min.js)
const COLORED_LOOK = COLORED ? addColoredLook(COLORED) : null;
const STYLE_NAME = COLORED_LOOK ? COLORED_LOOK.dark : (IS_DARK ? "minimalDark" : "minimal");
const INK_TONE = COLORED_LOOK ? COLORED_LOOK.dark : (IS_DARK ? "inkDark" : "ink");
const COLORS = COLORED ? makeColoredTheme(COLORED) : (IS_DARK ? DARK_COLORS : LIGHT_COLORS);

// The color that says what a thing is (a number, a date, JSON, the key, a database): the colored themes only; the
// others draw it in otherColor
const getMeaningColor = function (kind, otherColor) {
    if (!COLORS.meaning || !COLORS.meaning[kind]) return otherColor;
    return COLORS.meaning[kind];
};

// "#E5C07B" -> "#1A3F84" (a color as the filter invert(1) gives it back)
const invertColor = function (color) {
    const value = parseInt(color.slice(1), 16);
    return "#" + (0xFFFFFF - value).toString(16).padStart(6, "0").toUpperCase();
};

const SIZE = { control: 28, text: 13, small: 12, line: 1, dot: 7, iconSize: 14 };
const LINE = SIZE.line + "px solid " + COLORS.line;
const CODE_FONT = 'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace';
const TOOL_BAR = { height: 40, padding: [8, 0], gap: 4, connectionWidth: 230, separatorHeight: 16 };
// The list of the connections: wider than its field, so an address is read. addressWidth: the room of the address in a row
const CONNECTION_LIST = { width: 380, rowGap: 8, addressWidth: 328, lockGap: 6 };
const SIDE = { width: 230, minWidth: 160, padding: 8, gap: 6 };
// openedTables: the databases after so many tables found stay closed. drawStep: ms between two draws while the filter
// reads. maxErrors: it stops reading after so many databases that can not be read (a connection that is gone)
const TREE_FILTER = { openedTables: 500, drawStep: 250, maxErrors: 3 };
const MAIN_MIN_WIDTH = 420;
const STATUS_HEIGHT = 24;
const EMPTY = { width: 380, height: 210, gap: 10, iconSize: 28, textWidth: 320, errorWidth: 480 };
const MOD_KEY_NAME = IS_MAC ? "⌘" : "Ctrl+";
const UNDO_KEY_NAME = MOD_KEY_NAME + "Z";

// *** THE ICONS (24 x 24 lines). A button takes them dark: the dark package of SmartButton turns them white.

const ICON_PATHS = {
    database: '<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5"/><path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>',
    table: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M9 10v10"/>',
    view: '<rect x="3" y="4" width="18" height="16" rx="2" stroke-dasharray="3 2.4"/><path d="M3 10h18"/>',
    query: '<path d="m8 8-4 4 4 4M16 8l4 4-4 4"/>',
    refresh: '<path d="M21 12a9 9 0 1 1-9-9c2.5 0 4.9 1 6.7 2.7L21 8"/><path d="M21 3v5h-5"/>',
    play: '<path d="M7 5v14l11-7z"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="1.5"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    enter: '<path d="M20 5v6a3 3 0 0 1-3 3H5"/><path d="m9 10-4 4 4 4"/>',
    cross: '<path d="M6 6l12 12M18 6 6 18"/>',
    save: '<path d="M5 4h11l4 4v11a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/>',
    edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="m13.5 6.5 4 4"/>',
    trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
    key: '<circle cx="8" cy="15" r="4"/><path d="m10.8 12.2 8.2-8.2M17 6l3 3M15 8l2 2"/>',
    lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
    undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
    check: '<path d="m5 12 5 5 9-10"/>',
    filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
    chevronDown: '<path d="m6 9 6 6 6-6"/>',
    chevronLeft: '<path d="m15 6-6 6 6 6"/>',
    chevronRight: '<path d="m9 6 6 6-6 6"/>',
    chevronsLeft: '<path d="m11 17-5-5 5-5"/><path d="m18 17-5-5 5-5"/>',
    chevronsRight: '<path d="m6 17 5-5-5-5"/><path d="m13 17 5-5-5-5"/>',
    alert: '<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5.5M12 16.5v.01"/>',
    done: '<circle cx="12" cy="12" r="9"/><path d="m8 12 3 3 5-6"/>',
    dot: '<circle cx="12" cy="12" r="5" fill="CURRENT" stroke="none"/>',
    download: '<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>',
    upload: '<path d="M12 20V9M7 14l5-5 5 5M5 4h14"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.5v.01"/>',
    external: '<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    history: '<path d="M3.5 12a8.5 8.5 0 1 0 2.5-6L3.5 8.5"/><path d="M3.5 3.5v5h5"/><path d="M12 7.5V12l3 2"/>',
    settings: '<path d="M4 7h8M16 7h4M4 17h4M12 17h8"/><circle cx="14" cy="7" r="2"/><circle cx="10" cy="17" r="2"/>',
    calendar: '<rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>',
};
const BUTTON_ICON_COLOR = "#1F1F1F";

const lineIcon = function (name, color = BUTTON_ICON_COLOR, strokeWidth = 2) {
    const paths = ICON_PATHS[name].split("CURRENT").join(color);
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="' + color + '" stroke-width="' + strokeWidth + '" stroke-linecap="round" stroke-linejoin="round">' + paths + "<\/svg>";
    return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
};

// *** THE STATE OF THE APP

const App = {
    preferences: Object.assign({}, PREFERENCES_AT_START), // the choices of Settings now (the theme waits for the next start)
    connections: [], // the saved connections (Backend.listConnections)
    open: null, // the open connection: { connection, handle, serverVersion }
    openNumber: 0, // the newest openConnection: an older one that comes late is dropped
    opening: null, // the connection openConnection waits for: { id, number } (its openNumber)
    notOpened: null, // the chosen connection that did not open: { id, error, isCanceled } (isCanceled: the person closed its question)
    passwords: new Map(), // id -> a password given in this run (never written anywhere)
    sshSecrets: new Map(), // id -> an SSH password or key passphrase given in this run (never written anywhere)
    statusError: "", // the error that stays in the status bar ("": none)
    databases: [], // the names under the connection
    tablesOf: new Map(), // database -> its tables and views ([{ name, kind }]), once they were read (it was opened, or the filter looked into it)
    filterReadOf: null, // the handle whose tables are read for the filter now (readTablesForFilter)
    expanded: new Set(), // the databases that are open in the tree
    tabs: [], // { key, kind: "table" | "query", title, view, isLink (the rows of a link of a foreign key) }
    activeTab: null,
    queryCount: 0,
    tabCount: 0,
    tabsTimer: null, // the waiting write of the open tabs (rememberTabs)
    hasTabsToWrite: false, // a change of the tabs is not written yet
    textsNotKept: [], // the SQL tabs whose text the last write left out: { title, reason } (TEXT_NOT_KEPT_REASONS)
    tabsNotRead: "", // why the saved tabs of the open connection could not be read: no list is written over them
    isRestoringTabs: false, // the tabs of the connection come back: they are not written while they are made
    isClosingTabs: false, // the connection closes: its tabs were written before they close
    tabsRead: Promise.resolve(), // the read of the tabs of the open connection (restoreTabs): its close waits for it
    openedFiles: Promise.resolve(), // the files opened from the system, one after the other (startConnections)
};

// *** START

const start = function () {

    page.color = COLORS.ground;
    // WHY on the root: the scroll bars and the fields of the browser (a date, the autofill) follow the theme
    document.documentElement.style.colorScheme = IS_DARK ? "dark" : "light";

    // GROUP: The window
    VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "left top", gap: 0 });

        createToolBar();

        App.split = Splitter({ width: "100%", height: "auto", grow: 1, firstSize: SIDE.width, minFirst: SIDE.minWidth, minSecond: MAIN_MIN_WIDTH, styleName: STYLE_NAME });
        App.split.css = { minHeight: "0px" };
        createIn(App.split.first, createSide);
        createIn(App.split.second, createMain);

        // WHY never setBusy(): its ring turns without end (TABLE_LOAD_COUNT_STEP says why that stops Tauri on a slow Mac)
        App.statusBar = StatusBar({ height: STATUS_HEIGHT, shrink: 0, styleName: STYLE_NAME, messageText: "Not connected", items: [{ key: "numbers", text: "" }] });

    endGroup();

    // WHY the capture phase: ⌘↵ must not reach CodeEditor first (it would write a new line)
    window.addEventListener("keydown", onShortcutKey, true);
    // WHY the capture phase for a copy: a grid that answers it notes its new value after this
    window.addEventListener("blur", TableTab.doubtCopied);
    document.addEventListener("copy", TableTab.doubtCopied, true);
    document.addEventListener("cut", TableTab.doubtCopied, true);
    Backend.onWindowClose(onWindowClose);
    paintConnectionState();
    fillConnectionList();
    startConnections();

};

// *** THE TOOL BAR

const createToolBar = function () {

    // GROUP: Tool bar
    const bar = HGroup({ width: "100%", height: TOOL_BAR.height, align: "left center", gap: TOOL_BAR.gap, padding: TOOL_BAR.padding, shrink: 0, clipContent: 0 });
    bar.css = { borderBottom: LINE };

        App.selConnection = SelectBox({
            width: TOOL_BAR.connectionWidth,
            styleName: STYLE_NAME,
            placeholder: "No connection",
            searchable: 0,
            options: [],
            ariaLabel: "Connection",
            panelMinWidth: CONNECTION_LIST.width,
            style: { fieldOption: { iconSize: SIZE.iconSize, gap: CONNECTION_LIST.lockGap } },
            createItemView: createConnectionRow,
            onChange: function (self) {
                CutTextHint.hide();
                onConnectionChosen(self.value);
            },
        });
        App.selConnection.onHoverChange(onConnectionHover);
        App.selConnection.on("mousedown", CutTextHint.hide);
        App.btnNewConnection = createIconButton("plus", "New connection", function () { ConnectionDialog.open(null); });
        App.btnEditConnection = createIconButton("edit", "Edit the connection", editChosenConnection);

        // BOX: Separator
        const separator = Box({ width: SIZE.line, height: TOOL_BAR.separatorHeight, color: COLORS.line });
        separator.css = { margin: "0 6px" };

        App.btnRefresh = createIconButton("refresh", "Refresh (F5)", refreshAll);
        App.btnNewQuery = createQuietButton("New query", "query", function () { openQueryTab(); });
        App.btnHistory = createQuietButton("History", "history", openHistoryMenu);
        App.historyMenu = ContextMenu({ styleName: STYLE_NAME, items: [], maxWidth: HISTORY.menuWidth, onClick: function (self, item) { onHistoryChosen(item); } });

        // BOX: The room that pushes Run to the right
        Box({ width: 1, height: 1, color: "transparent", grow: 1 });

        App.btnRun = SmartButton({ styleName: STYLE_NAME, tone: INK_TONE, labelText: "Run  " + MOD_KEY_NAME + "↵", iconFile: lineIcon("play"), onClick: runActiveQuery });
        App.btnStop = SmartButton({ styleName: STYLE_NAME, labelText: "Stop", iconFile: lineIcon("stop"), visible: 0, onClick: stopActiveQuery });
        App.btnSettings = createIconButton("settings", "Settings (" + MOD_KEY_NAME + ",)", function () { SettingsDialog.open(); });
        App.btnAbout = createIconButton("info", "About Ozden DB", function () { AboutDialog.open(); });

    endGroup();

    return bar;

};

// A button of only an icon, with its name in a bubble
const createIconButton = function (iconName, name, onClick) {
    const button = SmartButton({ styleName: STYLE_NAME, labelText: "", iconFile: lineIcon(iconName), ariaLabel: name, onClick: onClick });
    button.tooltip = Tooltip({ target: button, hintText: name, hintPosition: "bottom", styleName: STYLE_NAME });
    return button;
};

// A button with no line around it (the line comes under the mouse)
const createQuietButton = function (text, iconName, onClick) {
    return SmartButton({
        styleName: STYLE_NAME,
        labelText: text,
        iconFile: iconName ? lineIcon(iconName) : "",
        style: { box: { borderColor: "transparent" } },
        onClick: onClick,
    });
};

// LABEL: A button that is only its text, underlined, in a line of small texts
const createTextLink = function (text, onClick) {
    const link = Label({ plainText: text, fontSize: SIZE.small, textColor: COLORS.text, shrink: 0, role: "button", tabIndex: 0 });
    link.css = { textDecoration: "underline", textUnderlineOffset: "3px" };
    link.clickable = 1;
    link.cursor = "pointer";
    link.on("click", onClick);
    link.on("keydown", function (self, event) {
        if (event.key != "Enter" && event.key != " ") return;
        event.preventDefault();
        onClick();
    });
    return link;
};

// GROUP: The check mark of a row of a list (the row takes the click). box.setOn(isOn)
const CHECK_MARK = { size: 14, round: 3, tickSize: 10, stroke: 3 };

const createCheckMark = function (isOn) {
    const box = HGroup({ width: CHECK_MARK.size, height: CHECK_MARK.size, align: "center center", round: CHECK_MARK.round, border: SIZE.line, shrink: 0 });
        const tick = Icon({ width: CHECK_MARK.tickSize, height: CHECK_MARK.tickSize });
        tick.load(lineIcon("check", COLORS.ground, CHECK_MARK.stroke));
    endGroup();
    box.setOn = function (isOn) {
        box.color = isOn ? COLORS.ink : "transparent";
        box.borderColor = isOn ? COLORS.ink : COLORS.edge;
        tick.visible = isOn ? 1 : 0;
    };
    box.setOn(isOn);
    return box;
};

// *** A TEXT CUT WITH "…" (the chosen connection, a long name in the tree): its whole text in a bubble while the mouse
// is on it, only when it is cut. WHY not a text that slides (ScrollingText): a bubble is read at once and without
// motion, and it has room for the address of the connection; a text that moves draws the eye in a tool used for hours
const CutTextHint = { bubble: null };

CutTextHint.isCut = function (elem) {
    return Boolean(elem) && elem.scrollWidth > elem.clientWidth;
};

// target: a basic.js object, or { elem: element } (the bubble is placed at it)
CutTextHint.show = function (target, text, side) {
    CutTextHint.hide();
    CutTextHint.bubble = Tooltip.show(target, text, Tooltip.looks[STYLE_NAME], side);
};

CutTextHint.hide = function () {
    if (CutTextHint.bubble) CutTextHint.bubble.remove();
    CutTextHint.bubble = null;
};

// *** THE LIST OF THE CONNECTIONS: a row is the name and the kind, the address under them

const createConnectionRow = function (option, row) {

    const dot = Icon({ width: SIZE.iconSize, height: SIZE.iconSize, shrink: 0 });
    dot.load(option.iconFile || option.dotFile);

    // GROUP: The name and the kind, the address under them
    VGroup({ width: 1, grow: 1, height: "auto", align: "left top", gap: 0 });

        // GROUP: The name and the kind in a row
        HGroup({ width: "100%", height: "auto", align: "left center", gap: CONNECTION_LIST.rowGap });
            Label({ plainText: option.label, width: 1, grow: 1, fontSize: SIZE.text, textColor: COLORS.text, ellipsis: 1 });
            Label({ plainText: option.kindName, fontSize: SIZE.small, textColor: COLORS.faintText, shrink: 0 });
        endGroup();

        // GROUP: The address (a cut one slides while the mouse is on its row)
        const addressBox = HGroup({ width: "100%", height: "auto", align: "left center", gap: 0 });
            const shownAddress = shortenAddress(option);
            const lblAddress = Label({ plainText: shownAddress, width: "100%", fontSize: SIZE.small, textColor: COLORS.softText, ellipsis: 1 });
        endGroup();

    endGroup();

    const isCut = (shownAddress != option.description) || measureText(shownAddress, SIZE.small) > CONNECTION_LIST.addressWidth;
    if (!isCut) return;
    row.onHoverChange(function (self, isOver) { slideAddress(addressBox, lblAddress, option.description, isOver); });

};

// The whole address in the place of the cut one, from its start to its end and back
const slideAddress = function (addressBox, lblAddress, address, isSliding) {
    if (addressBox.slidingText) addressBox.slidingText.remove();
    addressBox.slidingText = null;
    lblAddress.visible = isSliding ? 0 : 1;
    if (!isSliding) return;
    createIn(addressBox, function () {
        addressBox.slidingText = ScrollingText({ width: "100%", labelText: address, style: { label: { fontSize: SIZE.small, textColor: COLORS.softText } } });
    });
};

// WHY the start of a path is cut, not its end: the end names the file (…/databases/shop.sqlite)
const shortenAddress = function (option) {
    if (!option.isFile || measureText(option.description, SIZE.small) <= CONNECTION_LIST.addressWidth) return option.description;
    const parts = option.description.split(/(?=[\\/])/); // "/Users", "/me", "/shop.sqlite"
    while (parts.length > 1) {
        parts.shift();
        const shortText = "…" + parts.join("");
        if (measureText(shortText, SIZE.small) <= CONNECTION_LIST.addressWidth) return shortText;
    }
    return "…" + parts[0];
};

// px of a text on one line
const measureText = function (text, fontSize) {
    const context = measureText.context || document.createElement("canvas").getContext("2d");
    measureText.context = context;
    context.font = fontSize + "px opensans";
    return context.measureText(text).width;
};

// The chosen connection: its name and its address, when its name is cut in the box (not while its list is open)
const onConnectionHover = function (select, isOver) {
    const connection = App.connections.find(function (item) { return item.id == select.value; });
    if (!isOver || !connection || select.isOpen() || !CutTextHint.isCut(select.fieldText.elem)) {
        CutTextHint.hide();
        return;
    }
    CutTextHint.show(select, connection.name + " · " + describeConnection(connection), "bottom");
};

// A row of the tree whose name (or its note) is cut; node: null when the mouse leaves the rows
const onTreeHover = function (tree, node) {
    const row = node ? tree.getRowElem(node.key) : null;
    const textElem = row ? row.querySelector("[data-part=text]") : null;
    const noteElem = (row && node.description) ? row.lastElementChild : null;
    if (!textElem || !(CutTextHint.isCut(textElem) || CutTextHint.isCut(noteElem))) {
        CutTextHint.hide();
        return;
    }
    const text = node.description ? node.text + " · " + node.description : node.text;
    // WHY right: a bubble under the row would cover the next one
    CutTextHint.show({ elem: textElem }, text, "right");
};

// *** EXPORT: the rows of a table or of a query into a file

const EXPORT_FORMATS = [
    { key: "csv", text: "CSV…" },
    { key: "sql", text: "SQL INSERT statements…" },
];
// Only a table: its CREATE TABLE first (a view or a result of a query has no table of its own to make)
const TABLE_EXPORT_FORMATS = EXPORT_FORMATS.concat([{ key: "sqlWithStructure", text: "SQL with CREATE TABLE…" }]);
const EXPORT_DONE_MS = 6000;

// A quiet "Export" button and the menu of its formats (button.menu); onFormat(format) runs the export ("csv", "sql" or
// "sqlWithStructure"); getFormats(): the formats when the menu opens (EXPORT_FORMATS by default)
const createExportButton = function (owner, onFormat, getFormats) {
    const menu = ContextMenu({ styleName: STYLE_NAME, items: EXPORT_FORMATS, onClick: function (self, item) { onFormat(item.key); } });
    owner.own(menu);
    const button = createQuietButton("Export", "download", function () {
        if (getFormats) menu.setItems(getFormats());
        menu.openBelow(button);
    });
    button.menu = menu;
    return button;
};

// The save dialog of the system, then writeFile(path) (a command of Backend); the status bar says how it went
const exportToFile = async function (fileName, format, writeFile) {
    const extension = (format == "csv") ? "csv" : "sql";
    const path = await Backend.chooseSaveFile(fileName + "." + extension, format);
    if (!path) return;
    const shownName = path.split(/[\\/]/).pop();
    setStatus("Exporting to " + shownName + "...", "info");
    try {
        const exported = await writeFile(path);
        const count = exported.rows;
        setStatus("Exported " + formatCount(count) + (count == 1 ? " row" : " rows") + " to " + shownName, "success", EXPORT_DONE_MS);
        if (exported.retyped && exported.retyped.length) sayRetyped(exported.retyped);
    } catch (error) {
        showError(error);
    }
};

// WHY a dialog: the file was written and looks whole; the loss shows only when it is imported
const sayRetyped = function (columns) {
    const names = columns.map(function (name) { return "\"" + name + "\""; }).join(", ");
    const isOne = (columns.length == 1);
    Dialog.alert({
        styleName: STYLE_NAME,
        titleText: "The CSV file keeps no types",
        messageText: "SQLite keeps the type of each value, a CSV file only its text. An import of this file would give values of "
            + (isOne ? "the column " : "the columns ") + names + " another type (the text '5' becomes the number 5, bytes become a text). To keep them, export as SQL.",
    });
};

// *** THE QUERY HISTORY: the queries of the open connection, the newest first (history.json, next to connections.json)

const HISTORY = { shownCount: 25, textLength: 80, menuWidth: 560 };
const TIME_UNITS = [
    { ms: 86400000, name: "d" },
    { ms: 3600000, name: "h" },
    { ms: 60000, name: "min" },
];

const openHistoryMenu = async function () {
    if (!App.open) return;
    const connectionId = App.open.connection.id;
    let items;
    try {
        items = await Backend.listHistory(connectionId);
    } catch (error) {
        showError(error);
        return;
    }
    if (!App.open || App.open.connection.id != connectionId) return;
    App.historyMenu.setItems(makeHistoryMenuItems(items));
    App.historyMenu.openBelow(App.btnHistory);
};

const makeHistoryMenuItems = function (items) {
    if (!items.length) return [{ key: "none", text: "No query yet: the queries you run come here", enabled: false }];
    const now = Date.now();
    const queries = items.slice(0, HISTORY.shownCount).map(function (item) {
        return { key: "query", text: shortenQuery(item.sql), shortcut: timeAgoText(now - item.ranAt), data: item };
    });
    return queries.concat(["-", { key: "clear", text: "Clear the history of this connection" }]);
};

// The query on one line, cut at its end
const shortenQuery = function (sql) {
    const line = sql.replace(/\s+/g, " ").trim();
    if (line.length <= HISTORY.textLength) return line;
    return line.slice(0, HISTORY.textLength - 1) + "…";
};

const timeAgoText = function (ms) {
    for (const unit of TIME_UNITS) {
        if (ms >= unit.ms) return Math.floor(ms / unit.ms) + " " + unit.name;
    }
    return "now";
};

const onHistoryChosen = function (menuItem) {
    if (menuItem.key == "clear") return clearHistory();
    if (menuItem.key == "query") return useHistoryQuery(menuItem.data);
    return null;
};

// WHY a new tab unless the query tab in front is empty: a text the person is writing is never replaced
const useHistoryQuery = function (item) {
    const tab = App.activeTab;
    const isEmptyQuery = Boolean(tab && tab.kind == "query" && tab.view.database == item.database && !tab.view.editor.getValue().trim());
    const target = isEmptyQuery ? tab : openQueryTab(item.database);
    if (!target) return null;
    target.view.editor.setValue(item.sql);
    target.view.editor.focusEditor();
    return target;
};

const clearHistory = async function () {
    const connection = App.open.connection;
    const isSure = await Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Clear the history?",
        messageText: "The queries of " + connection.name + " are forgotten. The other connections keep theirs.",
        confirmText: "Clear",
        danger: 1,
    });
    if (!isSure) return;
    try {
        await Backend.clearHistory(connection.id);
        setStatus("The history of " + connection.name + " is cleared", "success", EXPORT_DONE_MS);
    } catch (error) {
        showError(error);
    }
};

// *** THE SIDE: the tree of the databases

const createSide = function () {

    // GROUP: Side
    VGroup({ width: "100%", height: "100%", align: "left top", gap: SIDE.gap, padding: SIDE.padding, color: COLORS.sideGround || "transparent" });

        // GROUP: The filter, and what can be made
        App.sideTop = HGroup({ width: "100%", height: "auto", align: "left center", gap: SIDE.gap, shrink: 0, clipContent: 0 });

            App.txtFilter = SearchInput({ width: 1, grow: 1, styleName: STYLE_NAME, placeholder: "Filter tables", clearOnEscape: 1, onChange: function () { onTreeFilter(); } });
            App.btnNewThing = createIconButton("plus", "New table or database", openNewMenu);

        endGroup();

        App.tree = TreeView({
            width: "100%",
            height: "100%",
            grow: 1,
            styleName: STYLE_NAME,
            style: { box: { border: 0, padding: [0, 2] } },
            emptyText: "No connection",
            ariaLabel: "Databases",
            onSelect: function (self, node) { onTreeSelect(node); },
            onHover: onTreeHover,
            onToggle: function (self, node) { onTreeToggle(node); },
            onLoadChildren: function (self, node) { loadTables(node.data.database); },
        });
        // WHY a basis of 0: the tree takes the room under the filter, not the height of the side
        App.tree.css = { flexBasis: "0px", minHeight: "0px" };
        App.tree.listenTo(App.tree.elem, "contextmenu", onTreeRightClick);
        App.treeMenu = ContextMenu({ styleName: STYLE_NAME, items: [], onClick: function (self, item) { onTreeMenuClick(item); } });

    endGroup();

};

const databaseKey = function (database) {
    return JSON.stringify(["database", database]);
};

const tableKey = function (database, table) {
    return JSON.stringify(["table", database, table]);
};

const makeTableNode = function (database, item) {
    return {
        key: tableKey(database, item.name),
        text: item.name,
        iconFile: lineIcon(item.kind == "view" ? "view" : "table", COLORS.icon),
        data: { kind: item.kind, database: database, table: item.name },
    };
};

const getTreeFilter = function () {
    return App.txtFilter.getValue().trim().toLowerCase();
};

// The tables of a database that have filterText ("": all of them); none when its tables were not read
const findTables = function (database, filterText) {
    const tables = App.tablesOf.get(database) || [];
    return tables.filter(function (item) { return item.name.toLowerCase().includes(filterText); });
};

const makeDatabaseNode = function (database, foundTables) {
    const node = {
        key: databaseKey(database),
        text: database,
        iconFile: lineIcon("database", getMeaningColor("database", COLORS.icon)),
        hasChildren: 1,
        expanded: App.expanded.has(database) ? 1 : 0,
        data: { kind: "database", database: database },
    };
    const tables = App.tablesOf.get(database);
    if (!tables) return node;
    // WHY all of them when none is found: the database stands there for its own name, and it would open empty
    const shownTables = foundTables.length ? foundTables : tables;
    node.children = shownTables.map(function (item) { return makeTableNode(database, item); });
    return node;
};

// The tree again, with the filter of the side (a database is shown when its name or one of its tables has it, and it
// opens on the tables found)
const fillTree = function () {
    const filterText = getTreeFilter();
    const items = [];
    let openedCount = 0;
    App.databases.forEach(function (database) {
        const foundTables = findTables(database, filterText);
        if (!foundTables.length && !database.toLowerCase().includes(filterText)) return;
        const node = makeDatabaseNode(database, foundTables);
        // WHY a limit: one letter is in the names of thousands of tables; a closed database makes no rows
        if (filterText && foundTables.length && openedCount < TREE_FILTER.openedTables) {
            node.expanded = 1;
            openedCount += foundTables.length;
        }
        items.push(node);
    });
    App.tree.setItems(items, App.tree.value);
    App.tree.setEmptyText(describeEmptyTree(filterText));
};

// WHY three answers: a table is not missing when its database was not read
const describeEmptyTree = function (filterText) {
    if (!App.open) return "No connection";
    const words = DatabaseDialog.word() + "s";
    if (App.filterReadOf == App.open.handle) return "Looking in the other " + words + "…";
    const unreadCount = App.databases.filter(isUnread).length;
    if (unreadCount) return "No table found, but " + unreadCount + " of " + App.databases.length + " " + words + " were not read";
    return "No table has \"" + filterText + "\"";
};

// *** THE FILTER OF THE TREE looks into every database: the ones that were not opened are read for it, one by one

const onTreeFilter = function () {
    readTablesForFilter();
    fillTree();
};

const isUnread = function (database) {
    return !App.tablesOf.has(database);
};

// Ends when every database was read or the filter is empty. One that can not be read is passed over (the next letter
// tries it again)
const readTablesForFilter = async function () {
    if (!App.open || !getTreeFilter() || App.filterReadOf == App.open.handle) return;
    const handle = App.open.handle;
    const failed = new Set();
    const findNext = function () {
        return App.databases.find(function (database) { return isUnread(database) && !failed.has(database); });
    };
    let drawnAt = 0;
    App.filterReadOf = handle;
    while (isOpenHandle(handle) && getTreeFilter() && failed.size < TREE_FILTER.maxErrors) {
        const database = findNext();
        if (!database) break;
        try {
            await readTables(handle, database);
        } catch (error) {
            failed.add(database);
            // WHY not showError: a long error opens a dialog there, and the person is typing
            if (isOpenHandle(handle)) setStatus(String(error), "error");
        }
        // WHY not at each one: a server may hold hundreds of databases, and the whole tree is drawn again
        const isDrawTime = (Date.now() - drawnAt > TREE_FILTER.drawStep);
        if (!isDrawTime || !isOpenHandle(handle) || !findTables(database, getTreeFilter()).length) continue;
        fillTree();
        drawnAt = Date.now();
    }
    if (App.filterReadOf == handle) App.filterReadOf = null;
    if (isOpenHandle(handle) && getTreeFilter()) fillTree();
};

const loadDatabases = async function () {
    const handle = App.open.handle;
    try {
        const nodes = await Backend.treeChildren(handle, []);
        if (!isOpenHandle(handle)) return;
        App.databases = nodes.map(function (node) { return node.name; });
        readTablesForFilter();
        fillTree();
        // WHY: an open database drawn again with no tables (Refresh) does not open again, so the tree never asks them
        App.databases.forEach(function (database) {
            if (App.expanded.has(database) && !App.tablesOf.has(database)) loadTables(database);
        });
        const database = getDefaultDatabase();
        if (database && App.databases.includes(database)) App.tree.expand(databaseKey(database));
    } catch (error) {
        showListError(error);
    }
};

// Keeps the tables of a database; the answer of a connection that is not the open one any more is dropped
const readTables = async function (handle, database) {
    const nodes = await Backend.treeChildren(handle, [database]);
    if (isOpenHandle(handle)) App.tablesOf.set(database, nodes);
};

const loadTables = async function (database) {
    const handle = App.open.handle;
    try {
        await readTables(handle, database);
        if (!isOpenHandle(handle)) return;
        // WHY: only the tables found are shown while the filter is on
        if (getTreeFilter()) fillTree();
        else App.tree.setChildren(databaseKey(database), App.tablesOf.get(database).map(function (item) { return makeTableNode(database, item); }));
    } catch (error) {
        showListError(error);
    }
};

const onTreeToggle = function (node) {
    if (node.data.kind != "database") return;
    if (node.expanded) App.expanded.add(node.data.database);
    else App.expanded.delete(node.data.database);
};

const onTreeSelect = function (node) {
    if (!node) return;
    if (node.data.kind == "database") {
        App.tree.expand(node.key);
        return;
    }
    openTableTab(node.data.database, node.data.table);
};

// The title of a menu whose changes a read-only connection does not take
const READ_ONLY_TITLE = "Read-only connection";

// The menu of a database (a new table, to drop it), of a table (its new name, to drop it), or of the empty room under
// them (a new database)
const onTreeRightClick = function (self, event) {
    if (!App.open) return;
    const node = App.tree.getNodeOfEvent(event);
    event.preventDefault();
    const items = node ? makeTreeMenuItems(node.data) : makeNewItems("");
    if (!items.length) return;
    if (isReadOnlyConnection()) lockMenuItems(items);
    App.treeMenu.setItems(items);
    App.treeMenu.openAt(event.clientX, event.clientY);
};

// isReading: an item that changes nothing stays (an export)
const lockMenuItems = function (items) {
    items.forEach(function (item) { if (item != "-" && !item.isReading) item.enabled = false; });
    items.unshift(READ_ONLY_TITLE);
};

// What can be made: a table in database ("": none is chosen), a database, one from a file
const makeNewItems = function (database) {
    const items = [];
    if (database) items.push({ key: "newTable", text: "New table…", data: { database: database } });
    if (DatabaseDialog.isOffered()) items.push({ key: "newDatabase", text: "New " + DatabaseDialog.word() + "…", data: {} });
    items.push({ key: "importDatabase", text: "Import a " + DatabaseDialog.word() + "…", data: {} });
    return items;
};

const makeTreeMenuItems = function (data) {
    if (data.kind == "table") {
        return makeNewItems(data.database).slice(0, 1).concat([
            "-",
            { key: "rename", text: "Rename the table…", data: data },
            { key: "drop", text: "Drop the table…", data: data },
        ]);
    }
    const items = makeNewItems(data.database);
    if (data.kind != "database") return items;
    items.push("-", { key: "exportDatabase", text: "Export the " + DatabaseDialog.word() + "…", data: data, isReading: true });
    if (DatabaseDialog.isOffered()) items.push("-", { key: "dropDatabase", text: "Drop the " + DatabaseDialog.word() + "…", data: data });
    return items;
};

// The menu of the button over the tree: the same things, the table in the database chosen in the tree
const openNewMenu = function () {
    if (!App.open) return;
    const database = getChosenDatabase();
    const items = makeNewItems(database);
    if (database) items[0].text = "New table in " + database + "…";
    if (isReadOnlyConnection()) lockMenuItems(items);
    App.treeMenu.setItems(items);
    App.treeMenu.openBelow(App.btnNewThing);
};

const onTreeMenuClick = function (item) {
    if (!App.open) return;
    const data = item.data;
    if (item.key == "newTable") SchemaDialog.createTable(data.database);
    if (item.key == "rename") SchemaDialog.renameTable(data.database, data.table);
    if (item.key == "drop") SchemaDialog.dropTable(data.database, data.table);
    if (item.key == "newDatabase") DatabaseDialog.create();
    if (item.key == "exportDatabase") DatabaseExport.open(data.database);
    if (item.key == "importDatabase") DatabaseImport.start();
    if (item.key == "dropDatabase") DatabaseDialog.drop(data.database);
};

// The database of a new query: the one chosen in the tree, else the one of the connection
const getChosenDatabase = function () {
    const node = App.tree.getSelectedNode();
    if (node) return node.data.database;
    return getDefaultDatabase();
};

// The database of the connection, else its only one ("main" of a SQLite file); "": none chosen. PostgreSQL: the
// database of the connection is not in the tree (its schemas are), so its schema public
const getDefaultDatabase = function () {
    if (!App.open) return "";
    const isPostgres = (App.open.connection.kind == "postgres");
    if (isPostgres && App.databases.includes(POSTGRES_SCHEMA)) return POSTGRES_SCHEMA;
    if (App.open.connection.database && !isPostgres) return App.open.connection.database;
    return (App.databases.length == 1) ? App.databases[0] : "";
};

// *** THE MAIN PART: the tabs and their views

const createMain = function () {

    // GROUP: Main
    VGroup({ width: "100%", height: "100%", align: "left top", gap: 0 });

        App.tabBar = Tabs({
            width: "100%",
            tabs: [],
            closable: 1,
            styleName: STYLE_NAME,
            ariaLabel: "Open tables and queries",
            onChange: function (self) { showTab(self.value); },
            onClose: function (self, tab) { return askToCloseTab(tab.key); },
        });
        App.tabBar.shrink = 0;

        // BOX: The views of the tabs, one over the other
        App.views = Box({ width: "100%", height: "auto", grow: 1, color: "transparent" });
        App.views.css = { flexBasis: "0px", minHeight: "0px" };

    endGroup();

    createIn(App.views, function () {
        App.firstStart = createFirstStart();
        App.noTab = createNoTab();
        App.notOpenedView = createNotOpenedView();
    });

};

// GROUP: No connection yet (a dashed frame in the middle)
const createFirstStart = function () {

    const view = VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "center center", gap: 0, visible: 0 });

        const frame = VGroup({ width: EMPTY.width, height: EMPTY.height, align: "center center", gap: EMPTY.gap, round: 8, border: SIZE.line, borderColor: COLORS.line });
        frame.css = { borderStyle: "dashed", maxWidth: "90%" };

            const icon = Icon({ width: EMPTY.iconSize, height: EMPTY.iconSize });
            icon.load(lineIcon("database", COLORS.icon, 1.5));
            Label({ text: "Connect to a database", fontSize: 14, fontFamily: "opensans-bold", textColor: COLORS.text });
            Label({ width: EMPTY.textWidth, text: "The connections are kept on this computer, the passwords in " + getPasswordStoreName() + ".", fontSize: SIZE.text, textColor: COLORS.softText, textAlign: "center", lineHeight: "1.45", css: { maxWidth: "90%" } });
            // GROUP: A connection of the person, or the sample database to look around first
            HGroup({ width: "auto", height: "auto", align: "center center", gap: EMPTY.gap, clipContent: 0 });
                SmartButton({ styleName: STYLE_NAME, tone: INK_TONE, labelText: "New connection", iconFile: lineIcon("plus"), onClick: function () { ConnectionDialog.open(null); } });
                createQuietButton("Try a sample", "database", App.openSampleDatabase);
            endGroup();

        endGroup();

    endGroup();

    return view;

};

// GROUP: Connected, no tab open
const createNoTab = function () {
    const view = VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "center center", gap: 6, visible: 0 });
        Label({ text: "Choose a table at the left", fontSize: SIZE.text, textColor: COLORS.softText });
        Label({ text: "or open a new query (" + MOD_KEY_NAME + "T)", fontSize: SIZE.small, textColor: COLORS.faintText });
    endGroup();
    return view;
};

// GROUP: The chosen connection did not open, and no other one is open: why, its settings, another try
const createNotOpenedView = function () {

    const view = VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "center center", gap: EMPTY.gap, visible: 0 });

        view.lblTitle = Label({ fontSize: 14, fontFamily: "opensans-bold", textColor: COLORS.text, textAlign: "center", css: { maxWidth: "90%" } });
        view.lblError = Label({ width: EMPTY.errorWidth, fontSize: SIZE.text, textColor: COLORS.softText, textAlign: "center", lineHeight: "1.45", css: { maxWidth: "90%", whiteSpace: "normal", overflowWrap: "anywhere" } });
        HGroup({ hug: 1, align: "center center", gap: EMPTY.gap, clipContent: 0 });
            createQuietButton("Edit the connection", "edit", editChosenConnection);
            view.btnConnect = SmartButton({ styleName: STYLE_NAME, tone: INK_TONE, labelText: "Try again", iconFile: lineIcon("refresh"), onClick: function () { onConnectionChosen(App.notOpened.id); } });
        endGroup();

    endGroup();

    return view;

};

const paintNotOpened = function () {
    const connection = App.notOpened ? findConnection(App.notOpened.id) : null;
    if (!connection) return;
    const error = App.notOpened.error;
    App.notOpenedView.lblTitle.plainText = connection.name + (error ? " did not open" : " is not open");
    App.notOpenedView.lblError.plainText = error || describeConnection(connection);
    App.notOpenedView.btnConnect.setLabelText(error ? "Try again" : "Connect");
};

const getPasswordStoreName = function () {
    if (IS_MAC) return "the Keychain";
    if (IS_WINDOWS) return "the Credential Manager";
    return "the keyring of the system";
};

const findTab = function (key) {
    return App.tabs.find(function (tab) { return tab.key == key; }) || null;
};

const addTab = function (kind, title, createView) {
    App.tabCount++;
    const tab = { key: kind + App.tabCount, kind: kind, title: title, view: null, isLink: false };
    tab.view = createIn(App.views, createView);
    App.tabs.push(tab);
    // WHY seen first: the parts of a tab made in a hidden bar are not laid out
    App.tabBar.visible = 1;
    App.tabBar.addTab({ key: tab.key, text: title, iconFile: lineIcon(kind == "table" ? "table" : "query", COLORS.icon) });
    // WHY showTab here: the first tab of an empty bar is already its value, so setValue() does not call onChange
    App.tabBar.setValue(tab.key, 1);
    App.tabBar.refresh();
    showTab(tab.key);
    rememberTabs();
    return tab;
};

// The tabs of a table (a link of a foreign key opens one more, with its condition)
const findTableTabs = function (database, table) {
    return App.tabs.filter(function (tab) {
        return tab.kind == "table" && tab.view.database == database && tab.view.table == table;
    });
};

// The tabs that show a table of a database, and the SQL tabs that run in it
const findDatabaseTabs = function (database) {
    return App.tabs.filter(function (tab) { return tab.view.database == database; });
};

const findTableTab = function (database, table) {
    return findTableTabs(database, table)[0] || null;
};

const bringTab = function (tab) {
    App.tabBar.setValue(tab.key, 1);
    showTab(tab.key);
    return tab;
};

// The tab of the table the tree opened (not one of a link)
const openTableTab = function (database, table) {
    const old = findTableTabs(database, table).find(function (tab) { return !tab.isLink; });
    if (old) return bringTab(old);
    return addTab("table", table, function () { return TableTab(database, table); });
};

// The rows a link reaches, in a tab of their own (the one that shows them already, when there is one)
const openLinkedRows = function (database, table, filter) {
    const same = findTableTabs(database, table).find(function (tab) { return tab.isLink && tab.view.filter == filter; });
    if (same) return bringTab(same);
    const tab = addTab("table", table, function () { return TableTab(database, table, filter); });
    tab.isLink = true;
    return tab;
};

const openQueryTab = function (database = getChosenDatabase()) {
    if (!App.open) return null;
    App.queryCount++;
    return addTab("query", "Query " + App.queryCount, function () { return QueryTab(database); });
};

const showTab = function (key) {
    App.activeTab = findTab(key);
    App.tabs.forEach(function (tab) {
        tab.view.box.visible = (tab == App.activeTab) ? 1 : 0;
    });
    if (App.activeTab) App.activeTab.view.onShow();
    paintViews();
    rememberTabs();
};

// The tab closes now, or after the person lets its changes go (onClose of Tabs: false keeps it for now)
const askToCloseTab = function (key) {
    const tab = findTab(key);
    if (!tab || !tab.view.hasChanges()) {
        removeTabView(tab);
        return true;
    }
    tab.view.confirmClose().then(function (isDiscarded) {
        // (the connection may have closed meanwhile)
        if (!isDiscarded || !findTab(key)) return;
        removeTabView(tab);
        App.tabBar.removeTab(key);
    });
    return false;
};

// A tab closes without a question (its changes were let go before)
const closeTab = function (tab) {
    removeTabView(tab);
    App.tabBar.removeTab(tab.key);
};

// *** AFTER A CHANGE OF THE STRUCTURE (schema-dialog.js): the tree, the tab of the table and what it shows

const SCHEMA_DONE_MS = 5000;
const SCHEMA_DONE_TEXTS = {
    addColumn: "The column is added to",
    changeColumn: "The column is changed in",
    dropColumn: "The column is dropped from",
    addIndex: "The index is added to",
    dropIndex: "The index is dropped from",
    renameTable: "Renamed",
    dropTable: "Dropped",
    createTable: "Made",
};

// The changes that give a foreign key of another table another name of a table or of a column
const LINK_CHANGES = ["renameTable", "dropTable", "changeColumn", "dropColumn"];

const onSchemaChanged = function (database, table, change) {
    const tabs = findTableTabs(database, table);
    const action = change.action;
    refreshCompletion(database);
    if (LINK_CHANGES.includes(action)) refreshLinks(database, table);
    if (action == "createTable" || action == "renameTable" || action == "dropTable") loadTables(database);
    setStatus(SCHEMA_DONE_TEXTS[action] + " " + table, "success", SCHEMA_DONE_MS);
    if (action == "dropTable" || action == "renameTable") {
        tabs.forEach(closeTab);
        if (action == "renameTable") openTableTab(database, change.newName);
        return;
    }
    if (action == "createTable") {
        openTableTab(database, table).view.showStructure();
        return;
    }
    tabs.forEach(function (tab) { tab.view.reloadAfterSchemaChange(); });
};

// A new database stands in the tree, open and chosen: a new table or a query goes into it
const onDatabaseMade = async function (database) {
    App.expanded.add(database);
    await loadDatabases();
    if (!App.databases.includes(database)) return;
    const key = databaseKey(database);
    App.tree.expand(key);
    App.tree.setValue(key, 1);
    App.tree.reveal(key);
    setStatus("Made " + database, "success", SCHEMA_DONE_MS);
};

// The tabs of its tables close (their changes were asked about); an SQL tab stays with its text, in the default database
const onDatabaseDropped = function (database) {
    findDatabaseTabs(database).forEach(function (tab) {
        if (tab.kind == "table") closeTab(tab);
        else QueryTab.useDatabase(tab.view, getDefaultDatabase());
    });
    App.expanded.delete(database);
    App.tablesOf.delete(database);
    if (App.tree.getSelectedNode() && App.tree.getSelectedNode().data.database == database) App.tree.setValue(null, 1);
    loadDatabases();
    setStatus("Dropped " + database, "success", SCHEMA_DONE_MS);
};

// The other open tables linked to this one (a foreign key of theirs, or one that points at them) read their keys again:
// the menu of a row opened the old name, which is gone
const refreshLinks = function (database, table) {
    App.tabs.forEach(function (tab) {
        if (tab.kind != "table") return;
        const isItself = (tab.view.database == database && tab.view.table == table);
        if (!isItself && TableTab.isLinkedTo(tab.view, database, table)) TableTab.refreshLinks(tab.view);
    });
};

// The SQL tabs of a database offer its names as they are now
const refreshCompletion = function (database) {
    App.tabs.forEach(function (tab) {
        if (tab.kind == "query" && tab.view.completionDatabase == database) QueryTab.loadCompletion(tab.view);
    });
};

const removeTabView = function (tab) {
    if (!tab) return;
    tab.view.close();
    tab.view.box.remove();
    App.tabs = App.tabs.filter(function (item) { return item != tab; });
    if (App.activeTab == tab) App.activeTab = null;
    paintViews();
    rememberTabs();
};

const closeAllTabs = function () {
    App.tabs.slice().forEach(function (tab) {
        removeTabView(tab);
        App.tabBar.removeTab(tab.key, 1);
    });
};

// *** THE TABS OF A CONNECTION: written when they change (tabs.rs), back when the connection is opened again

const TABS_WRITE_MS = 800; // the tabs are written when the changes rest
const TAB_ID_BYTES = 8; // the random bytes of the id of a tab in the file

// Why Rust leaves the text of an SQL tab out of the file (tabs.rs)
const TEXT_NOT_KEPT_REASONS = {
    password: "A text with the word \"password\" or \"identified\" is never written to a file.",
    long: "A text of more than 200 KB is not kept.",
    many: "Only the first 40 tabs are kept.",
};

const rememberTabs = function () {
    if (!App.open || App.isRestoringTabs || App.isClosingTabs) return;
    const connectionId = App.open.connection.id;
    App.hasTabsToWrite = true;
    App.tabsTimer = waitAndRun(App.tabsTimer, function () {
        if (App.open && App.open.connection.id == connectionId) writeTabs(connectionId);
    }, TABS_WRITE_MS);
};

// The answer: "" when written, else the error. WHY a failed write keeps its mark and is said: the next change or the
// close of the window tries again, and the close asks before the last text of an SQL tab is lost (a full disk)
const writeTabs = async function (connectionId) {
    const isStillOpen = function () { return Boolean(App.open && App.open.connection.id == connectionId); };
    clearTimeout(App.tabsTimer);
    // WHY: the saved tabs come a moment after the connection; a list written before them would take their place
    await App.tabsRead;
    if (!isStillOpen()) return "";
    App.hasTabsToWrite = false;
    const titles = App.tabs.map(function (tab) { return tab.title; });
    try {
        if (App.tabsNotRead) throw App.tabsNotRead;
        const notKept = await Backend.saveTabs(connectionId, describeTabs());
        if (!isStillOpen()) return "";
        App.textsNotKept = notKept.map(function (text) { return { title: titles[text.place], reason: text.reason }; });
        return "";
    } catch (error) {
        if (!isStillOpen()) return "";
        App.hasTabsToWrite = true;
        setStatus("The tabs could not be written: " + error, "error");
        return String(error);
    }
};

const describeTabs = function () {
    const tabs = App.tabs.map(function (tab) {
        const view = tab.view;
        // WHY an id made at its first write and kept with it: another window of the connection (in a snap a second
        // start is an app of its own) may have a tab of the same text, and tabs.rs keeps both only when it tells them apart
        if (!tab.savedId) tab.savedId = newTabId();
        if (tab.kind == "table") {
            return { id: tab.savedId, kind: "table", database: view.database, table: view.table, filter: view.filter, sql: "", isLink: tab.isLink, widths: view.columnWidths };
        }
        return { id: tab.savedId, kind: "query", database: view.database, table: "", filter: "", sql: view.editor.getValue(), isLink: false, widths: {} };
    });
    return { tabs: tabs, active: Math.max(0, App.tabs.indexOf(App.activeTab)) };
};

// WHY random: two windows make their ids at once, each in an app of its own
const newTabId = function () {
    const bytes = crypto.getRandomValues(new Uint8Array(TAB_ID_BYTES));
    return Array.from(bytes, function (byte) { return byte.toString(16).padStart(2, "0"); }).join("");
};

const restoreTabs = async function (handle, connectionId) {
    let saved = null;
    try {
        saved = await Backend.loadTabs(connectionId);
    } catch (error) {
        if (!isOpenHandle(handle)) return;
        App.tabsNotRead = "the saved ones could not be read: " + error;
        setStatus("The tabs of this connection could not be read, they come back when it opens again: " + error, "error");
        return;
    }
    if (!isOpenHandle(handle) || saved.tabs.length == 0) return;
    App.isRestoringTabs = true;
    try {
        saved.tabs.forEach(restoreTab);
    } finally {
        App.isRestoringTabs = false;
    }
    const shown = App.tabs[saved.active];
    if (shown) bringTab(shown);
};

// WHY the id of the file kept ("" in a file of v0.4.5: made at the next write): tabs.rs knows the tab by it
const restoreTab = function (item) {
    if (item.kind == "table") {
        const tab = addTab("table", item.table, function () { return TableTab(item.database, item.table, item.filter); });
        tab.isLink = item.isLink;
        tab.savedId = item.id || "";
        // WHY here: the rows of the table come later, and their grid takes the widths then
        tab.view.columnWidths = item.widths || {};
        return;
    }
    const tab = openQueryTab(item.database);
    if (!tab) return;
    tab.savedId = item.id || "";
    tab.view.editor.setValue(item.sql, 1);
};

// The empty views, the bar of the tabs and Run as the tabs are now
const paintViews = function () {
    const hasTabs = (App.tabs.length > 0);
    App.tabBar.visible = hasTabs ? 1 : 0;
    App.firstStart.visible = (!App.open && App.connections.length == 0) ? 1 : 0;
    App.noTab.visible = (App.open && !hasTabs) ? 1 : 0;
    App.notOpenedView.visible = (App.notOpened && !App.open) ? 1 : 0;
    paintRunButton();
    setNumbers(App.activeTab ? App.activeTab.view.numbersText : "");
};

const paintRunButton = function () {
    const isQuery = Boolean(App.activeTab && App.activeTab.kind == "query");
    const isRunning = isQuery && Boolean(App.activeTab.view.isRunning || App.activeTab.view.ending);
    App.btnRun.visible = (isQuery && !isRunning) ? 1 : 0;
    App.btnStop.visible = isRunning ? 1 : 0;
};

const getChangedTabs = function () {
    return App.tabs.filter(function (tab) { return tab.view.hasChanges(); });
};

// What tabs with something not saved lose when they are let go, each tab in one of the lists. waiting: the server has not
// answered its Save or its COMMIT; inDoubt: the answer of its Save was lost (nobody here knows what these two lose)
const sortLostTabs = function (tabs) {
    const lost = { waiting: [], inDoubt: [], running: [], transactions: [], cells: [] };
    const listOf = function (view) {
        if (view.isSaving || view.ending) return lost.waiting;
        if (view.isInDoubt) return lost.inDoubt;
        if (view.isRunning) return lost.running;
        return view.inTransaction ? lost.transactions : lost.cells;
    };
    tabs.forEach(function (tab) { listOf(tab.view).push(tab); });
    return lost;
};

// What is done to the tabs whose loss is known, for the title and the button of the question: [{ name, what }]
const describeLoss = function (lost, cellCount) {
    const countOf = function (list, one, many) { return (list.length == 1) ? "the " + one : list.length + " " + many; };
    const acts = [];
    if (cellCount) acts.push({ name: "discard", what: (cellCount == 1) ? "1 changed cell" : cellCount + " changed cells" });
    if (lost.running.length) acts.push({ name: "stop", what: countOf(lost.running, "running query", "running queries") });
    if (lost.transactions.length) acts.push({ name: "roll back", what: countOf(lost.transactions, "open transaction", "open transactions") });
    return acts;
};

// "Discard, stop and roll back"
const joinActs = function (texts) {
    const text = [texts.slice(0, -1).join(", "), texts[texts.length - 1]].filter(Boolean).join(" and ");
    return text.charAt(0).toUpperCase() + text.slice(1);
};

// The question before tabs with something not saved are let go: their changed cells are discarded, their queries stopped,
// their open transactions taken back. WHY the ones nobody knows of apart: what the others lose is told by its name
const confirmLeave = function (tabs) {
    const lost = sortLostTabs(tabs);
    const cellCount = countChanges(lost.cells);
    const acts = describeLoss(lost, cellCount);
    const isNotKnown = Boolean(lost.waiting.length || lost.inDoubt.length);
    if (!isNotKnown && acts.length == 1 && cellCount) return confirmDiscard(cellCount);
    if (!acts.length && !lost.inDoubt.length) return confirmLeaveSave();
    if (!acts.length && !lost.waiting.length) return TableTab.confirmLetGo(lost.inDoubt[0].view);
    const messages = [];
    // WHY "unless": a query of the tab may have ended its transaction (a COMMIT, CREATE TABLE of MySQL), and nobody knows it until its answer comes
    const runsInTransaction = lost.running.some(function (tab) { return tab.view.inTransaction; });
    const inTransactionText = runsInTransaction ? "; the transaction it runs in is taken back with it unless the query has ended it already" : "";
    if (lost.running.length) messages.push("A query that still runs is asked to stop: what it has committed stays saved, the rest is taken back, but a statement the server has already started may still finish and be saved" + inTransactionText + ".");
    if (lost.transactions.length) messages.push("The changes of an open transaction are not saved until COMMIT in its SQL tab.");
    if (cellCount) messages.push("The changed cells are not saved to the database" + (messages.length ? " either." : "."));
    if (lost.waiting.length) messages.push("The server has not answered a Save or a COMMIT of " + (acts.length ? "another tab" : "a tab") + " yet: its changes may be written or not.");
    if (lost.inDoubt.length) messages.push("The answer of a Save in " + (acts.length ? "another tab" : "a tab") + " was lost: its changes may be written or not, and Save there asks the server again.");
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: acts.length ? joinActs(acts.map(function (act) { return act.name + " " + act.what; })) + "?" : "Leave without the answer of a Save?",
        messageText: messages.join(" "),
        confirmText: acts.length ? joinActs(acts.map(function (act) { return act.name; })) : "Leave",
        danger: 1,
    });
};

// WHY its own words: the changes are with the server, and nobody here knows yet if they are written
const confirmLeaveSave = function () {
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Leave while a Save is on its way?",
        messageText: "The server has not answered yet: the changes may be written to the database or not.",
        confirmText: "Leave",
        danger: 1,
    });
};

const confirmDiscard = function (count) {
    const what = (count == 1) ? "1 changed cell" : count + " changed cells";
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Discard " + what + "?",
        messageText: "They are not saved to the database.",
        confirmText: "Discard",
        danger: 1,
    });
};

// *** THE CONNECTIONS

// isAtStart: the app opens the connection by itself, so one that does not open brings no dialog
const loadConnections = async function (chosenId = "", isAtStart = false) {
    try {
        App.connections = await Backend.listConnections();
    } catch (error) {
        showError(error);
        return;
    }
    fillConnectionList();
    paintViews();
    // chosenId: a connection just saved, or at the start the one that was open when the app was closed. WHY no other
    // (not even the only saved one): it may be a server of production that the person did not mean to open now
    // WHY not awaited: a server that does not answer would hold the files opened meanwhile (startConnections)
    if (chosenId) onConnectionChosen(chosenId, isAtStart);
};

// *** SQLITE FILES OPENED FROM THE SYSTEM (a double-click in Finder or Explorer, Open With > Ozden DB): Rust keeps
// their paths until the page takes them. One after the other (App.openedFiles): a file that comes while the list of
// the connections is read waits for it, so it never makes a second connection of the same file.

const OPENED_FILE_NOTE_MS = 5000;

// The connections of the start: a file the app was opened with, else the one that was open when it was closed
const startConnections = function () {
    Backend.onFilesOpened(function () {
        App.openedFiles = App.openedFiles.then(takeOpenedFiles).then(openOpenedFiles);
    });
    App.openedFiles = takeOpenedFiles().then(async function (paths) {
        await loadConnections(paths.length ? "" : PREFERENCES_AT_START.openConnection, true);
        await openOpenedFiles(paths);
    });
};

const takeOpenedFiles = async function () {
    try {
        return await Backend.takeOpenedFiles();
    } catch (error) {
        showError(error);
        return [];
    }
};

// The last of the files opened (one connection is open at a time): the saved connection of the same file, else a new
// one named after the file (saved, so it is in the list the next time). The open connection is asked about first.
const openOpenedFiles = async function (paths) {
    const path = paths[paths.length - 1];
    if (!path) return;
    await openFileConnection(path, path.split(/[\\/]/).pop());
};

// The sample database (a shop in a SQLite file of the app): its saved connection, else a new one, and opened
App.openSampleDatabase = async function () {
    let path = "";
    try {
        path = await Backend.sampleSqliteFile();
    } catch (error) {
        showError(error);
        return;
    }
    await openFileConnection(path, ConnectionDialog.SAMPLE_NAME);
};

// A SQLite file opened: the saved connection of the same file, else a new one named name
const openFileConnection = async function (path, name) {
    let connection = App.connections.find(function (item) {
        return ConnectionDialog.usesFile(item) && isSamePath(item.file, path);
    });
    if (!connection) {
        const made = { id: "", name: name, kind: "sqlite", host: "", port: 0, user: "", file: path, database: "", useTls: false, keepPassword: false, ssh: null, readOnly: false };
        try {
            connection = await Backend.saveConnection(made, null, null);
        } catch (error) {
            showError(error);
            return;
        }
        await loadConnections();
    }
    const isOpened = await onConnectionChosen(connection.id);
    if (isOpened) setStatus("Opened " + connection.file, "success", OPENED_FILE_NOTE_MS);
};

// WHY: a path of Windows takes both slashes and does not count the case of a letter
const isSamePath = function (first, second) {
    const normal = function (path) {
        const text = String(path).split("\\").join("/");
        return /^[a-z]:\//i.test(text) ? text.toLowerCase() : text;
    };
    return normal(first) == normal(second);
};

// WHY: the connection open when the app is closed opens again at the next start ("": none is open)
const rememberOpenConnection = function (connectionId) {
    Backend.rememberOpenConnection(connectionId).catch(function (error) { console.error(error); });
};

const describeConnection = function (connection) {
    if (ConnectionDialog.usesFile(connection)) return connection.file;
    const server = connection.user + "@" + connection.host + ":" + connection.port;
    if (!connection.ssh) return server;
    return server + " through " + connection.ssh.host;
};

// *** THE KEY OF AN SSH SERVER: asked the first time (the error SSH_UNKNOWN_HOST_KEY of Rust), then kept by Rust

const UNKNOWN_HOST_KEY = "SSH_UNKNOWN_HOST_KEY";
const SSH_NOT_TRUSTED = "The key of the SSH server is not trusted: nothing was sent to it.";

// connect(acceptedHostKey) is a promise of a command; when the SSH server is not known yet, the person sees its key
// and connect runs again with it
const connectTrusting = async function (ssh, connect) {
    try {
        return await connect(null);
    } catch (error) {
        const parts = String(error).split(" ");
        if (!ssh || parts[0] != UNKNOWN_HOST_KEY) throw error;
        const isTrusted = await askHostKey(ssh, parts[1], parts[2]);
        if (!isTrusted) throw SSH_NOT_TRUSTED;
        return connect(parts[1]);
    }
};

const askHostKey = function (ssh, fingerprint, algorithm) {
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Trust this SSH server?",
        messageText: "Ozden DB meets " + ssh.host + ":" + ssh.port + " for the first time. Its key (" + algorithm + ") is " + fingerprint + ". Trust it only when its owner gives you the same fingerprint (ssh-keygen -lf on the server).",
        confirmText: "Trust",
    });
};

// true: nothing is written through the open connection. WHY only for what the page shows: Rust refuses a write itself
const isReadOnlyConnection = function () {
    return Boolean(App.open && App.open.connection.readOnly);
};

// The color of a connection: open, chosen and not opened, or neither
const getConnectionColor = function (id) {
    if (App.notOpened && App.notOpened.id == id && App.notOpened.error) return COLORS.danger;
    if (App.open && App.open.connection.id == id) return COLORS.ok;
    return COLORS.icon;
};

// The connection the tool bar shows: the one that opens, the one that did not open, else the open one
const getShownConnectionId = function () {
    if (App.opening) return App.opening.id;
    if (App.notOpened) return App.notOpened.id;
    return App.open ? App.open.connection.id : "";
};

const fillConnectionList = function () {
    const options = App.connections.map(function (connection) {
        return {
            value: connection.id,
            label: connection.name,
            description: describeConnection(connection),
            kindName: ConnectionDialog.kindName(connection.kind),
            isFile: ConnectionDialog.usesFile(connection),
            // The lock of a read-only one: beside its name in the tool bar, in the place of its dot in the list
            iconFile: connection.readOnly ? lineIcon("lock", getConnectionColor(connection.id)) : "",
            dotFile: lineIcon("dot", getConnectionColor(connection.id)),
        };
    });
    App.selConnection.setOptions(options, 1);
    App.selConnection.setValue(getShownConnectionId() || null, 1);
    App.btnEditConnection.setEnabled(getConnectionToEdit() ? 1 : 0);
};

const findConnection = function (id) {
    return App.connections.find(function (connection) { return connection.id == id; }) || null;
};

// Returns true when it is open. One that does not open stays chosen, and its settings come with the error, so it can
// be corrected, tried again or deleted (isAtStart: no dialog, the person asked for nothing yet).
const onConnectionChosen = async function (id, isAtStart = false) {
    const connection = findConnection(id);
    if (!connection) return false;
    if (App.open && App.open.connection.id == id) {
        stayOnOpenConnection();
        return false;
    }
    const isOpened = await openConnection(connection);
    const isFailed = Boolean(App.notOpened && App.notOpened.id == id && !App.notOpened.isCanceled);
    if (isFailed && !isAtStart) editChosenConnection();
    return isOpened;
};

// The open connection is the chosen one again: one that was opening, or did not open, is let go
const stayOnOpenConnection = function () {
    App.notOpened = null;
    if (App.opening) dropOpening();
    else paintConnectionState();
    fillConnectionList();
};

// Returns true when it is open. givenSecrets: the ones to send ({ password, sshSecret }), else getSecrets()
const openConnection = async function (connection, givenSecrets = null) {

    App.notOpened = null;
    const secrets = givenSecrets || await getSecrets(connection);
    if (!secrets) {
        keepNotOpened(connection, "", true);
        return false;
    }

    const openNumber = ++App.openNumber;
    App.opening = { id: connection.id, number: openNumber };
    fillConnectionList();
    paintViews();
    let isOpened = false;
    try {
        isOpened = await openNumbered(connection, secrets, givenSecrets, openNumber);
    } finally {
        // WHY: a newer open (another connection, the same one with another password) paints its own end
        if (openNumber == App.openNumber) {
            App.opening = null;
            fillConnectionList();
            paintViews();
        }
    }
    return isOpened;

};

// The connection stays chosen though it is not open: the pencil and the view in the middle are about it. isCanceled:
// the person closed its question (a password, the key of an SSH server), so an open connection is the chosen one again.
const keepNotOpened = function (connection, error, isCanceled = false) {
    App.notOpened = (isCanceled && App.open) ? null : { id: connection.id, error: error, isCanceled: isCanceled };
    paintNotOpened();
    paintConnectionState();
    fillConnectionList();
};

const openNumbered = async function (connection, secrets, givenSecrets, openNumber) {
    setStatus("Connecting to " + describeConnection(connection) + "...", "info");

    let answer;
    try {
        answer = await connectTrusting(connection.ssh, function (acceptedHostKey) {
            return Backend.openConnection(connection.id, secrets.password, secrets.sshSecret, acceptedHostKey);
        });
    } catch (error) {
        App.passwords.delete(connection.id);
        App.sshSecrets.delete(connection.id);
        if (openNumber != App.openNumber) return false;
        const refused = findRefusedSecret(connection, error);
        if (refused) return openWithNewSecret(connection, refused, error);
        keepNotOpened(connection, String(error), error == SSH_NOT_TRUSTED);
        return false;
    }
    // WHY only now: a connection that does not open takes nothing from the open one (its tabs, its changed cells)
    const isLeft = (openNumber == App.openNumber) && await leaveOpenConnection();
    // WHY: another connection was chosen while this one opened, or this one was changed or deleted: the late one must
    // not take its place (its tabs would send their statements to this server), and its connection is closed, not
    // left open in Rust. The same when the person stays on the open one.
    if (!isLeft || openNumber != App.openNumber) {
        Backend.closeConnection(answer.handle).catch(function (error) { console.error(error); });
        return false;
    }

    App.open = { connection: connection, handle: answer.handle, serverVersion: answer.serverVersion };
    rememberOpenConnection(connection.id);
    paintConnectionState();
    fillConnectionList();
    loadDatabases();
    App.tabsRead = restoreTabs(answer.handle, connection.id).catch(function (error) { console.error(error); });
    if (givenSecrets && connection.keepPassword) keepNewSecrets(connection, givenSecrets);
    return true;
};

// The open connection makes room for another one: false when the person keeps it (not saved, or its tabs not written)
const leaveOpenConnection = async function () {
    const changedTabs = getChangedTabs();
    const isLeft = !changedTabs.length || await confirmLeave(changedTabs);
    if (isLeft && await closeConnection()) return true;
    paintConnectionState();
    return false;
};

const isOpening = function (id) {
    return Boolean(App.opening && App.opening.id == id && App.opening.number == App.openNumber);
};

// The open that waits is let go: its answer is closed when it comes (openNumbered)
const dropOpening = function () {
    App.openNumber++;
    App.opening = null;
    paintConnectionState();
};

const POSTGRES_SCHEMA = "public";
const MYSQL_ACCESS_DENIED = "Error 1045 ";
// The errors of PostgreSQL for a wrong password, and for a password the server asks and none was given
const POSTGRES_PASSWORD_ERRORS = ["FATAL 28P01:", "password missing"];
const SSH_SECRET_ERRORS = ["with the password.", "has a passphrase"]; // the errors of tunnel.rs

// The secret the server refused, of a connection that keeps its secrets: "password", "ssh", or "" (another error).
// WHY: a kept secret the server refuses (changed on the server, kept empty) would be sent again at every open, and the
// person would never be asked
const findRefusedSecret = function (connection, error) {
    if (!connection.keepPassword) return "";
    const text = String(error);
    if (text.startsWith(MYSQL_ACCESS_DENIED)) return "password";
    if (POSTGRES_PASSWORD_ERRORS.some(function (part) { return text.includes(part); })) return "password";
    const isSshSecret = SSH_SECRET_ERRORS.some(function (part) { return text.includes(part); });
    if (ConnectionDialog.needsSshSecret(connection.ssh) && isSshSecret) return "ssh";
    return "";
};

// The refused secret is asked (the error says why); the connection opens with it, null takes the kept other one
const openWithNewSecret = async function (connection, refused, error) {
    const asked = await ConnectionDialog.askSecrets(connection, {
        password: refused == "password",
        ssh: refused == "ssh",
        messageText: String(error),
        onEdit: function () { ConnectionDialog.open(connection, String(error)); },
    });
    if (!asked) {
        keepNotOpened(connection, String(error), true);
        return false;
    }
    return openConnection(connection, asked);
};

// The secrets the person gave after a refused one take its place in the store (null keeps the kept one)
const keepNewSecrets = function (connection, secrets) {
    Backend.saveConnection(connection, secrets.password, secrets.sshSecret).catch(showError);
};

const countChanges = function (tabs) {
    return tabs.reduce(function (sum, tab) { return sum + tab.view.getUnsavedCount(); }, 0);
};

// The secrets to send: { password, sshSecret }, null in them when Rust takes the kept one; the ones of this run, or new
// ones asked. null: the person closed the question.
const getSecrets = async function (connection) {
    // WHY a file too: it has no password to ask
    if (connection.keepPassword || ConnectionDialog.usesFile(connection)) return { password: null, sshSecret: null };
    const needsSshSecret = ConnectionDialog.needsSshSecret(connection.ssh);
    const isGiven = App.passwords.has(connection.id) && (!needsSshSecret || App.sshSecrets.has(connection.id));
    if (isGiven) return { password: App.passwords.get(connection.id), sshSecret: App.sshSecrets.get(connection.id) || null };
    const secrets = await ConnectionDialog.askSecrets(connection, { onEdit: function () { ConnectionDialog.open(connection); } });
    if (!secrets) return null;
    App.passwords.set(connection.id, secrets.password);
    if (needsSshSecret) App.sshSecrets.set(connection.id, secrets.sshSecret);
    return secrets;
};

// false: it stays open (its tabs could not be written, and the person kept them). isForgotten: the connection was
// deleted, so its tabs are not written
const closeConnection = async function (isForgotten = false) {
    const open = App.open;
    if (!open) return true;
    // WHY: its saved tabs are read when it opens; a list written before they came would take their place
    await App.tabsRead;
    // WHY written before the tabs close: the connection may be opened again at once, and it reads them; a write that
    // fails would lose the text of an SQL tab with no word
    if (!isForgotten && App.open == open && !(await confirmTabsWritten("connection"))) return false;
    // WHY: another close (a connection chosen meanwhile) closed it already
    if (App.open != open) return true;
    const handle = open.handle;
    clearTimeout(App.tabsTimer);
    App.hasTabsToWrite = false;
    App.textsNotKept = [];
    App.tabsNotRead = "";
    App.isClosingTabs = true;
    closeAllTabs();
    App.isClosingTabs = false;
    App.open = null;
    rememberOpenConnection("");
    App.databases = [];
    App.tablesOf.clear();
    App.expanded.clear();
    fillTree();
    paintConnectionState();
    try {
        await Backend.closeConnection(handle);
    } catch (error) {
        console.error(error);
    }
    return true;
};

// WHY: an answer of a connection that was closed while it came must not fill the new one
const isOpenHandle = function (handle) {
    return Boolean(App.open && App.open.handle == handle);
};

const paintConnectionState = function () {
    const isOpen = Boolean(App.open);
    App.btnRefresh.setEnabled(isOpen ? 1 : 0);
    App.btnNewQuery.setEnabled(isOpen ? 1 : 0);
    App.btnHistory.setEnabled(isOpen ? 1 : 0);
    App.sideTop.visible = isOpen ? 1 : 0;
    showConnectionText();
    paintViews();
};

// The lasting message of the status bar: what the connection is now
const showConnectionText = function () {
    if (App.notOpened && App.notOpened.error) {
        setStatus(App.notOpened.error, "error");
    } else if (App.open) {
        const kindName = ConnectionDialog.kindName(App.open.connection.kind);
        const lockText = isReadOnlyConnection() ? "read only · " : "";
        setStatus("Connected · " + kindName + " " + App.open.serverVersion + " · " + lockText + describeConnection(App.open.connection), "success");
    } else {
        setStatus("Not connected", "");
    }
};

// The connection the pencil edits: the one the tool bar shows, else the only one there is. WHY never the first of
// more: the person would change, or delete, a connection they did not choose
const getConnectionToEdit = function () {
    if (App.connections.length == 1) return App.connections[0];
    return findConnection(App.selConnection.value);
};

const editChosenConnection = function () {
    const connection = getConnectionToEdit();
    if (!connection) return;
    const isNotOpened = Boolean(App.notOpened && App.notOpened.id == connection.id);
    ConnectionDialog.open(connection, isNotOpened ? App.notOpened.error : "");
};

// The dialog of a connection that did not open was closed with no change: the open connection is the chosen one again
// (with none open, the one that did not open stays chosen)
const onEditCanceled = function () {
    if (App.notOpened && App.open) stayOnOpenConnection();
};

// After the dialog saved a connection: the list again; a changed open connection opens again with its new settings
const onConnectionSaved = async function (connection) {
    const wasOpen = Boolean(App.open && App.open.connection.id == connection.id);
    // WHY: an open with the old settings is let go; the list chooses the connection again and it opens with the new
    // ones (a late answer would connect to the old server)
    if (isOpening(connection.id)) dropOpening();
    // WHY asked: the connection closes; a no keeps it open with its old settings until it opens again
    const changedTabs = wasOpen ? getChangedTabs() : [];
    const isLeft = !changedTabs.length || await confirmLeave(changedTabs);
    const openNumber = App.openNumber;
    if (wasOpen && isLeft) await closeConnection();
    // WHY: a connection chosen while this one closed (an SSH tunnel waits) keeps its place
    const isOtherChosen = (App.openNumber != openNumber);
    await loadConnections(isOtherChosen ? "" : connection.id);
};

// WHY asked: closing the window loses the changed cells and takes back the open transactions without a word. The last
// change of the tabs (the text of a query) is written first: its wait would end after the window.
const onWindowClose = async function () {
    if (!(await WorkDialog.confirmClose())) return false;
    if (ValueDialog.hasUnsavedText() && !(await confirmTextLost())) return false;
    const changedTabs = getChangedTabs();
    if (changedTabs.length && !(await confirmLeave(changedTabs))) return false;
    // WHY only then: while a connection opens, its tabs are not here yet, and an empty list would be written over them
    return confirmTabsWritten("window");
};

// The tabs are written before the window or the connection closes (what). false: a text would be lost, and the person
// keeps it open
const confirmTabsWritten = async function (what) {
    if (!App.open) return true;
    const hasChanges = App.hasTabsToWrite;
    // WHY also with no change: another window of the connection (in a snap a second start is an app of its own) may have
    // closed a tab this one still shows, and only a write of this one keeps it
    const error = (hasChanges || !App.tabsNotRead) ? await writeTabs(App.open.connection.id) : "";
    return (error && hasChanges) ? confirmTabsLost(error, what) : confirmTextsNotKept(what);
};

// A value written in its own window, not applied to its cell yet
const confirmTextLost = function () {
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Close without the text of the value?",
        messageText: "The text written in the open window is not applied to its cell, and not saved to the database.",
        confirmText: "Close the window",
        danger: 1,
    });
};

// The fields of a window (a connection, a new table...) that hold what the person wrote
const confirmFieldsLost = function () {
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Close without what you wrote?",
        messageText: "The fields of this window were changed, and nothing of them is kept.",
        confirmText: "Close the window",
        danger: 1,
    });
};

// A window with a text written in it asks before Escape or a click beside it closes it. Its own buttons do not ask: a
// Cancel says what it does. hasText(): there is a text to lose; confirmLost(): the question, its promise true closes
const askBeforeTextIsLost = function (dialog, hasText, confirmLost) {
    const closeDialog = dialog.close;
    dialog.close = async function (reason, buttonKey) {
        const isEasyToPress = (reason == "escape" || reason == "cover");
        if (isEasyToPress && hasText() && !(await confirmLost())) return;
        closeDialog(reason, buttonKey);
    };
};

// The same for a window of fields: it asks when their texts are other ones than when it opened
const askBeforeFieldsAreLost = function (dialog) {
    const readTexts = function () {
        const fields = Array.from(dialog.elem.querySelectorAll("input, textarea"));
        // WHY not the empty ones: a row of a column added and left empty is nothing written
        return fields.map(function (field) { return field.value; }).filter(Boolean).join("\n");
    };
    const openedTexts = readTexts();
    askBeforeTextIsLost(dialog, function () { return readTexts() != openedTexts; }, confirmFieldsLost);
};

// what: "window" or "connection", the one that closes
const confirmTabsLost = function (error, what) {
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Close without the last change of the tabs?",
        messageText: "The tabs could not be written (" + error + "). The text an SQL tab got since their last write is lost with the " + what + ".",
        confirmText: "Close the " + what,
        danger: 1,
    });
};

// The text of an SQL tab that is not written to a file (it may hold a password) is gone with its tab: true when there is
// none, or the person closes all the same
const confirmTextsNotKept = async function (what) {
    const texts = App.textsNotKept;
    if (texts.length == 0) return true;
    const titles = texts.map(function (text) { return text.title; });
    const reasons = Array.from(new Set(texts.map(function (text) { return TEXT_NOT_KEPT_REASONS[text.reason]; })));
    return Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Close without the text of " + titles.join(", ") + "?",
        messageText: "The other tabs come back when the connection is opened again, this text does not. " + reasons.join(" ") + " Copy it first if you need it.",
        confirmText: "Close the " + what,
        danger: 1,
    });
};

const onConnectionDeleted = async function (id) {
    App.passwords.delete(id);
    App.sshSecrets.delete(id);
    // WHY: its open would come late and make a deleted connection the open one
    if (isOpening(id)) dropOpening();
    if (App.notOpened && App.notOpened.id == id) App.notOpened = null;
    if (App.open && App.open.connection.id == id) await closeConnection(true);
    else paintConnectionState();
    await loadConnections();
};

// *** REFRESH, THE STATUS, THE KEYS

const refreshAll = function () {
    if (!App.open) return;
    endStatusError();
    App.tablesOf.clear();
    loadDatabases();
    if (App.activeTab) App.activeTab.view.refresh();
};

// tone: "", "success", "warn", "error", "info". ms: the message goes back to the lasting one after it
const setStatus = function (text, tone = "", ms = 0) {
    // WHY: an error stays until something comes after it. Without this the error of the first try came back after "Saved"
    if (ms > 0) endStatusError();
    else App.statusError = (tone == "error") ? text : "";
    App.statusBar.setMessageText(text, tone, ms);
};

// The error that stays in the status bar is over: the bar says the connection again. text: only when it is that error
const endStatusError = function (text = App.statusError) {
    if (App.statusError && App.statusError == text) showConnectionText();
};

const setNumbers = function (text) {
    App.statusBar.setItemText("numbers", text);
};

// An error of the server or of the app: in the status bar (a long one also in a dialog)
const SHORT_ERROR_LENGTH = 90;
const showError = function (error) {
    const text = String(error);
    setStatus(text, "error");
    if (text.length > SHORT_ERROR_LENGTH) Dialog.alert({ styleName: STYLE_NAME, titleText: "Error", messageText: text });
};

// The error of the list on the left. WHY not a window over an open one: with the server away Refresh asks "Let the
// changes go?", and the error of the list that is read at the same time covered the question
const showListError = function (error) {
    if (Dialog.getTop()) setStatus(String(error), "error");
    else showError(error);
};

// ⌘ on a Mac, Ctrl on the others
const isModKey = function (event) {
    return IS_MAC ? event.metaKey : event.ctrlKey;
};

const onShortcutKey = function (event) {
    const tab = App.activeTab;
    // WHY: with Caps Lock the key is "S"
    const letter = event.key.toLowerCase();
    // WHY: an open window waits for its own answer. A second ⌘↵ under "Change every row?" asked once more, and two yeses
    // ran the UPDATE twice; a ⌘S under the value window read the rows again, and its text could not be applied
    const isInWindow = (Dialog.getTop() != null);
    if (event.key == "F5" || (isModKey(event) && letter == "r")) {
        event.preventDefault();
        if (!isInWindow) refreshAll();
        return;
    }
    if (!isModKey(event)) return;
    // WHY only in the app: a browser zooms the page by itself with the same keys
    if (Backend.isInApp() && SettingsDialog.changeTextSizeByKey(event.key)) {
        event.preventDefault();
        return;
    }
    if (isInWindow) {
        // WHY: the webview of Windows saves the page with it
        if (letter == "s") event.preventDefault();
        return;
    }
    if (event.key == ",") {
        event.preventDefault();
        SettingsDialog.open();
        return;
    }
    if (event.key == "Enter" && tab && tab.kind == "query") {
        if (isInFindBar(tab.view.editor, event.target)) return;
        event.preventDefault();
        event.stopPropagation();
        // WHY not the repeats of a held key: each one after a short run would run the statement again
        if (!event.repeat) runActiveQuery();
        return;
    }
    if (letter == "s" && tab && tab.kind == "table") {
        event.preventDefault();
        tab.view.save();
        return;
    }
    if (tab && tab.kind == "table" && isUndoKey(event) && !isWritingText(event.target)) {
        event.preventDefault();
        if (letter == "z" && !event.shiftKey) TableUndo.undo(tab.view);
        else TableUndo.redo(tab.view);
        return;
    }
    if (letter == "t") {
        event.preventDefault();
        openQueryTab();
    }
};

// ⌘Z, ⇧⌘Z; Ctrl+Y too where the system has it
const isUndoKey = function (event) {
    return event.key.toLowerCase() == "z" || (event.key == "y" && !IS_MAC);
};

// true: the key belongs to a field or to a dialog, not to the grid
const isWritingText = function (elem) {
    if (elem.closest && elem.closest("input, textarea, [contenteditable='true'], [role='dialog']")) return true;
    return false;
};

// true: the key belongs to the bar of find and replace of an editor, where ⌘↵ changes every found text
const isInFindBar = function (editor, elem) {
    return Boolean(editor && editor.findBar) && editor.findBar.elem.contains(elem);
};

const runActiveQuery = function () {
    if (App.activeTab && App.activeTab.kind == "query") App.activeTab.view.run();
};

const stopActiveQuery = function () {
    if (App.activeTab && App.activeTab.kind == "query") App.activeTab.view.stop();
};

// 1284 -> "1,284"
const formatCount = function (number) {
    return Number(number).toLocaleString("en-US");
};
