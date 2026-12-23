/* Bismillah */

/*

value-dialog.js - Ozden DB v0.4

THE WHOLE VALUE OF A CELL in a window: read (a view, a result of a query, a cell that can not be changed here, with
why) or written (a JSON value, a long text; Apply makes it a change of the cell, Save writes it); also the statements of
a Save (Show SQL), in the colors of SQL. A JSON text is shown with its levels on lines of their own: only the spaces
between its parts change, so its numbers (also the ones a number of JavaScript would round), its texts and the order of
its keys stay as the server wrote them. A list or an object is also written as a table (JsonEditor), only when
JavaScript reads it and writes it back letter for letter: the table never changes a value by itself, and a number typed
in it that JavaScript would round is not taken (exactNumbers; it is written in Text).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

// WHY wider for code: its lines do not wrap (an UPDATE of many columns is one line)
const VALUE_WINDOW = { width: 680, codeWidth: 860, editorHeight: 320, pictureHeight: 240, bytesHeight: 72 };
// The first bytes of the pictures the window shows (as their hex in a value of bytes), and their type
const PICTURE_STARTS = [
    { start: "89504E470D0A1A0A", type: "image/png" },
    { start: "FFD8FF", type: "image/jpeg" },
    { start: "474946383", type: "image/gif" },
    { start: "424D", type: "image/bmp" },
];
// WHY apart: a WebP is "RIFF", the size of the file, then "WEBP"
const WEBP_START = { riff: "52494646", webp: "57454250", type: "image/webp" };
const JSON_INDENT = "  ";
// WHY the window's own words: the kit says "JavaScript keeps...", the person needs where to write it
const TABLE_TEXTS = { inexactNumber: "{number} is not taken: the table would keep it as {kept}. Write it in Text." };
const TABLE_NEEDS_TEXT = "A table holds a list or an object of JSON: write one in Text.";

const ValueDialog = {};
ValueDialog.current = null; // the open window: { dialog, field, shownText }

// params: { titleText, fieldName (what a screen reader says of the text; "The value of <titleText>" by default),
// value (a text, null: NULL, or { binary, hex }, also with { file, name }: a file chosen for the cell), loadPicture
// (a value of bytes that is a picture: a function whose promise gives its whole value, an ArrayBuffer), isJson, language ("sql": statements, in the
// colors of the SQL tab), note (why it is only read; ""), placeholder (what an empty value is: "NULL" by default), onApply(text): the
// new text when it was changed, its answer "" or why it was not written (none: the value is only read), actionText + onAction(): a button that closes the
// window and does what the text was shown for (Save) }
ValueDialog.open = function (params) {
    const isWritable = (typeof params.onApply == "function");
    const shownText = ValueDialog.makeShownText(params.value, params.isJson);
    // view: "text" or "table"; table: the JsonEditor (made at the first look), tableText: the text it was made from
    const state = { dialog: null, field: null, shownText: shownText, view: "text", table: null, tableText: "", pictureUrl: "", isClosed: false, isWritable: isWritable, isCode: Boolean(params.isJson || params.language) };
    const hasTableView = Boolean(params.isJson) && isWritable && typeof JsonEditor == "function";
    const buttons = [{ key: "copy", text: "Copy", type: "secondary", align: "left", onClick: function (dialog) { return ValueDialog.copy(dialog, state, params); } }];
    if (isWritable) {
        buttons.push({ key: "cancel", text: "Cancel", type: "secondary" });
        buttons.push({ key: "apply", text: "Apply", type: "primary", onClick: function (dialog) { return ValueDialog.apply(dialog, state, params); } });
    } else if (params.onAction) {
        buttons.push({ key: "close", text: "Close", type: "secondary" });
        buttons.push({ key: "action", text: params.actionText, type: "primary", onClick: function () { params.onAction(); } });
    } else {
        buttons.push({ key: "close", text: "Close", type: "primary" });
    }
    state.dialog = Dialog({
        styleName: STYLE_NAME,
        width: params.language ? VALUE_WINDOW.codeWidth : VALUE_WINDOW.width,
        titleText: params.titleText,
        messageText: [params.note || "", ValueDialog.describeBytes(params.value)].join(" ").trim(),
        content: function () {
            const placeholder = (params.value === null) ? (params.placeholder || "NULL") : "";
            const language = params.isJson ? "json" : (params.language || "");
            const fieldName = params.fieldName || (params.language ? params.titleText : "The value of " + params.titleText);
            if (hasTableView) ValueDialog.createViewTabs(state);
            if (params.loadPicture) ValueDialog.createPicture(state, params.value);
            const textHeight = params.loadPicture ? VALUE_WINDOW.bytesHeight : VALUE_WINDOW.editorHeight;
            if (language) state.field = ValueDialog.createCodeField(shownText, placeholder, isWritable, fieldName, language);
            else state.field = ValueDialog.createTextField(shownText, placeholder, isWritable, fieldName, textHeight);
            if (hasTableView) state.tableHolder = Box({ width: "100%", height: VALUE_WINDOW.editorHeight, color: "transparent", visible: 0 });
        },
        buttons: buttons,
        onClose: function () {
            state.isClosed = true;
            if (state.pictureUrl) URL.revokeObjectURL(state.pictureUrl);
            if (ValueDialog.current == state) ValueDialog.current = null;
        },
    });
    ValueDialog.current = state;
    if (isWritable) {
        ValueDialog.addKeys(state);
        askBeforeTextIsLost(state.dialog, function () { return ValueDialog.isTextChanged(state); }, confirmTextLost);
    }
    if (params.loadPicture) ValueDialog.showPicture(state, params.value, params.loadPicture);
    if (isWritable) state.field.focus();
    return state;
};

// ⌘↵ is Apply, also from an editor of code, where it is a new line. There Tab writes spaces, so the keyboard could not
// reach the buttons: the first Escape on a changed text goes to Apply, the next one asks before the text is lost
ValueDialog.addKeys = function (state) {
    const dialog = state.dialog;
    const btnApply = dialog.getButton("apply");
    btnApply.own(Tooltip({ target: btnApply, hintText: "Apply (" + MOD_KEY_NAME + "↵)", hintPosition: "top", styleName: STYLE_NAME }));
    // WHY the capture phase: the editor would take the key first
    dialog.listenTo(dialog.elem, "keydown", function (self, event) {
        if (event.key != "Enter" || !isModKey(event) || event.isComposing) return;
        if (isInFindBar(state.field.editor, event.target)) return;
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat) return;
        // WHY the focus, as a click gives it: the name of a column still being written goes into the table when its field
        // loses the focus. The editor of Text keeps its own, to go on writing when the text is refused
        if (state.view == "table") btnApply.elem.focus();
        btnApply.press();
    }, true);
    dialog.listenTo(dialog.elem, "keydown", function (self, event) {
        const isInCode = state.isCode && event.target == state.field.editor.textareaElem;
        if (event.key != "Escape" || event.defaultPrevented || !isInCode || !ValueDialog.isTextChanged(state)) return;
        event.preventDefault();
        btnApply.elem.focus();
    });
};

// A JSON value or statements: the colors of their language, with the numbers of the lines (a long line does not wrap).
// { getText, focus, editor }
ValueDialog.createCodeField = function (text, placeholder, isWritable, fieldName, language) {
    const editor = CodeEditor({
        width: "100%",
        height: VALUE_WINDOW.editorHeight,
        value: text,
        language: language,
        readOnly: isWritable ? 0 : 1,
        placeholder: placeholder,
        styleName: STYLE_NAME,
        ariaLabel: fieldName,
    });
    return {
        editor: editor,
        getText: function () { return editor.getValue(); },
        setText: function (value) { editor.setValue(value, 1); },
        focus: function () { editor.focusEditor(); },
    };
};

// Text | Table over a JSON value. WHY always on: the text changes while it is written (a NULL becomes a list); a
// press on Table says in the status why the text can not be a table now
ValueDialog.createViewTabs = function (state) {
    // WHY the group: the tabs keep their own width (the window stretches what it holds)
    HGroup({ width: "100%", height: "auto", align: "left center", clipContent: 0 });
        state.viewTabs = Tabs({
            tabs: [{ key: "text", text: "Text" }, { key: "table", text: "Table" }],
            value: "text",
            variant: "pill",
            styleName: STYLE_NAME,
            shrink: 0,
            ariaLabel: "The value as a text or as a table",
            onChange: function (self) { ValueDialog.showView(state, self.value); },
        });
    endGroup();
};

// "": JavaScript reads the text and writes it back letter for letter (only its spaces aside), so the table can hold it
ValueDialog.whyNoTable = function (text) {
    let value;
    try {
        value = JSON.parse(text);
    } catch (error) {
        return TABLE_NEEDS_TEXT;
    }
    if (value === null || typeof value != "object") return TABLE_NEEDS_TEXT;
    if (JSON.stringify(value) === ValueDialog.layOutJson(text, "")) return "";
    const number = ValueDialog.findChangedNumber(text);
    if (number) return "Only in Text: the table would write " + number + " as " + String(Number(number)) + ".";
    return "Only in Text: the table would change its keys (their order, a name written twice) or a letter written as \\u.";
};

// The first number of a JSON text that a number of JavaScript writes another way (9007199254740993, 1.0); "": none
ValueDialog.findChangedNumber = function (text) {
    const parts = ValueDialog.layOutJson(text, "").split(/("(?:[^"\\]|\\.)*")/);
    for (let index = 0; index < parts.length; index += 2) {
        const numbers = parts[index].match(/-?[0-9][0-9.eE+-]*/g) || [];
        const changed = numbers.find(function (number) { return String(Number(number)) !== number; });
        if (changed) return changed;
    }
    return "";
};

