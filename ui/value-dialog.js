/* Bismillah */

/*

value-dialog.js - Ozden DB v0.4

THE WHOLE VALUE OF A CELL in a window: read (a view, a result of a query, a cell that can not be changed here, with
why) or written (a JSON value, a long text; Apply makes it a change of the cell, Save writes it). A JSON text is shown
with its levels on lines of their own: only the spaces between its parts change, so its numbers (also the ones a
number of JavaScript would round), its texts and the order of its keys stay as the server wrote them.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const VALUE_WINDOW = { width: 680, editorHeight: 320 };
const JSON_INDENT = "  ";

const ValueDialog = {};
ValueDialog.current = null; // the open window: { dialog, field, shownText }

// params: { titleText, value (a text, null: NULL, or { binary, hex }), isJson, isCode (a statement: the letters of
// code), note (why it is only read; ""), placeholder (what an empty value is: "NULL" by default), onApply(text): the
// new text when it was changed (none: the value is only read), actionText + onAction(): a button that closes the
// window and does what the text was shown for (Save) }
ValueDialog.open = function (params) {
    const isWritable = (typeof params.onApply == "function");
    const shownText = ValueDialog.makeShownText(params.value, params.isJson);
    const state = { dialog: null, field: null, shownText: shownText };
    const buttons = [{ key: "copy", text: "Copy", type: "secondary", align: "left", onClick: function (dialog) { return ValueDialog.copy(dialog, state); } }];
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
        width: VALUE_WINDOW.width,
        titleText: params.titleText,
        messageText: [params.note || "", ValueDialog.describeBytes(params.value)].join(" ").trim(),
        content: function () {
            const placeholder = (params.value === null) ? (params.placeholder || "NULL") : "";
            const create = params.isJson ? ValueDialog.createJsonField : ValueDialog.createTextField;
            const fieldName = params.isCode ? params.titleText : "The value of " + params.titleText;
            state.field = create(shownText, placeholder, isWritable, fieldName);
            // WHY the property of the element: TextAreaField has no param for its font
            if (params.isCode) state.field.editor.textareaElem.style.fontFamily = CODE_FONT;
        },
        buttons: buttons,
        onClose: function () {
            if (ValueDialog.current == state) ValueDialog.current = null;
        },
    });
    ValueDialog.current = state;
    if (isWritable) state.field.focus();
    return state;
};

// A JSON value: the colors of JSON, a line for each part (a long line does not wrap). { getText, focus, editor }
ValueDialog.createJsonField = function (text, placeholder, isWritable, fieldName) {
    const editor = CodeEditor({
        width: "100%",
        height: VALUE_WINDOW.editorHeight,
        value: text,
        language: "json",
        readOnly: isWritable ? 0 : 1,
        placeholder: placeholder,
        styleName: STYLE_NAME,
        ariaLabel: fieldName,
    });
    return { editor: editor, getText: function () { return editor.getValue(); }, focus: function () { editor.focusEditor(); } };
};

// A text (or the hex of bytes): its long lines wrap, so all of it is read. { getText, focus, editor }
ValueDialog.createTextField = function (text, placeholder, isWritable, fieldName) {
    const editor = TextAreaField({
        width: "100%",
        height: VALUE_WINDOW.editorHeight,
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

// "The first 16 of 2,048 bytes..." for a binary value the page has only the start of; else ""
ValueDialog.describeBytes = function (value) {
    if (!ValueDialog.isCutBytes(value)) return "";
    return "The first " + formatCount(value.hex.length / 2) + " of " + formatCount(value.binary) + " bytes: the window reads no more of a binary value (an export writes all of it).";
};

ValueDialog.copy = function (dialog, state) {
    navigator.clipboard.writeText(state.field.getText()).then(function () {
        dialog.setStatus("Copied", "success");
    }, function (error) {
        dialog.setStatus(String(error), "error");
    });
    return false;
};

ValueDialog.apply = function (dialog, state, params) {
    const text = state.field.getText();
    // WHY: opened and closed is no change (a NULL stays NULL, a JSON keeps the spaces it had)
    if (text === state.shownText) return true;
    const fault = params.isJson ? ValueDialog.findJsonFault(text) : "";
    if (fault) {
        dialog.setStatus(fault, "error");
        return false;
    }
    params.onApply(text);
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
    if (ValueDialog.findJsonFault(text)) return text;
    let out = "";
    let depth = 0;
    let isInText = false;
    const newLine = function () { return "\n" + JSON_INDENT.repeat(depth); };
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
            out += ": ";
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
