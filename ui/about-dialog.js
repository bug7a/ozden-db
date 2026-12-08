/* Bismillah */

/*

about-dialog.js - Ozden DB v0.4

ABOUT: the name and the version of the app, what it is made with (basic.js, OzdenUI, OzdenUI for Tauri, the OzdenUI
skill, Tauri and Rust), its author, the AI that wrote the code with him (Claude Code), its source code and the
licenses of its parts. A row opens its address in the browser of the system (Backend.openLink: only the addresses
capabilities/default.json allows); Licenses opens THIRD-PARTY-NOTICES.txt of the package in a window of the app (no
network). A text longer than its row ends with "...", and slides to its end under the mouse (ScrollingText).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const ABOUT = { width: 520, logoSize: 56, gap: 14, nameWidth: 150, rowPadding: [10, 7], rowRound: 6, titleSize: 18 };
const MADE_WITH = [
    { name: "basic.js", text: "The window in plain JavaScript, no build step", url: "https://bug7a.github.io/basic.js/" },
    { name: "OzdenUI", text: "Its components, in their minimal look", url: "https://bug7a.github.io/js-components/" },
    { name: "OzdenUI for Tauri", text: "The template of a desktop app like this one", url: "https://bug7a.github.io/ozdenui-tauri-template/" },
    { name: "OzdenUI skill", text: "Teaches an AI coding tool to build with OzdenUI", url: "https://github.com/bug7a/ozdenui-skills" },
    { name: "Tauri and Rust", text: "The desktop app and the work with the database", url: "https://tauri.app/" },
];
const ABOUT_AUTHOR = { name: "Buğra Özden", text: "The author · bug7a.github.io", url: "https://bug7a.github.io/" };
const ABOUT_AI = { name: "Claude Code", text: "The AI of Anthropic that wrote the code with the author", url: "https://claude.com/product/claude-code" };
const ABOUT_SOURCE = { name: "Source code", text: "github.com/bug7a/ozden-db", url: "https://github.com/bug7a/ozden-db" };
const ABOUT_LICENSES = { name: "Licenses", text: "The open source parts and their licenses", open: function () { AboutDialog.openLicenses(); } };

const AboutDialog = {};
AboutDialog.linkRows = []; // The rows of the open dialog (the window check reads them)

AboutDialog.open = async function () {
    const version = await Backend.appVersion().catch(function () { return ""; });
    return Dialog({
        styleName: STYLE_NAME,
        width: ABOUT.width,
        titleText: "About Ozden DB",
        content: function () { AboutDialog.createContent(version); },
        buttons: [{ key: "close", text: "Close", type: "primary" }],
    });
};

AboutDialog.createContent = function (version) {

    AboutDialog.linkRows = [];

    // GROUP: The app
    HGroup({ width: "100%", height: "auto", align: "left center", gap: ABOUT.gap, clipContent: 0 });
        const logo = Icon({ width: ABOUT.logoSize, height: ABOUT.logoSize, shrink: 0 });
        logo.load("images/logo.png");
        VGroup({ width: "auto", height: "auto", grow: 1, align: "left top", gap: 2 });
            Label({ text: "Ozden DB", fontSize: ABOUT.titleSize, fontFamily: "opensans-bold", textColor: COLORS.text });
            Label({ text: (version ? "Version " + version + " · " : "") + "Free and open source (Apache 2.0)", fontSize: SIZE.small, textColor: COLORS.softText });
            Label({ text: "A small editor of MySQL, PostgreSQL and SQLite databases.", fontSize: SIZE.text, textColor: COLORS.text });
        endGroup();
    endGroup();

    // GROUP: What it is made with
    VGroup({ width: "100%", height: "auto", align: "left top", gap: 0, clipContent: 0 });
        Label({ text: "Made with", fontSize: SIZE.small, textColor: COLORS.softText, padding: [ABOUT.rowPadding[0], 6] });
        MADE_WITH.forEach(function (item) { AboutDialog.createLinkRow(item); });
    endGroup();

    // GROUP: Who made it, and its code
    VGroup({ width: "100%", height: "auto", align: "left top", gap: 0, clipContent: 0 });
        const line = Box({ width: "100%", height: SIZE.line, color: COLORS.line });
        line.css = { marginBottom: "6px" };
        AboutDialog.createLinkRow(ABOUT_AUTHOR);
        AboutDialog.createLinkRow(ABOUT_AI);
        AboutDialog.createLinkRow(ABOUT_SOURCE);
        AboutDialog.createLinkRow(ABOUT_LICENSES);
    endGroup();

};

// GROUP: A row that opens its address in the browser of the system ({ name, text, url }), or a window of the app
// ({ name, text, open })
AboutDialog.createLinkRow = function (item) {
    const open = item.open || function () { AboutDialog.openLink(item.url); };
    const row = HGroup({ width: "100%", height: "auto", align: "left center", gap: ABOUT.gap, padding: ABOUT.rowPadding, clipContent: 0 });
    row.round = ABOUT.rowRound;
    row.clickable = 1;
    row.cursor = "pointer";
    row.role = "link";
    row.tabIndex = 0;
    row.aria = { label: item.url ? item.name + ": " + item.url : item.name };
        Label({ text: item.name, width: ABOUT.nameWidth, fontSize: SIZE.text, fontFamily: "opensans-bold", textColor: COLORS.text, shrink: 0 });
        // WHY width 1 and grow: the text takes the room the name and the arrow leave, never the width of its text
        row.textBox = ScrollingText({ width: 1, grow: 1, labelText: item.text, mode: "hover", style: { label: { fontSize: SIZE.small, textColor: COLORS.softText } } });
        const arrow = Icon({ width: SIZE.iconSize, height: SIZE.iconSize, shrink: 0 });
        arrow.load(lineIcon(item.url ? "external" : "chevronRight", COLORS.icon));
    endGroup();
    row.on("click", open);
    row.on("keydown", function (self, event) {
        if (event.key != "Enter" && event.key != " ") return;
        event.preventDefault();
        open();
    });
    row.onHoverChange(function (self, isOver) { row.color = isOver ? COLORS.hover : "transparent"; });
    row.item = item;
    AboutDialog.linkRows.push(row);
    return row;
};

AboutDialog.openLink = function (url) {
    Backend.openLink(url).catch(showError);
};

// The licenses of the parts of the app, over the About dialog: the file every package carries, only to read and copy
AboutDialog.openLicenses = async function () {
    try {
        const text = await Backend.thirdPartyNotices();
        return ValueDialog.open({ titleText: "Licenses", fieldName: "The licenses of the parts of Ozden DB", value: text, note: "THIRD-PARTY-NOTICES.txt, in the folder of the app." });
    } catch (error) {
        showError(error);
    }
};
