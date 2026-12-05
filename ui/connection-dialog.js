/* Bismillah */

/*

connection-dialog.js - Ozden DB v0.1

THE DIALOGS OF A CONNECTION:
- ConnectionDialog.open(connection): a new connection (null) or the settings of a saved one. Test opens it and
  closes it (the version of the server, or the error); Save writes it into the list of the app; the trash deletes it.
- The password: kept in the store of the system (the Keychain of macOS...) when its box is checked, never in the
  file of the list. An empty field of a saved connection keeps the kept password as it is.
- ConnectionDialog.askPassword(connection): the password of a connection that keeps none, once in a run of the app
  (app.js keeps it in memory only).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const ConnectionDialog = {};

ConnectionDialog.WIDTH = 400;
ConnectionDialog.PASSWORD_WIDTH = 340;
ConnectionDialog.PORT_WIDTH = 90;
ConnectionDialog.ROW_GAP = 8;
ConnectionDialog.MAX_PORT = 65535;
ConnectionDialog.NEW = { id: "", name: "", kind: "mysql", host: "127.0.0.1", port: 3306, user: "root", database: "", useTls: false, keepPassword: true };

// connection: null for a new one
ConnectionDialog.open = function (connection) {

    const isNew = !connection;
    const data = Object.assign({}, ConnectionDialog.NEW, connection || {});
    const fields = {};
    const buttons = [];

    if (!isNew) {
        buttons.push({ key: "delete", type: "icon", align: "left", iconFile: lineIcon("trash", COLORS.danger), ariaLabel: "Delete the connection", ask: "Click again to delete it.", onClick: function () { return ConnectionDialog.deleteConnection(data); } });
    }
    buttons.push({ key: "test", text: "Test", type: "secondary", align: "left", onClick: function (dialog) { return ConnectionDialog.test(dialog, fields, data); } });
    buttons.push({ key: "cancel", text: "Cancel", type: "secondary" });
    buttons.push({ key: "save", text: "Save", type: "primary", onClick: function (dialog) { return ConnectionDialog.save(dialog, fields, data); } });

    return Dialog({
        styleName: STYLE_NAME,
        width: ConnectionDialog.WIDTH,
        titleText: isNew ? "New connection" : "Edit connection",
        content: function () { ConnectionDialog.createFields(fields, data); },
        buttons: buttons,
    });

};

// A text field of the minimal theme, its title over it
ConnectionDialog.createField = function (titleText, value, params = {}) {
    return TextField(Object.assign({
        width: "100%",
        styleName: STYLE_NAME,
        titleText: titleText,
        placeholder: "",
        value: value,
        maxLength: 255,
    }, params));
};

ConnectionDialog.createFields = function (fields, data) {

    fields.name = ConnectionDialog.createField("Name", data.name, { placeholder: "Ex: local, the shop server" });

    // GROUP: The host and its port in a row
    HGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
        fields.host = ConnectionDialog.createField("Host", data.host, { placeholder: "127.0.0.1" });
        fields.host.css = { minWidth: "0px" };
        fields.port = ConnectionDialog.createField("Port", String(data.port), { width: ConnectionDialog.PORT_WIDTH, maxLength: 5 });
        fields.port.shrink = 0;
    endGroup();

    fields.user = ConnectionDialog.createField("User", data.user, { maxLength: 80 });

    const hasKeptPassword = Boolean(data.id && data.keepPassword);
    fields.password = PasswordField({
        width: "100%",
        styleName: STYLE_NAME,
        titleText: "Password",
        placeholder: hasKeptPassword ? "Kept (empty: it stays as it is)" : "",
        required: 0,
        minLength: 0,
        maxLength: 200,
        warningText: "",
    });

    fields.database = ConnectionDialog.createField("Database", data.database, { placeholder: "All databases", maxLength: 64 });

    fields.keepPassword = CheckBox({ styleName: STYLE_NAME, labelText: "Keep the password in " + getPasswordStoreName(), checked: data.keepPassword ? 1 : 0 });
    fields.useTls = CheckBox({ styleName: STYLE_NAME, labelText: "Use TLS (an encrypted connection)", checked: data.useTls ? 1 : 0 });

};

// The connection of the fields: { connection, password, error }
ConnectionDialog.readFields = function (fields, data) {
    const name = fields.name.getValue().trim();
    const host = fields.host.getValue().trim();
    const portText = fields.port.getValue().trim();
    const port = Number(portText);
    const answer = { connection: null, password: fields.password.getValue(), error: "" };
    if (!name) answer.error = "A connection needs a name.";
    else if (!host) answer.error = "A connection needs a host.";
    else if (!/^\d+$/.test(portText) || port < 1 || port > ConnectionDialog.MAX_PORT) answer.error = "The port is a number from 1 to " + ConnectionDialog.MAX_PORT + ".";
    answer.connection = {
        id: data.id,
        name: name,
        kind: data.kind,
        host: host,
        port: port,
        user: fields.user.getValue().trim(),
        database: fields.database.getValue().trim(),
        useTls: Boolean(fields.useTls.checked),
        keepPassword: Boolean(fields.keepPassword.checked),
    };
    return answer;
};

// WHY a promise of false: the dialog stays open and shows the answer
ConnectionDialog.test = function (dialog, fields, data) {
    const read = ConnectionDialog.readFields(fields, data);
    if (read.error) {
        dialog.setStatus(read.error, "error");
        return false;
    }
    dialog.setStatus("Connecting...", "info");
    const password = ConnectionDialog.getTestPassword(read.password, data);
    return Backend.testConnection(read.connection, password, data.id).then(function (version) {
        dialog.setStatus("It works: MySQL " + version, "success");
        return false;
    }, function (error) {
        dialog.setStatus(String(error), "error");
        return false;
    });
};

// The password a test sends: the typed one; null takes the kept one of a saved connection (Rust reads it by its id)
ConnectionDialog.getTestPassword = function (typed, data) {
    if (typed) return typed;
    if (data.id && App.passwords.has(data.id)) return App.passwords.get(data.id);
    if (data.id && data.keepPassword) return null;
    return "";
};

// The password Save sends: the typed one, or null (a kept password stays; with no box checked it is forgotten)
ConnectionDialog.getSavedPassword = function (typed, data, connection) {
    if (!connection.keepPassword) return null;
    if (typed) return typed;
    if (data.id && data.keepPassword) return null;
    return "";
};

ConnectionDialog.save = function (dialog, fields, data) {
    const read = ConnectionDialog.readFields(fields, data);
    if (read.error) {
        dialog.setStatus(read.error, "error");
        return false;
    }
    const password = ConnectionDialog.getSavedPassword(read.password, data, read.connection);
    return Backend.saveConnection(read.connection, password).then(function (saved) {
        // WHY in memory: a password that is not kept is not asked again in this run
        if (!saved.keepPassword && read.password) App.passwords.set(saved.id, read.password);
        if (saved.keepPassword) App.passwords.delete(saved.id);
        onConnectionSaved(saved);
        return true;
    }, function (error) {
        dialog.setStatus(String(error), "error");
        return false;
    });
};

ConnectionDialog.deleteConnection = function (data) {
    return Backend.deleteConnection(data.id).then(function () {
        onConnectionDeleted(data.id);
        return true;
    }, function (error) {
        showError(error);
        return false;
    });
};

// A promise of the password (null: the question was closed)
ConnectionDialog.askPassword = function (connection) {
    return new Promise(function (resolve) {
        let password = null;
        let field = null;
        Dialog({
            styleName: STYLE_NAME,
            width: ConnectionDialog.PASSWORD_WIDTH,
            titleText: "The password of " + connection.name,
            messageText: describeConnection(connection),
            content: function () {
                field = PasswordField({ width: "100%", styleName: STYLE_NAME, titleText: "Password", placeholder: "", required: 0, minLength: 0, maxLength: 200, warningText: "" });
            },
            buttons: [
                { key: "cancel", text: "Cancel", type: "secondary" },
                { key: "connect", text: "Connect", type: "primary", onClick: function () { password = field.getValue(); } },
            ],
            onClose: function () { resolve(password); },
        });
    });
};
