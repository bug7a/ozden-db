/* Bismillah */

/*

site.js - the website of Ozden DB v0.3

THE PAGE OF THE APP, dark and in the minimal look of OzdenUI: the same basic.js and the same components.min.js as
the window of the app (index.html loads them from ../ui/), with the minimalDark packages and the colors of the dark
window (ui/app.js). The sections: sections.js. The texts: texts.js (?lang=tr: Turkish).
- The header stays at the top; the rest scrolls in Site.pageBox, with the ScrollBar of basic.js.
- The demo is the app itself (ui/index.html, its sample answers): see Site.createDemo in sections.js.
- A narrow window (under SITE_SIZE.narrowWidth): one column, smaller titles, the demo only a picture.

Started Date: December 2026
Webpage: https://bug7a.github.io/ozden-db/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

// *** THE SETTINGS

const SITE_CONFIG = {
    version: "0.3.0",
    repositoryURL: "https://github.com/bug7a/ozden-db",
    releasesURL: "https://github.com/bug7a/ozden-db/releases",
    licenseURL: "https://github.com/bug7a/ozden-db/blob/main/LICENSE",
    authorURL: "https://bug7a.github.io/",
    claudeCodeURL: "https://claude.com/product/claude-code",
    // The files of a release (the names tauri-action gives them; the sizes of v0.3.0). A new version: the version,
    // then the sizes from `gh release view vX.Y.Z --json assets`.
    downloads: {
        mac: [
            { key: "macArm", type: ".dmg", file: "Ozden.DB_{version}_aarch64.dmg", size: "4.3 MB" },
            { key: "macIntel", type: ".dmg", file: "Ozden.DB_{version}_x64.dmg", size: "4.7 MB" },
        ],
        windows: [
            { key: "windowsSetup", type: ".exe", file: "Ozden.DB_{version}_x64-setup.exe", size: "3.2 MB" },
            { key: "windowsMsi", type: ".msi", file: "Ozden.DB_{version}_x64_en-US.msi", size: "4.2 MB" },
        ],
        linux: [
            { key: "linuxDeb", type: ".deb", file: "Ozden.DB_{version}_amd64.deb", size: "5.1 MB" },
            { key: "linuxRpm", type: ".rpm", file: "Ozden.DB-{version}-1.x86_64.rpm", size: "5.1 MB" },
            { key: "linuxAppImage", type: "", file: "Ozden.DB_{version}_amd64.AppImage", size: "83 MB" },
        ],
    },
    systems: ["mac", "windows", "linux"],
    // The addresses of SITE_TEXTS.made.items, in the same order (the same list as About of the app)
    madeWithURLs: [
        "https://bug7a.github.io/basic.js/",
        "https://bug7a.github.io/js-components/",
        "https://bug7a.github.io/ozdenui-tauri-template/",
        "https://github.com/bug7a/ozdenui-skills",
        "https://tauri.app/",
    ],
};

const SITE_LANGUAGE = (new URLSearchParams(location.search).get("lang") == "tr") ? "tr" : "en";
const TX = SITE_TEXTS[SITE_LANGUAGE];

// *** THE LOOK: the dark window of the app (DARK_COLORS of ui/app.js) and the minimalDark packages

const SITE_STYLE = "minimalDark";
const INK_TONE = "inkDark"; // the main action of the minimal theme: its only filled button

const SITE_COLORS = {
    ground: "#1A1A19",
    text: White(0.88),
    softText: White(0.55),
    faintText: White(0.42),
    line: White(0.18),
    quietLine: White(0.08), // between the sections: quieter than the lines of the controls
    hover: White(0.07),
    icon: "#989897",
    ok: "#7FE3B5",
    changed: "#F1C74A", // the yellow of a changed cell (the middle layer of the logo)
    scrollBar: "#CFCFCD", // the bar of ScrollArea minimalDark
};

const SITE_SIZE = {
    contentWidth: 1040,
    side: 24,
    narrowSide: 16,
    narrowWidth: 720, // a narrower window: one column, smaller titles, the demo only a picture
    header: 52,
    sectionSpace: 88,
    narrowSectionSpace: 56,
    textWidth: 640, // the longest line of a paragraph
    sectionGap: 36, // between the heading of a section and its parts
    logo: 24,
    icon: 20,
};

const SITE_TYPE = {
    hero: 48,
    narrowHero: 32,
    title: 28,
    narrowTitle: 22,
    lead: 18,
    narrowLead: 16,
    body: 15,
    small: 13,
    eyebrow: 12,
    lineHeight: "1.6", // WHY a text: a number of basic.js is in px
};

const CODE_FONT = 'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace';

const LARGE_BUTTON = { height: 36, padding: 14, gap: 8, fontSize: 14, iconSize: 16 };

// *** THE ICONS (24 x 24 lines, as in ui/app.js): a button takes them dark, its dark package turns them white

const SITE_ICON_PATHS = {
    database: '<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5"/><path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>',
    server: '<rect x="3" y="4" width="18" height="7" rx="1.5"/><rect x="3" y="13" width="18" height="7" rx="1.5"/><path d="M7 7.5h.01M7 16.5h.01"/>',
    table: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M9 10v10"/>',
    columns: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M15 4v16"/>',
    query: '<path d="m8 8-4 4 4 4M16 8l4 4-4 4"/>',
    edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="m13.5 6.5 4 4"/>',
    lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
    link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
    swap: '<path d="M7 4v14M3 14l4 4 4-4M17 20V6M13 10l4-4 4 4"/>',
    history: '<path d="M3.5 12a8.5 8.5 0 1 0 2.5-6L3.5 8.5"/><path d="M3.5 3.5v5h5"/><path d="M12 7.5V12l3 2"/>',
    done: '<circle cx="12" cy="12" r="9"/><path d="m8 12 3 3 5-6"/>',
    alert: '<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5.5M12 16.5v.01"/>',
    download: '<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>',
    external: '<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/>',
    pointer: '<path d="m5 3 14 7-6 2-2 6z"/>',
};
const SITE_BUTTON_ICON_COLOR = "#1F1F1F";

const siteIcon = function (name, color = SITE_BUTTON_ICON_COLOR, strokeWidth = 2) {
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="' + color + '" stroke-width="' + strokeWidth + '" stroke-linecap="round" stroke-linejoin="round">' + SITE_ICON_PATHS[name] + "<\/svg>";
    return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
};

// *** THE STATE OF THE PAGE

const Site = {
    // WHY from the address of the components: the site loads the files of the app itself ("../ui/" in the
    //     repository; a published copy can put them elsewhere), and the demo is the page of the app next to them
    appFolder: document.querySelector('script[src$="comp/components.min.js"]').getAttribute("src").replace("comp/components.min.js", ""),
    system: "", // "mac", "windows", "linux" or "" (a phone, or not known)
    isNarrow: false,
    sections: {}, // key -> the group of a section (the header scrolls to it)
    layoutFunctions: [], // func(isNarrow), run at the start and when the window changes its size
    pageBox: null,
    header: null,
};

// *** THE HELPERS

// A text of SITE_TEXTS with its {names} filled
Site.fill = function (text, values) {
    return Object.keys(values).reduce(function (result, name) {
        return result.split("{" + name + "}").join(values[name]);
    }, text);
};

// The system of the computer, for the first download button ("" on a phone or a tablet: they get no app)
Site.detectSystem = function () {
    const platform = navigator.platform || "";
    if (/iPhone|iPad|iPod|Android|arm|aarch/i.test(platform)) return "";
    // WHY the touch points: an iPad says "MacIntel"
    if (/^Mac/i.test(platform)) return (navigator.maxTouchPoints > 1) ? "" : "mac";
    if (/^Win/i.test(platform)) return "windows";
    if (/Linux/i.test(platform)) return "linux";
    return "";
};

// func(isNarrow): the size of a part that changes with the window; it runs now, and again on every resize
Site.onLayout = function (func) {
    Site.layoutFunctions.push(func);
    func(Site.isNarrow);
};

Site.layout = function () {
    Site.isNarrow = (page.width < SITE_SIZE.narrowWidth);
    Site.pageBox.height = page.height - SITE_SIZE.header;
    Site.layoutFunctions.forEach(function (func) { func(Site.isNarrow); });
};

Site.openURL = function (url) {
    window.open(url, "_blank", "noopener");
};

// The object opens url in a new tab: a click, or Enter with the keyboard
Site.makeLink = function (obj, url, label) {
    obj.clickable = 1;
    obj.cursor = "pointer";
    obj.role = "link";
    obj.tabIndex = 0;
    obj.aria = { label: label };
    obj.on("click", function () { Site.openURL(url); });
    obj.on("keydown", function (self, event) {
        if (event.key == "Enter") Site.openURL(url);
    });
    return obj;
};

// A text that is a link: soft, and lighter under the mouse
Site.createTextLink = function (text, url, fontSize = SITE_TYPE.small) {
    const link = Label({ text: text, fontSize: fontSize, textColor: SITE_COLORS.softText });
    Site.makeLink(link, url, text);
    link.onHoverChange(function (self, isOver) {
        link.textColor = isOver ? SITE_COLORS.text : SITE_COLORS.softText;
        link.css = { textDecoration: isOver ? "underline" : "none" };
    });
    return link;
};

// A button of the minimal template, a little larger for a page that is read (Ex: the downloads)
Site.createLargeButton = function (params) {
    // WHY a new style object each time: a component fills the missing keys of its params into them
    const style = {
        layout: { padding: [LARGE_BUTTON.padding, 0], gap: LARGE_BUTTON.gap },
        label: { fontSize: LARGE_BUTTON.fontSize },
        icon: { width: LARGE_BUTTON.iconSize, height: LARGE_BUTTON.iconSize },
    };
    return SmartButton(Object.assign({ styleName: SITE_STYLE, height: LARGE_BUTTON.height, style: style }, params));
};

// A button with no line around it (the line comes under the mouse), as createQuietButton of ui/app.js
Site.createQuietButton = function (text, iconName, onClick) {
    return SmartButton({
        styleName: SITE_STYLE,
        labelText: text,
        iconFile: iconName ? siteIcon(iconName) : "",
        style: { box: { borderColor: "transparent" } },
        onClick: onClick,
    });
};

Site.scrollToSection = function (key) {
    const section = Site.sections[key];
    if (!section) return;
    const box = Site.pageBox.elem;
    const top = section.elem.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop;
    const isReduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    // WHY scrollTo of the element: basic.js has no smooth scroll of its own
    box.scrollTo({ top: top, behavior: isReduced ? "auto" : "smooth" });
    history.replaceState(null, "", location.search + "#" + key);
};

// The same page in the other language
Site.switchLanguage = function () {
    const url = new URL(location.href);
    if (SITE_LANGUAGE == "tr") url.searchParams.delete("lang");
    else url.searchParams.set("lang", "tr");
    location.href = url.toString();
};

// *** THE PARTS OF A SECTION

// GROUP: a section in the middle of the page, at most contentWidth wide; a quiet line over it (not the first one).
// spaces: the room over and under it, [wide, narrow]
Site.startSection = function (key, hasLine = 1, spaces = [SITE_SIZE.sectionSpace, SITE_SIZE.narrowSectionSpace]) {
    const section = VGroup({ width: "100%", height: "auto", align: "center top", clipContent: 0 });
    const inner = VGroup({ width: "100%", height: "auto", align: "left top", gap: SITE_SIZE.sectionGap, clipContent: 0 });
    inner.css = { maxWidth: SITE_SIZE.contentWidth + "px" };
    if (hasLine) {
        inner.border = [0, 1, 0, 0];
        inner.borderColor = SITE_COLORS.quietLine;
    }
    Site.onLayout(function (isNarrow) {
        section.padding = [isNarrow ? SITE_SIZE.narrowSide : SITE_SIZE.side, 0];
        inner.padding = [0, isNarrow ? spaces[1] : spaces[0]];
    });
    Site.sections[key] = section;
    return inner;
};

Site.endSection = function () {
    endGroup();
    endGroup();
};

Site.createTitle = function (text) {
    const title = Label({ width: "100%", text: text, bold: 1, textColor: SITE_COLORS.text, css: { textWrap: "balance" } });
    title.role = "heading";
    title.aria = { level: 2 };
    Site.onLayout(function (isNarrow) { title.fontSize = isNarrow ? SITE_TYPE.narrowTitle : SITE_TYPE.title; });
    return title;
};

Site.createParagraph = function (text, fontSize = SITE_TYPE.body, textColor = SITE_COLORS.softText) {
    return Label({
        width: "100%",
        text: text,
        fontSize: fontSize,
        textColor: textColor,
        lineHeight: SITE_TYPE.lineHeight,
        css: { maxWidth: SITE_SIZE.textWidth + "px", textWrap: "pretty" },
    });
};

// A small capital line over a part (Ex: "LIVE DEMO")
Site.createEyebrow = function (text) {
    return Label({ text: text, fontSize: SITE_TYPE.eyebrow, bold: 1, textColor: SITE_COLORS.softText, css: { textTransform: "uppercase", letterSpacing: "0.6px" } });
};

// GROUP: a grid of items of at least minWidth: as many columns as fit (one on a phone); gap [x, y]
Site.startGrid = function (minWidth, gap) {
    return HGroup({
        width: "100%",
        height: "auto",
        align: "left top", // WHY: the items of a line start at the same height (a group centers them)
        clipContent: 0,
        // WHY a CSS grid: the columns follow the width of the window by themselves, and the items of a line are as
        //     high as the highest one
        css: { display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(min(" + minWidth + "px, 100%), 1fr))", gap: gap[1] + "px " + gap[0] + "px" },
    });
};

// A title and the sentence under it
Site.createHeading = function (titleText, introText) {
    VGroup({ width: "100%", height: "auto", align: "left top", gap: 10, clipContent: 0 });
        Site.createTitle(titleText);
        Site.createParagraph(introText, SITE_TYPE.lead);
    endGroup();
};

// *** THE HEADER: the name at the left; the sections, GitHub and the other language at the right

Site.createHeader = function () {
    const header = HGroup({ left: 0, top: 0, width: "100%", height: SITE_SIZE.header, align: "center center", color: SITE_COLORS.ground, clipContent: 0 });
    header.border = [0, 0, 0, 1];
    header.borderColor = SITE_COLORS.quietLine;

        const bar = HGroup({ width: "100%", height: "100%", align: "left center", gap: 4, clipContent: 0 });
        bar.css = { maxWidth: SITE_SIZE.contentWidth + "px" };

            Site.createBrand();
            Box({ width: 1, height: 1, grow: 1, color: "transparent" });

            const navButtons = [
                Site.createQuietButton(TX.nav.features, "", function () { Site.scrollToSection("features"); }),
                Site.createQuietButton(TX.nav.data, "", function () { Site.scrollToSection("data"); }),
                Site.createQuietButton(TX.nav.download, "", function () { Site.scrollToSection("download"); }),
            ];

            const btnSource = Site.createQuietButton(TX.nav.source, "external", function () { Site.openURL(SITE_CONFIG.repositoryURL); });
            btnSource.tooltip = Tooltip({ target: btnSource, hintText: TX.nav.sourceHint, hintPosition: "bottom", styleName: SITE_STYLE });

            const btnLanguage = SmartButton({ styleName: SITE_STYLE, labelText: TX.nav.language, onClick: Site.switchLanguage });
            btnLanguage.tooltip = Tooltip({ target: btnLanguage, hintText: TX.nav.languageHint, hintPosition: "bottom", styleName: SITE_STYLE });

        endGroup();

    endGroup();

    Site.onLayout(function (isNarrow) {
        header.padding = [isNarrow ? SITE_SIZE.narrowSide : SITE_SIZE.side, 0];
        navButtons.forEach(function (button) { button.visible = isNarrow ? 0 : 1; });
    });
    return header;
};

// The logo and the name: they go to the top of the page
Site.createBrand = function () {
    const brand = HGroup({ width: "auto", height: "auto", align: "left center", gap: 10, padding: [0, 4], clipContent: 0 });
    brand.clickable = 1;
    brand.cursor = "pointer";
    brand.role = "link";
    brand.tabIndex = 0;
    brand.aria = { label: "Ozden DB" };

        const logo = Icon({ width: SITE_SIZE.logo, height: SITE_SIZE.logo, alt: "" });
        logo.load(Site.appFolder + "images/logo.png");
        Label({ text: "Ozden DB", fontSize: SITE_TYPE.body, bold: 1, textColor: SITE_COLORS.text });

    endGroup();

    const goTop = function () {
        Site.pageBox.elem.scrollTo({ top: 0, behavior: "smooth" });
        history.replaceState(null, "", location.pathname + location.search);
    };
    brand.on("click", goTop);
    brand.on("keydown", function (self, event) {
        if (event.key == "Enter") goTop();
    });
    return brand;
};

// *** THE START

const start = function () {
    page.color = SITE_COLORS.ground;
    document.documentElement.lang = SITE_LANGUAGE;
    document.title = TX.pageTitle;
    Site.system = Site.detectSystem();
    Site.isNarrow = (page.width < SITE_SIZE.narrowWidth);

    Site.header = Site.createHeader();

    Site.pageBox = startBox(0, SITE_SIZE.header, "100%", page.height - SITE_SIZE.header, { color: "transparent" });
    Site.pageBox.scrollY = 1;

        VGroup({ width: "100%", height: "auto", align: "center top", clipContent: 0 });
            Site.createHero();
            Site.createFeatures();
            Site.createDataSection();
            Site.createDownloads();
            Site.createMadeWith();
            Site.createFooter();
        endGroup();

    endBox();

    ScrollBar({ scrollableBox: Site.pageBox, bar_color: SITE_COLORS.scrollBar, bar_mouseOverColor: SITE_COLORS.scrollBar, bar_width: 3, bar_mouseOverWidth: 4, showDots: 0 });

    page.onResize(Site.layout);
    Site.layout();

    // An address with a section (Ex: #download) opens at it
    const key = location.hash.replace("#", "");
    if (Site.sections[key]) Site.pageBox.after(0, function () { Site.scrollToSection(key); });
};
