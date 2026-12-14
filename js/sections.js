/* Bismillah */

/*

sections.js - the website of Ozden DB v0.3

THE SECTIONS OF THE PAGE, from the top: the hero with the live demo, what it does, your data, the downloads, what
it is made with, the footer. Every one is built with the helpers of site.js and the OzdenUI components in their
minimalDark look: SmartButton, Tabs and PageControl, Tooltip, CodeEditor; the views (the cards, the lists) are plain
basic.js objects.
- THE DEMO is the page of the app (ui/index.html?dark, from SITE_CONFIG.demoFolder) in an iframe: its sample answers
  (ui/sample.js), nothing sent. It waits for a click before it takes the mouse and the wheel, so the page scrolls over it. On a narrow
  window it is a picture of the app, made smaller.

Started Date: December 2026
Webpage: https://bug7a.github.io/ozden-db/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const HERO = { logo: 72, gap: 18, demoSpace: 56, leadWidth: 620, spaces: [64, 40] };

const DEMO = {
    height: 620,
    smallestWidth: 960, // a narrower frame shows the app at this width, made smaller
    page: "index.html?dark",
    chipHeight: 32,
    tryMs: 100, // the demo is asked this often whether its connection is open
    tries: 80,
    // The first steps of the demo: the tables of shop in the tree, the rows of customers in a tab
    firstSteps: "App.tree.expand(databaseKey('shop')); openTableTab('shop', 'customers');",
    // The three connections of the sample (ui/sample.js) and the database of each that holds the tables of shop
    kinds: [
        { key: "mysql", text: "MySQL", connection: "c1", database: "shop" },
        { key: "postgres", text: "PostgreSQL", connection: "c2", database: "public" },
        { key: "sqlite", text: "SQLite", connection: "c3", database: "main" },
    ],
};

const WHY = { minWidth: 220, gap: [32, 24], iconSize: 20 }; // four in a line on a wide window
const FEATURE = { minWidth: 280, gap: [32, 40], iconSize: 20, titleSize: 15, textSize: 14 };
const SAFETY = { minWidth: 400, gap: [40, 28], iconSize: 20 };
const MADE = { nameWidth: 190, rowPadding: [12, 10], round: 6, arrowSize: 14 };
const BUILD = { lines: 5, lineHeight: 20, paddingY: 8 };
const COPIED_MS = 1500;
const DOWNLOAD = { motion: 0.2 }; // s: the files of another system fade in
const FOOTER = { space: 40, narrowSpace: 32, logo: 20 };

// *** THE HERO: the name, one sentence, the downloads, the demo

Site.createHero = function () {
    const hero = Site.startSection("top", 0, HERO.spaces);
    hero.gap = HERO.demoSpace;

        VGroup({ width: "100%", height: "auto", align: "center top", gap: HERO.gap, clipContent: 0 });

            const logo = Icon({ width: HERO.logo, height: HERO.logo, alt: "The logo of Ozden DB: a database, one of its layers yellow" });
            logo.load(SITE_LOGO);

            const title = Label({ width: "100%", text: TX.hero.title, bold: 1, textColor: SITE_COLORS.text, textAlign: "center", css: { textWrap: "balance", letterSpacing: "-0.5px" } });
            title.role = "heading";
            title.aria = { level: 1 };

            const lead = Label({ width: "100%", text: TX.hero.text, textColor: SITE_COLORS.softText, textAlign: "center", lineHeight: SITE_TYPE.lineHeight, css: { maxWidth: HERO.leadWidth + "px", textWrap: "balance" } });

            HGroup({ width: "100%", height: "auto", align: "center center", gap: 10, wrap: 1, padding: [0, 6], clipContent: 0 });
                Site.createHeroDownload();
                Site.createLargeButton({ labelText: TX.hero.source, iconFile: siteIcon("external"), onClick: function () { Site.openURL(SITE_CONFIG.repositoryURL); } });
            endGroup();

            Label({ width: "100%", text: Site.fill(TX.hero.meta, { version: SITE_CONFIG.version }), fontSize: SITE_TYPE.small, textColor: SITE_COLORS.faintText, textAlign: "center", css: { textWrap: "balance" } });

        endGroup();

        Site.createWhy();
        Site.createDemo();

    Site.endSection();

    Site.onLayout(function (isNarrow) {
        title.fontSize = isNarrow ? SITE_TYPE.narrowHero : SITE_TYPE.hero;
        lead.fontSize = isNarrow ? SITE_TYPE.narrowLead : SITE_TYPE.lead;
    });
};

// The main button: the downloads of this computer (all of them on a phone, or when the system is not known)
Site.createHeroDownload = function () {
    const system = Site.system;
    const text = system ? Site.fill(TX.hero.downloadFor, { system: TX.download.systems[system] }) : TX.hero.download;
    return Site.createLargeButton({
        tone: INK_TONE,
        labelText: text,
        iconFile: siteIcon("download"),
        onClick: function () { Site.showDownloads(system || Site.downloadTabs.value); },
    });
};

// *** WHY OZDEN DB: its two differences at the first look, the size and the care for the data

Site.createWhy = function () {
    const why = Site.startGrid(WHY.minWidth, WHY.gap);
    why.role = "list";
    why.aria = { label: TX.why.label };
        TX.why.items.forEach(Site.createWhyItem);
    endGroup();
    return why;
};

// GROUP: an icon at the left of a name and its sentence
Site.createWhyItem = function (item) {
    const row = HGroup({ width: "auto", height: "auto", align: "left top", gap: 12, clipContent: 0 });
    row.role = "listitem";
        const icon = Icon({ width: WHY.iconSize, height: WHY.iconSize, alt: "", shrink: 0 });
        icon.load(siteIcon(item.icon, SITE_COLORS.icon, 1.8));
        VGroup({ width: 1, height: "auto", grow: 1, align: "left top", gap: 4, clipContent: 0 });
            Label({ width: "100%", text: item.title, fontSize: FEATURE.titleSize, bold: 1, textColor: SITE_COLORS.text });
            Label({ width: "100%", text: item.text, fontSize: FEATURE.textSize, textColor: SITE_COLORS.softText, lineHeight: SITE_TYPE.lineHeight });
        endGroup();
    endGroup();
    return row;
};

// *** THE DEMO: the window of the app in the page

Site.createDemo = function () {
    const demo = { isActive: false };
    const appPage = SITE_CONFIG.demoFolder + DEMO.page;

    VGroup({ width: "100%", height: "auto", align: "left top", gap: 12, clipContent: 0 });

        HGroup({ width: "100%", height: "auto", align: "left center", gap: [16, 8], wrap: 1, clipContent: 0 });
            HGroup({ width: "auto", height: 28, align: "left center", gap: 8, clipContent: 0 });
                Box({ width: 7, height: 7, round: 4, color: SITE_COLORS.ok }); // the dot of a connection, as in the status bar
                Site.createEyebrow(TX.demo.label);
            endGroup();
            // The kind of database of the demo: the same tables of the shop on each
            demo.kindTabs = Tabs({
                width: "auto",
                styleName: SITE_STYLE,
                variant: "pill",
                tabs: DEMO.kinds.map(function (kind) { return { key: kind.key, text: kind.text }; }),
                value: DEMO.kinds[0].key,
                ariaLabel: TX.demo.kinds,
                onChange: function (self) { Site.showDemoKind(demo, self.value); },
            });
            Box({ width: 1, height: 1, grow: 1, color: "transparent" });
            demo.btnOpen = Site.createQuietButton(TX.demo.open, "external", function () { Site.openURL(appPage); });
        endGroup();

        demo.frameBox = startBox({ width: "100%", height: DEMO.height, color: SITE_COLORS.ground, border: 1, borderColor: SITE_COLORS.line, round: 8, clipContent: 1 });
            demo.frame = Site.createDemoFrame(demo.frameBox, appPage);
            demo.cover = Site.createDemoCover(demo);
        endBox();

        demo.note = Site.createParagraph(TX.demo.note, SITE_TYPE.small);

    endGroup();

    demo.frame.addEventListener("load", function () { Site.openDemoTable(demo); });
    Site.onLayout(function (isNarrow) { Site.fitDemo(demo, isNarrow); });
    return demo;
};

// WHY an element made directly: basic.js has no frame of a page. It takes no mouse until the cover is clicked.
Site.createDemoFrame = function (box, appPage) {
    const frame = document.createElement("iframe");
    frame.src = appPage;
    frame.title = "Ozden DB: " + TX.demo.label;
    frame.style.position = "absolute";
    frame.style.left = "0px";
    frame.style.top = "0px";
    frame.style.border = "0";
    frame.style.transformOrigin = "0 0";
    frame.style.pointerEvents = "none";
    box.elem.appendChild(frame);
    return frame;
};

// GROUP: over the demo until a click: "Click to try it" at its bottom
Site.createDemoCover = function (demo) {
    const cover = VGroup({ left: 0, top: 0, width: "100%", height: "100%", align: "center bottom", padding: 20, clipContent: 0 });
    cover.cursor = "pointer";
    cover.role = "button";
    cover.tabIndex = 0;
    cover.aria = { label: TX.demo.click };

        demo.chip = HGroup({ width: "auto", height: DEMO.chipHeight, align: "center center", gap: 8, padding: [12, 0], color: SITE_COLORS.ground, border: 1, borderColor: SITE_COLORS.line, round: 4, clipContent: 0 });
            const icon = Icon({ width: 14, height: 14, alt: "" });
            icon.load(siteIcon("pointer", SITE_COLORS.icon));
            Label({ text: TX.demo.click, fontSize: SITE_TYPE.small, textColor: SITE_COLORS.text });
        endGroup();

    endGroup();

    cover.on("click", function () { Site.startDemo(demo); });
    cover.on("keydown", function (self, event) {
        if (event.key == "Enter" || event.key == " ") Site.startDemo(demo);
    });
    cover.onHoverChange(function (self, isOver) { demo.chip.borderColor = isOver ? SITE_COLORS.text : SITE_COLORS.line; });
    return cover;
};

// The click on the cover: from now on the mouse and the keys go to the app
Site.startDemo = function (demo) {
    if (Site.isNarrow) return;
    demo.isActive = true;
    demo.frame.style.pointerEvents = "auto";
    demo.cover.visible = 0;
    demo.frame.contentWindow.focus();
};

// The frame is as wide as its place, or the app at its smallest width made smaller (then only a picture)
Site.fitDemo = function (demo, isNarrow) {
    const width = demo.frameBox.elem.clientWidth;
    const scale = Math.min(1, width / DEMO.smallestWidth);
    demo.frame.style.width = Math.max(width, DEMO.smallestWidth) + "px";
    demo.frame.style.height = DEMO.height + "px";
    demo.frame.style.transform = (scale < 1) ? "scale(" + scale + ")" : "none";
    const borders = demo.frameBox.elem.offsetHeight - demo.frameBox.elem.clientHeight;
    demo.frameBox.height = Math.round(DEMO.height * scale) + borders;

    const isActive = demo.isActive && !isNarrow;
    demo.frame.style.pointerEvents = isActive ? "auto" : "none";
    demo.cover.visible = isActive ? 0 : 1;
    demo.cover.clickable = isNarrow ? 0 : 1;
    demo.chip.visible = isNarrow ? 0 : 1;
    demo.btnOpen.visible = isNarrow ? 0 : 1;
    demo.note.text = isNarrow ? TX.demo.note + " " + TX.demo.narrow : TX.demo.note;
};

// The demo opens a table of the sample, as a person would: the tree of shop, then its customers
Site.openDemoTable = function (demo) {
    let tries = 0;
    const stop = demo.frameBox.every(DEMO.tryMs, function () {
        tries++;
        const isOpen = Site.runInDemo(demo, "typeof App == 'object' && App.open != null");
        if (!isOpen && tries < DEMO.tries) return;
        stop();
        if (isOpen) Site.runInDemo(demo, DEMO.firstSteps);
    });
};

// The connection of another kind in the demo, its customers in a tab (a change not saved there is asked about first)
Site.showDemoKind = function (demo, key) {
    const kind = DEMO.kinds.find(function (item) { return item.key == key; });
    const database = JSON.stringify(kind.database);
    Site.runInDemo(demo, "(async function () { await onConnectionChosen(" + JSON.stringify(kind.connection) + ");"
        + " if (!App.open || App.open.connection.id != " + JSON.stringify(kind.connection) + ") return;"
        + " App.tree.expand(databaseKey(" + database + ")); openTableTab(" + database + ", 'customers'); })()");
};

// WHY eval in the window of the demo: the functions of the app are consts of its scripts, not properties of its
//     window (the same origin lets the site call them). A failure leaves the demo at its first screen.
Site.runInDemo = function (demo, code) {
    try {
        return demo.frame.contentWindow.eval(code);
    } catch (error) {
        console.warn("The demo:", error);
        return false;
    }
};

// *** WHAT IT DOES

Site.createFeatures = function () {
    Site.startSection("features");
        Site.createHeading(TX.features.title, TX.features.intro);
        Site.startGrid(FEATURE.minWidth, FEATURE.gap);
            TX.features.items.forEach(Site.createFeature);
        endGroup();
    Site.endSection();
};

// GROUP: an icon, a name and two lines, under a quiet line
Site.createFeature = function (item) {
    const feature = VGroup({ width: "auto", height: "auto", align: "left top", gap: 10, clipContent: 0, css: { paddingTop: "18px" } });
    feature.border = [0, 1, 0, 0];
    feature.borderColor = SITE_COLORS.quietLine;

        const icon = Icon({ width: FEATURE.iconSize, height: FEATURE.iconSize, alt: "" });
        icon.load(siteIcon(item.icon, SITE_COLORS.icon, 1.8));
        Label({ width: "100%", text: item.title, fontSize: FEATURE.titleSize, bold: 1, textColor: SITE_COLORS.text });
        Label({ width: "100%", text: item.text, fontSize: FEATURE.textSize, textColor: SITE_COLORS.softText, lineHeight: SITE_TYPE.lineHeight });

    endGroup();
    return feature;
};

// *** YOUR DATA COMES FIRST

Site.createDataSection = function () {
    Site.startSection("data");
        Site.createHeading(TX.data.title, TX.data.intro);
        Site.startGrid(SAFETY.minWidth, SAFETY.gap);
            TX.data.items.forEach(Site.createSafetyItem);
        endGroup();
        Site.createNote(TX.data.note);
    Site.endSection();
};

// GROUP: a check in the green of the app, its name and its sentence
Site.createSafetyItem = function (item) {
    const row = HGroup({ width: "auto", height: "auto", align: "left top", gap: 14, clipContent: 0 });
        const icon = Icon({ width: SAFETY.iconSize, height: SAFETY.iconSize, alt: "", shrink: 0 });
        icon.load(siteIcon("done", SITE_COLORS.ok, 1.8));
        VGroup({ width: 1, height: "auto", grow: 1, align: "left top", gap: 6, clipContent: 0 });
            Label({ width: "100%", text: item.title, fontSize: FEATURE.titleSize, bold: 1, textColor: SITE_COLORS.text });
            Label({ width: "100%", text: item.text, fontSize: FEATURE.textSize, textColor: SITE_COLORS.softText, lineHeight: SITE_TYPE.lineHeight });
        endGroup();
    endGroup();
    return row;
};

// GROUP: a sentence to keep in mind, in a frame, with the yellow of a changed cell
Site.createNote = function (text) {
    const note = HGroup({ width: "100%", height: "auto", align: "left top", gap: 12, padding: [16, 14], border: 1, borderColor: SITE_COLORS.line, round: 6, clipContent: 0 });
        const icon = Icon({ width: SAFETY.iconSize, height: SAFETY.iconSize, alt: "", shrink: 0 });
        icon.load(siteIcon("alert", SITE_COLORS.changed, 1.8));
        Label({ width: 1, grow: 1, text: text, fontSize: FEATURE.textSize, textColor: SITE_COLORS.text, lineHeight: SITE_TYPE.lineHeight });
    endGroup();
    return note;
};

// *** DOWNLOAD: a tab for each system, its files and its note; the build from the source

Site.createDownloads = function () {
    Site.startSection("download");
        Site.createHeading(TX.download.title, Site.fill(TX.download.intro, { version: SITE_CONFIG.version }), TX.download.servers);

        const firstSystem = Site.system || SITE_CONFIG.systems[0];
        VGroup({ width: "100%", height: "auto", align: "left top", gap: 20, clipContent: 0 });
            Site.downloadTabs = Tabs({
                width: "100%",
                styleName: SITE_STYLE,
                tabs: SITE_CONFIG.systems.map(function (system) { return { key: system, text: TX.download.systems[system] }; }),
                value: firstSystem,
                ariaLabel: TX.download.title,
                onChange: function (self) { Site.downloadPages.open(self.value); },
            });
            // The pages under the tabs: as high as the open one, no swipe (the tabs change them)
            Site.downloadPages = PageControl({ width: "100%", height: "auto", transition: "fade", motion: DOWNLOAD.motion, swipe: 0, keyboard: 0, pages: SITE_CONFIG.systems, value: firstSystem, ariaLabel: TX.download.title });
            SITE_CONFIG.systems.forEach(function (system) {
                Site.downloadPages.startPage(system);
                    Site.createSystemPanel(system);
                Site.downloadPages.endPage();
            });
            Site.createTextLink(TX.download.sample, SITE_CONFIG.releasesURL + "/download/v" + SITE_CONFIG.version + "/sample-shop.sqlite");
            Site.createTextLink(TX.download.allVersions, SITE_CONFIG.releasesURL);
        endGroup();

        Site.createSourceBuild();
    Site.endSection();
};

// GROUP: the files of a system (the first one is the main button; on a system with a store the store is) and what the
//     system asks the first time
Site.createSystemPanel = function (system) {
    const hasStore = Boolean(SITE_CONFIG.storeURLs[system]);
    const panel = VGroup({ width: "100%", height: "auto", align: "left top", gap: 16, clipContent: 0 });
        HGroup({ width: "100%", height: "auto", align: "left center", gap: 10, wrap: 1, clipContent: 0 });
            if (hasStore) Site.createStoreButton(system);
            SITE_CONFIG.downloads[system].forEach(function (file, index) { Site.createFileButton(file, index == 0 && !hasStore); });
        endGroup();
        Site.createParagraph(TX.download.notes[system], SITE_TYPE.small);
    endGroup();
    return panel;
};

Site.createStoreButton = function (system) {
    return Site.createLargeButton({
        tone: INK_TONE,
        labelText: TX.download.stores[system],
        iconFile: siteIcon("external"),
        onClick: function () { Site.openURL(SITE_CONFIG.storeURLs[system]); },
    });
};

Site.createFileButton = function (file, isMain) {
    const name = TX.download.files[file.key];
    const type = file.type ? " (" + file.type + ")" : "";
    const url = SITE_CONFIG.releasesURL + "/download/v" + SITE_CONFIG.version + "/" + Site.fill(file.file, { version: SITE_CONFIG.version });
    return Site.createLargeButton({
        tone: isMain ? INK_TONE : "",
        labelText: name + type + " · " + file.size,
        iconFile: siteIcon("download"),
        onClick: function () { basic.go(url); },
    });
};

// The tab of a system, then the section in view
Site.showDownloads = function (system) {
    Site.downloadTabs.setValue(system);
    Site.scrollToSection("download");
};

// GROUP: the commands of a build from the source, in the code editor of the app (read only)
Site.createSourceBuild = function () {
    const commands = [
        "git clone " + SITE_CONFIG.repositoryURL + ".git",
        "cd ozden-db",
        'cargo install tauri-cli --version "^2"',
        TX.download.sourceComment,
        "cargo tauri build",
    ].join("\n");

    VGroup({ width: "100%", height: "auto", align: "left top", gap: 12, clipContent: 0, css: { marginTop: "12px" } });

        HGroup({ width: "100%", height: "auto", align: "left center", gap: 8, clipContent: 0 });
            Label({ width: 1, grow: 1, text: TX.download.sourceTitle, fontSize: SITE_TYPE.lead, bold: 1, textColor: SITE_COLORS.text });
            const btnCopy = SmartButton({ styleName: SITE_STYLE, labelText: "", iconFile: siteIcon("copy"), ariaLabel: TX.download.copy });
            btnCopy.tooltip = Tooltip({ target: btnCopy, hintText: TX.download.copy, hintPosition: "top", styleName: SITE_STYLE });
        endGroup();

        Site.createParagraph(TX.download.sourceText, SITE_TYPE.small);

        CodeEditor({
            width: "100%",
            height: BUILD.lines * BUILD.lineHeight + BUILD.paddingY * 2 + 2,
            value: commands,
            language: "bash",
            readOnly: 1,
            showLineNumbers: 0,
            styleName: SITE_STYLE,
            ariaLabel: TX.download.sourceTitle,
        });

    endGroup();

    btnCopy.on("click", function () { Site.copyCommands(btnCopy, commands); });
};

Site.copyCommands = function (button, commands) {
    navigator.clipboard.writeText(commands).then(function () {
        button.tooltip.hideHint();
        const bubble = Tooltip.show(button, TX.download.copied, Tooltip.looks.minimalDark, "top");
        button.after(COPIED_MS, function () { bubble.remove(); });
    }).catch(function (error) { console.warn("Copy:", error); });
};

// *** MADE WITH: the same list as About of the app

Site.createMadeWith = function () {
    Site.startSection("made");
        Site.createHeading(TX.made.title, TX.made.intro);
        VGroup({ width: "100%", height: "auto", align: "left top", gap: 2, clipContent: 0 });
            TX.made.items.forEach(function (item, index) { Site.createMadeWithRow(item, SITE_CONFIG.madeWithURLs[index]); });
        endGroup();
    Site.endSection();
};

// GROUP: a row that opens its address (the name above its sentence on a narrow window)
Site.createMadeWithRow = function (item, url) {
    const row = HGroup({ width: "100%", height: "auto", align: "left center", gap: [16, 4], wrap: 1, padding: MADE.rowPadding, round: MADE.round, clipContent: 0 });
    Site.makeLink(row, url, item.name + ": " + url);

        const name = Label({ text: item.name, fontSize: FEATURE.titleSize, bold: 1, textColor: SITE_COLORS.text, shrink: 0 });
        Label({ width: 1, grow: 1, text: item.text, fontSize: FEATURE.textSize, textColor: SITE_COLORS.softText, lineHeight: SITE_TYPE.lineHeight });
        const arrow = Icon({ width: MADE.arrowSize, height: MADE.arrowSize, alt: "", shrink: 0 });
        arrow.load(siteIcon("external", SITE_COLORS.icon));

    endGroup();

    row.onHoverChange(function (self, isOver) { row.color = isOver ? SITE_COLORS.hover : "transparent"; });
    Site.onLayout(function (isNarrow) { name.width = isNarrow ? "100%" : MADE.nameWidth; });
    return row;
};

// *** THE FOOTER: the name, the author, the AI that wrote the code with him, the license, the source

Site.createFooter = function () {
    const footer = VGroup({ width: "100%", height: "auto", align: "center top", clipContent: 0 });
    const inner = VGroup({ width: "100%", height: "auto", align: "left top", gap: 14, clipContent: 0 });
    inner.css = { maxWidth: SITE_SIZE.contentWidth + "px" };
    inner.border = [0, 1, 0, 0];
    inner.borderColor = SITE_COLORS.quietLine;

        HGroup({ width: "100%", height: "auto", align: "left center", gap: 10, clipContent: 0 });
            const logo = Icon({ width: FOOTER.logo, height: FOOTER.logo, alt: "" });
            logo.load(SITE_LOGO);
            Label({ text: "Ozden DB", fontSize: SITE_TYPE.body, bold: 1, textColor: SITE_COLORS.text });
            Label({ text: SITE_CONFIG.version, fontSize: SITE_TYPE.small, textColor: SITE_COLORS.faintText });
        endGroup();

        HGroup({ width: "100%", height: "auto", align: "left center", gap: [20, 6], wrap: 1, clipContent: 0 });
            Site.createTextLink(TX.footer.author, SITE_CONFIG.authorURL);
            Site.createTextLink(TX.footer.ai, SITE_CONFIG.claudeCodeURL);
            Site.createTextLink(TX.footer.license, SITE_CONFIG.licenseURL);
            Site.createTextLink(TX.footer.source, SITE_CONFIG.repositoryURL);
        endGroup();

    endGroup();
    endGroup();

    Site.onLayout(function (isNarrow) {
        footer.padding = [isNarrow ? SITE_SIZE.narrowSide : SITE_SIZE.side, 0];
        inner.padding = [0, isNarrow ? FOOTER.narrowSpace : FOOTER.space];
    });
    return footer;
};