// view: "text" or "table". The table is made from the text, and the text from the table when the table was changed
ValueDialog.showView = function (state, view) {
    if (view == state.view) return;
    if (view == "table" && !ValueDialog.fillTable(state)) {
        state.viewTabs.setValue("text", 1);
        return;
    }
    if (view == "text") {
        const text = ValueDialog.readTable(state);
        if (text === null) {
            state.viewTabs.setValue("table", 1);
            return;
        }
        if (text !== state.field.getText()) state.field.setText(text);
    }
    state.view = view;
    state.field.editor.visible = (view == "text") ? 1 : 0;
    state.tableHolder.visible = (view == "table") ? 1 : 0;
    state.dialog.setStatus("", "info");
};

// false: the text can not be a table now (the status says why)
ValueDialog.fillTable = function (state) {
    const text = state.field.getText();
    const reason = ValueDialog.whyNoTable(text);
    if (reason) {
        state.dialog.setStatus(reason, "error");
        return false;
    }
    if (!state.table) {
        state.table = createIn(state.tableHolder, function () {
            return JsonEditor({ left: 0, top: 0, width: "100%", height: "100%", styleName: STYLE_NAME, showHint: 0, showViewSwitch: 0, exactNumbers: 1, texts: TABLE_TEXTS, value: [] });
        });
    }
    state.table.setValue(JSON.parse(text));
    state.tableText = text;
    return true;
};

