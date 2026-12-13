/* Bismillah */

/*

settings-dialog.js - Ozden DB v0.4

SETTINGS (the button of the tool bar, ⌘, / Ctrl+,): the theme of the window and the size of its text. Rust keeps them
(preferences.rs, preferences.json next to connections.json).
- The theme: System (the look of the system when the app starts), Light, Dark, or a dark one with meaningful colors on
  a colored ground: Night blue, Warm brown, Forest green or Deep teal. It is taken when the app starts again: the window
  is drawn once in its theme (app.js: STYLE_NAME, COLORS). A question offers to start it again now: the changes that are
  not saved are asked about as when the window closes, and the connection comes back with its tabs.
- The size of the text: 100 %, 110 % or 125 %, at once. It is the zoom of the webview (as the ⌘+ of a browser): every
  part grows together. ⌘+ / ⌘− / ⌘0 change it without the dialog (app.js: onShortcutKey). In a browser the page has
  no zoom of its own: the browser's ⌘+ does it.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const SETTINGS = { width: 360, gap: 16, titleGap: 6 };
const THEMES = [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
    { value: "nightBlue", label: "Night blue" },
    { value: "warmBrown", label: "Warm brown" },
    { value: "forestGreen", label: "Forest green" },
    { value: "deepTeal", label: "Deep teal" },
];
const TEXT_SIZES = [
    { value: 1, label: "100%" },
    { value: 1.1, label: "110%" },
    { value: 1.25, label: "125%" },
];
// The keys of the size of the text (with ⌘ or Ctrl): a step up or down; 0 goes back to 100 %
const TEXT_SIZE_STEPS = { "+": 1, "=": 1, "-": -1 };
const TEXT_SIZE_RESET_KEY = "0";

const SettingsDialog = {};
SettingsDialog.dialog = null; // the open dialog (null: closed)
SettingsDialog.selTheme = null;
SettingsDialog.selTextSize = null;
SettingsDialog.lblThemeNote = null;

SettingsDialog.open = function () {
    if (SettingsDialog.dialog) return SettingsDialog.dialog;
    SettingsDialog.dialog = Dialog({
        styleName: STYLE_NAME,
        width: SETTINGS.width,
        titleText: "Settings",
        content: SettingsDialog.createContent,
        buttons: [{ key: "close", text: "Close", type: "primary" }],
        onClose: function () {
            SettingsDialog.dialog = null;
            SettingsDialog.selTheme = null;
            SettingsDialog.selTextSize = null;
            SettingsDialog.lblThemeNote = null;
        },
    });
    return SettingsDialog.dialog;
};

SettingsDialog.createContent = function () {

    // GROUP: The two choices
    VGroup({ width: "100%", height: "auto", align: "left top", gap: SETTINGS.gap, clipContent: 0 });

        // GROUP: The theme
        VGroup({ width: "100%", height: "auto", align: "left top", gap: SETTINGS.titleGap, clipContent: 0 });
            Label({ text: "Theme", fontSize: SIZE.small, textColor: COLORS.softText });
            SettingsDialog.selTheme = SelectBox({ width: "100%", styleName: STYLE_NAME, searchable: 0, options: THEMES, value: App.preferences.theme, ariaLabel: "Theme", onChange: function (self) {
                SettingsDialog.setTheme(self.value);
            } });
            SettingsDialog.lblThemeNote = Label({ text: "The new theme comes when Ozden DB starts again.", fontSize: SIZE.small, textColor: COLORS.softText });
        endGroup();

        // GROUP: The size of the text
        VGroup({ width: "100%", height: "auto", align: "left top", gap: SETTINGS.titleGap, clipContent: 0 });
            Label({ text: "Text size", fontSize: SIZE.small, textColor: COLORS.softText });
            SettingsDialog.selTextSize = SelectBox({ width: "100%", styleName: STYLE_NAME, searchable: 0, options: TEXT_SIZES, value: App.preferences.zoom, enabled: Backend.isInApp() ? 1 : 0, ariaLabel: "Text size", onChange: function (self) {
                SettingsDialog.setTextSize(self.value);
            } });
            Label({ text: SettingsDialog.textSizeHint(), fontSize: SIZE.small, textColor: COLORS.faintText });
        endGroup();

    endGroup();

    SettingsDialog.paintThemeNote();

};

SettingsDialog.textSizeHint = function () {
    if (!Backend.isInApp()) return "In a browser, its own zoom does it (" + MOD_KEY_NAME + "+).";
    return MOD_KEY_NAME + "+ bigger · " + MOD_KEY_NAME + "− smaller · " + MOD_KEY_NAME + "0 100%";
};

// WHY only after a change: the window keeps the theme it was drawn in until the next start
SettingsDialog.paintThemeNote = function () {
    if (!SettingsDialog.lblThemeNote) return;
    SettingsDialog.lblThemeNote.visible = (App.preferences.theme != PREFERENCES_AT_START.theme) ? 1 : 0;
};

SettingsDialog.setTheme = async function (theme) {
    const saving = SettingsDialog.save({ theme: theme });
    SettingsDialog.paintThemeNote();
    const isSaved = await saving;
    if (isSaved && theme != PREFERENCES_AT_START.theme && Backend.isInApp()) SettingsDialog.askToRestart();
};

SettingsDialog.askToRestart = async function () {
    let message = "The new theme comes when Ozden DB starts again.";
    if (App.open) message += " The connection and its tabs come back" + (SettingsDialog.isPasswordAskedAgain() ? "; its password is asked again." : ".");
    const isNow = await Dialog.confirm({
        styleName: STYLE_NAME,
        titleText: "Restart Ozden DB now?",
        messageText: message,
        confirmText: "Restart now",
        cancelText: "Later",
    });
    // WHY the questions of the window: a restart loses what a closed window loses
    if (!isNow || !(await onWindowClose())) return;
    Backend.restartApp().catch(showError);
};

SettingsDialog.isPasswordAskedAgain = function () {
    const connection = App.open.connection;
    return !connection.keepPassword && !ConnectionDialog.usesFile(connection);
};

SettingsDialog.setTextSize = function (zoom) {
    if (zoom == App.preferences.zoom) return;
    SettingsDialog.save({ zoom: zoom });
    if (SettingsDialog.selTextSize) SettingsDialog.selTextSize.setValue(zoom, 1);
};

// A key pressed with ⌘ (Ctrl): true when it was a key of the size of the text
SettingsDialog.changeTextSizeByKey = function (key) {
    if (key == TEXT_SIZE_RESET_KEY) {
        SettingsDialog.setTextSize(TEXT_SIZES[0].value);
        return true;
    }
    const step = TEXT_SIZE_STEPS[key];
    if (!step) return false;
    // (a size that is not in the list, written by hand in the file: the steps start from 100 %)
    const place = Math.max(0, TEXT_SIZES.findIndex(function (size) { return size.value == App.preferences.zoom; }));
    const next = Math.min(Math.max(place + step, 0), TEXT_SIZES.length - 1);
    SettingsDialog.setTextSize(TEXT_SIZES[next].value);
    return true;
};

// A promise of true when they are kept
SettingsDialog.save = function (changes) {
    Object.assign(App.preferences, changes);
    return Backend.savePreferences(App.preferences).then(function () { return true; }, function (error) {
        showError(error);
        return false;
    });
};
