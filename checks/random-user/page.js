/* Bismillah */

/*

page.js - Ozden DB v0.4

RANDOM USER, THE PART IN THE PAGE: it stands in the place of Tauri (window.__TAURI__) and sends the commands of the page
to core/examples/bridge.rs; it can hold a command or its answer, or fail it, as a slow network does. It also says what is
on the screen, read from the DOM and not from the state of the app. run.js puts it into the page before its scripts.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const RandomUser = {
    client: "", // the name of this page for the bridge (run.js gives it)
    running: 0, // the commands sent and not answered, without the held ones
    rules: {}, // a command -> "holdAnswer", "holdCommand" or "fail": the next one of it meets that
    held: [], // { command, args, go }: the commands that wait for release()
    sent: [], // { command, args, state }: what the page sent ("running", "done", "failed"), since the last takeSent()
    clipboard: "",
    closeAsk: null, // what the app does when the window is asked to close
    errors: [],
};

const CLIPBOARD_MS = 40; // ms
RandomUser.LOST_TEXT = "The connection to the server was lost";

window.addEventListener("error", function (event) { RandomUser.errors.push(String(event.message)); });
window.addEventListener("unhandledrejection", function (event) { RandomUser.errors.push("unhandled: " + String(event.reason)); });

// *** THE COMMANDS

RandomUser.post = async function (command, args) {
    const response = await fetch("/invoke", { method: "POST", body: JSON.stringify({ client: RandomUser.client, command: command, args: args }) });
    const answer = await response.json();
    if (answer.error !== undefined) throw answer.error;
    return answer.answer;
};

RandomUser.hold = function (command, args) {
    return new Promise(function (resolve) {
        RandomUser.running--;
        RandomUser.held.push({
            command: command,
            args: args,
            go: function () {
                RandomUser.running++;
                resolve();
            },
        });
    });
};

RandomUser.invoke = async function (command, args = {}) {
    const rule = RandomUser.rules[command] || "";
    delete RandomUser.rules[command];
    const call = { command: command, args: args, state: "running" };
    RandomUser.sent.push(call);
    RandomUser.running++;
    try {
        if (rule == "holdCommand") await RandomUser.hold(command, args);
        if (rule == "fail") throw RandomUser.LOST_TEXT;
        return await RandomUser.askServer(call, rule == "holdAnswer");
    } catch (error) {
        call.state = "failed";
        throw error;
    } finally {
        RandomUser.running--;
    }
};

// WHY an error is held too: it needs the same time on its way as an answer
RandomUser.askServer = async function (call, isHeld) {
    let answer = null;
    let error = null;
    try {
        answer = await RandomUser.post(call.command, call.args);
        call.state = "done";
    } catch (text) {
        error = { text: text };
        call.state = "failed";
    }
    if (isHeld) await RandomUser.hold(call.command, call.args);
    if (error) throw error.text;
    return answer;
};

RandomUser.release = function () {
    RandomUser.held.splice(0).forEach(function (item) { item.go(); });
};

// What was sent since the last look: [{ command, table, state }]
RandomUser.takeSent = function () {
    return RandomUser.sent.splice(0).map(function (call) {
        const table = call.args.table || (call.args.request && call.args.request.table) || "";
        return { command: call.command, table: table, state: call.state };
    });
};

window.__TAURI__ = {
    core: { invoke: RandomUser.invoke },
    app: { getVersion: function () { return Promise.resolve("0"); } },
    event: { listen: function () { return Promise.resolve(function () {}); }, emit: function () { return Promise.resolve(); } },
    window: {
        getCurrentWindow: function () {
            return { onCloseRequested: function (ask) { RandomUser.closeAsk = ask; } };
        },
    },
};

// The window is asked to close (its red button, the Quit of the system). true: it would close now
RandomUser.closeWindow = async function () {
    let isKept = false;
    await RandomUser.closeAsk({ preventDefault: function () { isKept = true; } });
    return !isKept;
};

// WHY not the clipboard of the system: it is the person's
Object.defineProperty(navigator, "clipboard", {
    value: {
        // WHY a wait: the one of the system answers later too, and a key pressed meanwhile selects another cell
        writeText: function (text) {
            RandomUser.running++;
            return new Promise(function (resolve) {
                setTimeout(function () {
                    RandomUser.clipboard = text;
                    RandomUser.running--;
                    resolve();
                }, CLIPBOARD_MS);
            });
        },
    },
});

RandomUser.paste = function (text) {
    const data = new DataTransfer();
    data.setData("text/plain", text);
    const event = new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true });
    document.activeElement.dispatchEvent(event);
};

// *** THE SCREEN

const nextFrame = function () {
    return new Promise(function (resolve) { requestAnimationFrame(function () { resolve(); }); });
};

// The page has nothing on its way (a held command does not count) and has drawn it
const SETTLE_MS = 60000; // ms
// The cover over the rows goes softly, and takes the presses until it is gone
const isCoverGoing = function () {
    const cover = App.activeTab ? App.activeTab.view.loadingCover : null;
    return Boolean(cover && !cover.opened && cover.visible);
};
RandomUser.settle = async function () {
    const startedAt = Date.now();
    let quietFrames = 0;
    while (quietFrames < 3) {
        if (Date.now() - startedAt > SETTLE_MS) throw new Error("no answer for a minute: " + RandomUser.sent.filter(function (call) { return call.state == "running"; }).map(function (call) { return call.command; }).join(", "));
        quietFrames = (RandomUser.running == 0 && !isCoverGoing()) ? quietFrames + 1 : 0;
        await nextFrame();
    }
};

const isSeen = function (elem) {
    const rect = elem.getBoundingClientRect();
    return rect.width > 0 && rect.height > 0 && getComputedStyle(elem).visibility != "hidden";
};

const centerOf = function (elem) {
    const rect = elem.getBoundingClientRect();
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
};

const findDialog = function () {
    return Array.from(document.querySelectorAll('[role="dialog"]')).filter(isSeen).pop() || null;
};

const isStruck = function (cell) {
    return Array.from(cell.querySelectorAll("*")).some(function (elem) { return getComputedStyle(elem).textDecorationLine == "line-through"; });
};

// { rows: [{ texts, isDeleted }], page, changes, error, status, dialog, field }: what a person sees of the shown tab
RandomUser.screen = function () {
    const view = App.activeTab ? App.activeTab.view : null;
    const dialog = findDialog();
    const field = document.activeElement;
    const isField = Boolean(view && view.editor && field && field == view.editor.textElem);
    const seen = {
        tab: App.activeTab ? App.activeTab.key : "",
        tabs: App.tabs.length,
        rows: [],
        page: "",
        changes: "",
        error: "",
        status: App.statusBar.elem.textContent,
        dialog: dialog ? dialog.textContent : "",
        field: isField ? field.value : null,
        isBusyShown: false,
        errors: RandomUser.errors.splice(0),
    };
    if (!view || !view.dataTable) return seen;
    const rows = Array.from(view.dataTable.elem.querySelectorAll('[role="row"]')).filter(function (row) { return row.querySelector('[role="cell"]'); });
    rows.sort(function (a, b) { return a.getBoundingClientRect().top - b.getBoundingClientRect().top; });
    seen.rows = rows.map(function (row) {
        const cells = Array.from(row.querySelectorAll('[role="cell"]'));
        return { texts: cells.map(function (cell) { return cell.textContent; }), isDeleted: cells.some(isStruck) };
    });
    seen.page = view.lblPage.elem.textContent;
    seen.changes = view.changeGroup.visible ? view.lblChanges.elem.textContent : "";
    seen.error = view.lblError.visible ? view.lblError.elem.textContent : "";
    seen.isBusyShown = Boolean(view.loadingCover.opened);
    return seen;
};

// *** THE PLACES a person presses: { x, y }, null when it is not there

RandomUser.cellPlace = function (shownIndex, columnIndex) {
    const view = App.activeTab.view;
    const rows = Array.from(view.dataTable.elem.querySelectorAll('[role="row"]')).filter(function (row) { return row.querySelector('[role="cell"]'); });
    rows.sort(function (a, b) { return a.getBoundingClientRect().top - b.getBoundingClientRect().top; });
    const row = rows[shownIndex];
    if (!row) return null;
    const cell = row.querySelectorAll('[role="cell"]')[columnIndex];
    const rect = cell.getBoundingClientRect();
    // (the open field of a narrow cell covers a part of the next one)
    const places = [0.5, 0.9, 0.1].map(function (part) { return { x: rect.left + rect.width * part, y: rect.top + rect.height / 2 }; });
    const editor = view.editor;
    const free = places.find(function (place) { return !editor || !TableTab.isInEditor(editor, document.elementFromPoint(place.x, place.y)); });
    return free || { isCovered: true };
};

RandomUser.titlePlace = function (columnIndex) {
    const titles = App.activeTab.view.dataTable.elem.querySelectorAll('[role="button"][aria-label^="Sort by"]');
    return titles[columnIndex] ? centerOf(titles[columnIndex]) : null;
};

// name: a key of the view (Ex: "btnSave")
RandomUser.buttonPlace = function (name) {
    const button = App.activeTab.view[name];
    if (!button || !isSeen(button.elem) || button.enabled === 0) return null;
    return centerOf(button.elem);
};

RandomUser.wherePlace = function () {
    const rect = App.activeTab.view.txtWhere.elem.getBoundingClientRect();
    // (its buttons stand at its right end)
    return { x: rect.left + 40, y: rect.top + rect.height / 2 };
};

RandomUser.dialogButtonPlace = function (text) {
    const dialog = findDialog();
    if (!dialog) return null;
    const button = Array.from(dialog.querySelectorAll('[role="button"], button')).find(function (elem) { return elem.textContent.trim() == text; });
    return button ? centerOf(button) : null;
};

// text: the start of an item
RandomUser.menuPlace = function (text) {
    const items = Array.from(document.querySelectorAll('[role="menuitem"]')).filter(isSeen);
    const item = items.find(function (elem) { return elem.textContent.trim().startsWith(text); });
    return (item && item.getAttribute("aria-disabled") != "true") ? centerOf(item) : null;
};

RandomUser.tabPlace = function (index, isCloseButton) {
    const tabs = Array.from(App.tabBar.elem.querySelectorAll('[role="tab"]'));
    const tab = tabs[index];
    if (!tab) return null;
    if (!isCloseButton) return centerOf(tab);
    const button = tab.querySelector('[role="button"]');
    return button ? centerOf(button) : null;
};