// The text of the table: the one it was made from when nothing was changed in it. null: it can not be written, or a
// number typed in it was not taken (said once; the status says why)
ValueDialog.readTable = function (state) {
    const table = state.table;
    // WHY getValue first: it writes a cell still being written (and the JSON view) into the table
    const value = table.getValue();
    if (value === null) {
        state.dialog.setStatus(table.errorText, "error");
        return null;
    }
    if (!table.isChanged) return state.tableText;
    return ValueDialog.indentJson(JSON.stringify(value));
};

// The text of the window in the view shown (null: the table can not be written now)
ValueDialog.getText = function (state) {
    if (state.view == "table") return ValueDialog.readTable(state);
    return state.field.getText();
};

// A text (or the hex of bytes): its long lines wrap, so all of it is read. { getText, focus, editor }
ValueDialog.createTextField = function (text, placeholder, isWritable, fieldName, height = VALUE_WINDOW.editorHeight) {
    const editor = TextAreaField({
        width: "100%",
        height: height,
        styleName: STYLE_NAME,
        titleText: "",
        titlePosition: "above",
        placeholder: placeholder,
        required: 0,
        minCharCount: 0,
        showCount: 0,
        maxLength: 0,
        value: text,
    });
    const area = editor.textareaElem;
    // WHY: a value of a table is data, not prose: no lines under its words
    area.spellcheck = false;
    // WHY the properties of the element: TextAreaField has no param for a text that is only read, nor for its name
    area.readOnly = !isWritable;
    area.setAttribute("aria-label", fieldName);
    return { editor: editor, getText: function () { return area.value; }, focus: function () { area.focus(); } };
};

