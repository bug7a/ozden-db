/* Bismillah */

/*

work-dialog.js - Ozden DB v0.4

THE WINDOW OF A WORK THAT MAY TAKE MINUTES (a database written into a file, a file read into a database): what is done
now, how much, for how long, and Stop. The work runs in Rust, which knows it by a key: the page asks how far it is once a
second. The window can not be closed while it runs, and the window of the app asks first (onWindowClose of app.js).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const WORK = { width: 440, askMs: 1000 };

// running: { key, handle, name, dialog, ended (a promise) }, null: none
const WorkDialog = { running: null, count: 0 };

// Runs a work and shows how far it is.
// params: { titleText, name (Ex: "The export"), handle (null: a work without a connection), start(key) -> a promise, describe(state) -> a text }
// The answer: { answer } of start(), or { error, isStopped } when it failed or was stopped
WorkDialog.run = async function (params) {
    const work = { key: "work-" + (++WorkDialog.count), handle: params.handle, name: params.name, isStopped: false, dialog: null, ended: null };
    const startedAt = Date.now();
    const paint = function (state) {
        const seconds = Math.round((Date.now() - startedAt) / WORK.askMs);
        const text = work.isStopped ? "Stopping…" : params.describe(state);
        work.dialog.setMessageText(text + (seconds ? " · " + WorkDialog.formatSeconds(seconds) : ""));
    };
    work.dialog = Dialog({
        styleName: STYLE_NAME,
        width: WORK.width,
        titleText: params.titleText,
        messageText: params.describe(null),
        closeOnCover: 0,
        closeOnEscape: 0,
        buttons: [{ key: "stop", text: "Stop", type: "secondary", onClick: function () { WorkDialog.stop(work); return false; } }],
    });
    let state = null;
    // WHY every second and no bar that moves: an animation without end keeps the main thread of a slow Mac busy
    work.dialog.every(WORK.askMs, function () {
        paint(state);
        // WHY again: a Stop before the work began in Rust found nothing to stop
        if (work.isStopped) Backend.stopWork(work.handle, work.key).catch(function () {});
        else Backend.workProgress(work.key).then(function (answer) { state = answer || state; }, function () {});
    });
    work.ended = params.start(work.key).then(
        function (answer) { return { answer: answer }; },
        function (error) { return { error: String(error), isStopped: work.isStopped }; },
    );
    WorkDialog.running = work;
    const result = await work.ended;
    WorkDialog.running = null;
    work.dialog.close();
    return result;
};

WorkDialog.stop = function (work) {
    if (work.isStopped) return;
    work.isStopped = true;
    work.dialog.setMessageText("Stopping…");
    work.dialog.getButton("stop").setEnabled(0);
    Backend.stopWork(work.handle, work.key).catch(showError);
};

// The window of the app closes: a work that runs is stopped first, when the person says so. The answer: it may close
WorkDialog.confirmClose = async function () {
    const work = WorkDialog.running;
    if (!work) return true;
    const isSure = await Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: work.name + " is not done",
        messageText: "It stops when the window closes, and nothing is left of it.",
        confirmText: "Stop and close",
        danger: 1,
    });
    if (!isSure) return false;
    // WHY waited for: the half of a file is deleted when the work ends
    if (WorkDialog.running == work) {
        WorkDialog.stop(work);
        await work.ended;
    }
    return true;
};

// Ex: "45 s", "3 min 20 s"
WorkDialog.formatSeconds = function (seconds) {
    if (seconds < 60) return seconds + " s";
    return Math.floor(seconds / 60) + " min " + (seconds % 60) + " s";
};