// The text the window shows: bytes as their hex, a JSON text with its levels on lines
ValueDialog.makeShownText = function (value, isJson) {
    if (value === null || value === undefined) return "";
    if (typeof value == "object") return "0x" + value.hex + (ValueDialog.isCutBytes(value) ? "…" : "");
    if (isJson) return ValueDialog.indentJson(value);
    // WHY "\n": the fields give their lines with it (the page puts a "\r\n" of the value back)
    return value.split("\r\n").join("\n");
};

// WHY: the page reads only the first bytes of a binary value: the window must not show them as the whole of it
ValueDialog.isCutBytes = function (value) {
    return Boolean(value) && typeof value == "object" && value.hex.length / 2 < value.binary;
};

// The type of a picture ("image/png"...) from the first bytes of a value of bytes; "" when it is not one the window shows
// WHY not SVG: it is a text that may hold scripts, not bytes of a picture
ValueDialog.findPictureType = function (value) {
    if (!value || typeof value != "object") return "";
    const hex = value.hex.toUpperCase();
    const found = PICTURE_STARTS.find(function (picture) { return hex.startsWith(picture.start); });
    if (found) return found.type;
    const isWebp = hex.startsWith(WEBP_START.riff) && hex.slice(16, 24) == WEBP_START.webp;
    return isWebp ? WEBP_START.type : "";
};

// The place of the picture, with a line that says it is read (showPicture puts the picture into it)
ValueDialog.createPicture = function (state, value) {
    state.pictureBox = startBox(0, 0, "100%", VALUE_WINDOW.pictureHeight, { color: "transparent", border: 1, borderColor: COLORS.line, round: 4 });
    state.lblPicture = Label({ left: 0, top: 0, width: "100%", height: "100%", text: "Reading the picture…", textColor: COLORS.faintText, textAlign: "center", css: { display: "flex", alignItems: "center", justifyContent: "center", padding: "0 16px" } });
    state.icnPicture = Icon({ left: 0, top: 0, width: "100%", height: "100%", visible: 0 });
    state.icnPicture.imageFit = "contain";
    state.icnPicture.alt = "The picture of the value (" + formatCount(value.binary) + " bytes)";
    endBox();
};

// Reads the whole value and shows it as a picture (a window closed before it comes shows nothing)
ValueDialog.showPicture = async function (state, value, loadPicture) {
    let bytes = null;
    try {
        bytes = await loadPicture();
    } catch (error) {
        if (!state.isClosed) state.lblPicture.plainText = "The picture could not be read: " + error;
        return;
    }
    if (state.isClosed) return;
    state.pictureUrl = URL.createObjectURL(new Blob([bytes], { type: ValueDialog.findPictureType(value) }));
    state.icnPicture.onLoad(function () {
        state.lblPicture.visible = 0;
        state.icnPicture.visible = 1;
    });
    state.icnPicture.on("error", function () {
        state.lblPicture.text = "The bytes are not a picture the window can show.";
    });
    state.icnPicture.load(state.pictureUrl);
};

// "The first 16 of 2,048 bytes..." for a binary value the page has only the start of; a file chosen for the cell by
// its name; else ""
ValueDialog.describeBytes = function (value) {
    if (value && typeof value == "object" && value.file) {
        return "The file " + value.name + " (" + formatCount(value.binary) + " bytes): Save writes it into the cell.";
    }
    if (!ValueDialog.isCutBytes(value)) return "";
    return "The first " + formatCount(value.hex.length / 2) + " of " + formatCount(value.binary) + " bytes in hex: Save to a file in the menu of the cell writes all of them.";
};

ValueDialog.copy = function (dialog, state, params) {
    const text = ValueDialog.getText(state);
    if (text === null) return false;
    // WHY the value: the field shows a NULL as "" and a "\r\n" as "\n"; a value it shows unchanged goes to the clipboard
    // as the grid copies it (NULL, its own line breaks), and a Paste into a cell writes that value (bytes and a text
    // changed in the field go as they are shown)
    const value = params.value;
    const isUnchanged = (text === state.shownText) && (value === null || typeof value == "string");
    const copiedText = isUnchanged ? ValueDialog.copiedTextOf(value, text, params.isJson) : text;
    navigator.clipboard.writeText(copiedText).then(function () {
        TableTab.doubtCopied();
        if (isUnchanged) TableTab.copied = { text: copiedText, value: value };
        dialog.setStatus("Copied", "success");
    }, function (error) {
        dialog.setStatus(String(error), "error");
    });
    return false;
};

// The text of an unchanged value for the clipboard: "NULL" as the grid writes it, a JSON with its levels on lines as it
// is shown (a Paste into a cell writes the value itself), a text with its own line breaks
ValueDialog.copiedTextOf = function (value, shownText, isJson) {
    if (value === null) return "NULL";
    return isJson ? shownText : value;
};

// true: the open window holds a text that was changed and not applied
ValueDialog.hasUnsavedText = function () {
    const state = ValueDialog.current;
    return Boolean(state) && state.isWritable && ValueDialog.isTextChanged(state);
};

ValueDialog.isTextChanged = function (state) {
    // (null: the table holds a text it can not give now, so it was changed)
    const text = ValueDialog.getText(state);
    return text === null || text !== state.shownText;
};

ValueDialog.apply = function (dialog, state, params) {
    const text = ValueDialog.getText(state);
    if (text === null) return false;
    // WHY: opened and closed is no change (a NULL stays NULL, a JSON keeps the spaces it had)
    if (text === state.shownText) return true;
    const fault = params.isJson ? ValueDialog.findJsonFault(text) : "";
    if (fault) {
        dialog.setStatus(fault, "error");
        return false;
    }
    const refused = params.onApply(text);
    if (refused) {
        dialog.setStatus(refused, "error");
        return false;
    }
    return true;
};

// "": the text is JSON; else what is wrong in it (the server would refuse it)
ValueDialog.findJsonFault = function (text) {
    try {
        JSON.parse(text);
        return "";
    } catch (error) {
        return "This is not JSON: " + error.message;
    }
};

// A JSON text with its levels on lines of their own. WHY by its letters and not JSON.parse + stringify: those round a
// number longer than JavaScript keeps (9007199254740993), write 1.0 as 1, keep one of two keys of the same name and
// put the keys that look like numbers first. A text that is not JSON comes back as it is.
ValueDialog.indentJson = function (text) {
    return ValueDialog.layOutJson(text, JSON_INDENT);
};

// The parts of a JSON text with indent before each level ("": all on one line with no space, as JSON.stringify)
ValueDialog.layOutJson = function (text, indent) {
    if (ValueDialog.findJsonFault(text)) return text;
    const isCompact = (indent === "");
    let out = "";
    let depth = 0;
    let isInText = false;
    const newLine = function () { return isCompact ? "" : "\n" + indent.repeat(depth); };
    for (let index = 0; index < text.length; index++) {
        const letter = text[index];
        if (isInText) {
            out += letter;
            if (letter == "\\") {
                index++;
                out += text[index];
            } else if (letter == "\"") {
                isInText = false;
            }
            continue;
        }
        if (letter == "\"") {
            isInText = true;
            out += letter;
            continue;
        }
        // WHY these four: the only spaces of JSON between its parts
        if (letter == " " || letter == "\t" || letter == "\n" || letter == "\r") continue;
        if (letter == "{" || letter == "[") {
            const closing = (letter == "{") ? "}" : "]";
            const next = ValueDialog.findNextPart(text, index + 1);
            // an empty object or list stays on its line: {} []
            if (text[next] == closing) {
                out += letter + closing;
                index = next;
                continue;
            }
            depth++;
            out += letter + newLine();
            continue;
        }
        if (letter == "}" || letter == "]") {
            depth--;
            out += newLine() + letter;
            continue;
        }
        if (letter == ",") {
            out += "," + newLine();
            continue;
        }
        if (letter == ":") {
            out += isCompact ? ":" : ": ";
            continue;
        }
        out += letter;
    }
    return out;
};

// The index of the next letter that is not a space of JSON
ValueDialog.findNextPart = function (text, from) {
    let index = from;
    while (index < text.length && " \t\n\r".includes(text[index])) index++;
    return index;
};
