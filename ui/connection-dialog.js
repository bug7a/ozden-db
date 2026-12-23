/* Bismillah */

/*

connection-dialog.js - Ozden DB v0.4

THE DIALOGS OF A CONNECTION:
- ConnectionDialog.open(connection): a new connection (null) or the settings of a saved one. Test opens it and
  closes it (the version of the server, or the error); Save writes it into the list of the app; the trash deletes it.
  open(connection, errorText): the one that did not open, its error on top; Save tries it again.
- Its kind: a MySQL server, a PostgreSQL server (one database of it: the tree shows its schemas), or a SQLite
  database (a file of this computer: its file is chosen or made, and it has no host, password or SSH server). A new
  kind of server takes its own port and user when the fields hold the ones of the other kind.
- The password: kept in the store of the system (the Keychain of macOS...) when its box is checked, never in the
  file of the list. An empty field of a saved connection keeps the kept password as it is; one that kept none
  takes the password given in this run, or asks it before Save (an empty password is never kept without a word).
- Read only: nothing is written through the connection (the lock is in Rust, core/src/read_only.rs; the page only hides
  what would be refused). A server has one more lock, which the dialog names: a user that may only read.
- An SSH tunnel: the server the connection goes through (host, port, user, and how the user logs in: a password, a
  key file, or the keys of the SSH agent of the computer). Its secret (the password of the SSH user, or the passphrase
  of the key file; none with the agent) is kept as the password, under the same box.
- ConnectionDialog.askSecrets(connection): the password (and the SSH secret) of a connection that keeps none, once
  in a run of the app (app.js keeps them in memory only).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const ConnectionDialog = {};

ConnectionDialog.WIDTH = 400;
// The name of the connection of the sample database (a shop in a SQLite file of the app)
ConnectionDialog.SAMPLE_NAME = "Sample shop";
ConnectionDialog.PASSWORD_WIDTH = 340;
ConnectionDialog.PORT_WIDTH = 90;
ConnectionDialog.ROW_GAP = 8;
ConnectionDialog.MAX_PORT = 65535;
ConnectionDialog.SSH_PORT = 22;
ConnectionDialog.NEW = { id: "", name: "", kind: "mysql", host: "127.0.0.1", port: 3306, user: "root", file: "", database: "", useTls: false, keepPassword: true, ssh: null, readOnly: false };
ConnectionDialog.KIND_WIDTH = 120;
// The kinds of database (KINDS of Rust)
ConnectionDialog.KINDS = [
    { value: "mysql", label: "MySQL" },
    { value: "postgres", label: "PostgreSQL" },
    { value: "sqlite", label: "SQLite" },
];
// The port, the user and the database field of each kind of server
ConnectionDialog.SERVER_KINDS = {
    mysql: { port: 3306, user: "root", databaseHint: "All databases" },
    postgres: { port: 5432, user: "postgres", databaseHint: "postgres (one database: its schemas are shown)" },
};
// The kinds whose database is a file of this computer (FILE_KINDS of Rust)
ConnectionDialog.FILE_KINDS = ["sqlite"];
// The end of the name of a database file, taken off when the file names a new connection
const FILE_ENDING = /\.(sqlite3?|db3?|s3db)$/i;
ConnectionDialog.NEW_SSH = { host: "", port: 22, user: "", keyFile: "", useAgent: false };
ConnectionDialog.LOGIN_WIDTH = 140;
// What "Read only" does, under its box (a file: SQLite opens it read only, so there is nothing more to say)
ConnectionDialog.READ_ONLY_NOTES = {
    server: "Ozden DB runs only what reads, and asks the server to refuse the rest. The sure lock is a user of the server that may only read.",
    file: "The file is opened read only: nothing can write to it from here.",
};
// How the SSH user logs in (the value of the box "Log in with")
ConnectionDialog.LOGINS = [
    { value: "password", label: "Password" },
    { value: "keyFile", label: "Key file" },
    { value: "agent", label: "SSH agent" },
];

// connection: null for a new one. errorText: it did not open, and why (the dialog says it and Save tries again)
ConnectionDialog.open = function (connection, errorText = "") {

    const isNew = !connection;
    const data = Object.assign({}, ConnectionDialog.NEW, connection || {});
    const fields = {};
    const buttons = [];

    if (!isNew) {
        buttons.push({ key: "delete", type: "icon", align: "left", iconFile: lineIcon("trash", COLORS.danger), ariaLabel: "Delete the connection", ask: "Click again to delete it.", onClick: function () { return ConnectionDialog.deleteConnection(data); } });
    }
    buttons.push({ key: "test", text: "Test", type: "secondary", align: "left", onClick: function (dialog) { return ConnectionDialog.test(dialog, fields, data); } });
    buttons.push({ key: "cancel", text: "Cancel", type: "secondary" });
    buttons.push({ key: "save", text: errorText ? "Save and try again" : "Save", type: "primary", onClick: function (dialog) { return ConnectionDialog.save(dialog, fields, data); } });

    const dialog = Dialog({
        styleName: STYLE_NAME,
        width: ConnectionDialog.WIDTH,
        titleText: isNew ? "New connection" : "Edit connection",
        content: function () { ConnectionDialog.createFields(fields, data); },
        buttons: buttons,
        onClose: function (self, reason, buttonKey) {
            const isChanged = (buttonKey == "save" || buttonKey == "delete");
            if (!isChanged) onEditCanceled();
        },
    });
    askBeforeFieldsAreLost(dialog);
    if (errorText) dialog.setStatus("It did not open: " + errorText, "error");
    // WHY kept: the buttons of the file say there what they did
    fields.dialog = dialog;
    return dialog;

};

// The database is a file of this computer: no host, no password, no SSH server
ConnectionDialog.usesFile = function (connection) {
    return ConnectionDialog.FILE_KINDS.includes(connection.kind);
};

// Ex: "MySQL", "SQLite"
ConnectionDialog.kindName = function (kind) {
    const found = ConnectionDialog.KINDS.find(function (item) { return item.value == kind; });
    return found ? found.label : kind;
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

    // GROUP: The name and the kind in a row
    HGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
        fields.name = ConnectionDialog.createField("Name", data.name, { placeholder: "Ex: local, the shop server" });
        fields.name.css = { minWidth: "0px" };
        fields.kind = SchemaDialog.createSelect("Kind", ConnectionDialog.KIND_WIDTH, {
            options: ConnectionDialog.KINDS,
            value: data.kind,
            onChange: function () {
                ConnectionDialog.showKindFields(fields);
                ConnectionDialog.fillServerDefaults(fields);
            },
        });
    endGroup();

    ConnectionDialog.createFileFields(fields, data);

    // GROUP: The server (seen with a kind of server)
    fields.serverGroup = VGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
    fields.serverGroup.css = { flexShrink: "0" };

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

    fields.database = ConnectionDialog.createField("Database", data.database, { placeholder: ConnectionDialog.serverKind(data.kind).databaseHint, maxLength: 64 });

    fields.keepPassword = CheckBox({ styleName: STYLE_NAME, labelText: "Keep the passwords in " + getPasswordStoreName(), checked: data.keepPassword ? 1 : 0 });
    fields.useTls = CheckBox({ styleName: STYLE_NAME, labelText: "Use TLS (an encrypted connection)", checked: data.useTls ? 1 : 0 });
    fields.useSsh = CheckBox({ styleName: STYLE_NAME, labelText: "Connect through an SSH server", checked: data.ssh ? 1 : 0, onChange: function (self) { fields.sshGroup.visible = self.checked; } });

    ConnectionDialog.createSshFields(fields, data);

    endGroup();

    fields.readOnly = CheckBox({ styleName: STYLE_NAME, labelText: "Read only (nothing is changed through it)", checked: data.readOnly ? 1 : 0, onChange: function (self) { fields.lblReadOnly.visible = self.checked; } });
    fields.lblReadOnly = Label({
        width: "100%",
        fontSize: SIZE.small,
        textColor: COLORS.softText,
        visible: data.readOnly ? 1 : 0,
        css: { whiteSpace: "normal" },
    });

    // WHY after the fields: objects made in a hidden group are not laid out (CLAUDE.md of js-components)
    ConnectionDialog.showKindFields(fields);

};

// GROUP: The file of a SQLite database and its buttons (seen with a kind of file)
ConnectionDialog.createFileFields = function (fields, data) {

    fields.fileGroup = VGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
    fields.fileGroup.css = { flexShrink: "0" };

        // GROUP: The file and its buttons in a row
        HGroup({ width: "100%", height: "auto", align: "left bottom", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
            fields.file = ConnectionDialog.createField("File", data.file || "", { placeholder: "Ex: ~/data/shop.sqlite", maxLength: 1000 });
            fields.file.css = { minWidth: "0px" };
            const btnChoose = createQuietButton("Choose...", "", function () { ConnectionDialog.chooseDatabaseFile(fields); });
            btnChoose.shrink = 0;
            const btnNew = createQuietButton("New file...", "", function () { ConnectionDialog.makeDatabaseFile(fields); });
            btnNew.shrink = 0;
        endGroup();

        // GROUP: What a file connection is, and the sample database to try the app with
        HGroup({ width: "100%", height: "auto", align: "left center", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
            Label({
                width: "auto",
                text: "The database is this file of this computer: no server and no password.",
                fontSize: SIZE.small,
                textColor: COLORS.softText,
                css: { whiteSpace: "normal", flex: "1 1 0", minWidth: "0px" },
            });
            const btnSample = createQuietButton("Sample shop", "", function () { ConnectionDialog.useSampleFile(fields); });
            btnSample.shrink = 0;
        endGroup();

    endGroup();

};

// The fields of the kind: the file, or the server
ConnectionDialog.showKindFields = function (fields) {
    const usesFile = ConnectionDialog.usesFile({ kind: fields.kind.getValue() });
    fields.fileGroup.visible = usesFile ? 1 : 0;
    fields.serverGroup.visible = usesFile ? 0 : 1;
    fields.lblReadOnly.plainText = usesFile ? ConnectionDialog.READ_ONLY_NOTES.file : ConnectionDialog.READ_ONLY_NOTES.server;
};

// The settings of a kind of server (a file kind: the ones of MySQL, never seen)
ConnectionDialog.serverKind = function (kind) {
    return ConnectionDialog.SERVER_KINDS[kind] || ConnectionDialog.SERVER_KINDS.mysql;
};

// WHY only a port and a user of another kind: a port or a user the person wrote stays
ConnectionDialog.fillServerDefaults = function (fields) {
    const kind = ConnectionDialog.serverKind(fields.kind.getValue());
    const others = Object.values(ConnectionDialog.SERVER_KINDS);
    const isOtherPort = others.some(function (other) { return String(other.port) == fields.port.getValue().trim(); });
    const isOtherUser = others.some(function (other) { return other.user == fields.user.getValue().trim(); });
    if (isOtherPort) fields.port.setValue(String(kind.port));
    if (isOtherUser) fields.user.setValue(kind.user);
    fields.database.setPlaceholder(kind.databaseHint);
};

// A file chosen names a new connection that has no name yet (Ex: "shop" for shop.sqlite)
ConnectionDialog.setFile = function (fields, path) {
    fields.file.setValue(path);
    if (fields.name.getValue().trim()) return;
    const fileName = path.split(/[\\/]/).pop().replace(FILE_ENDING, "");
    fields.name.setValue(fileName);
};

ConnectionDialog.chooseDatabaseFile = async function (fields) {
    try {
        const path = await Backend.chooseSqliteFile();
        if (path) ConnectionDialog.setFile(fields, path);
    } catch (error) {
        showError(error);
    }
};

// A new empty database file, where the person chooses (a file that is there is never written over)
ConnectionDialog.makeDatabaseFile = async function (fields) {
    try {
        const path = await Backend.chooseNewSqliteFile();
        if (!path) return;
        await Backend.newSqliteFile(path);
        ConnectionDialog.setFile(fields, path);
        if (fields.dialog) fields.dialog.setStatus("A new empty database. Save the connection, then add its tables.", "success");
    } catch (error) {
        if (fields.dialog) fields.dialog.setStatus(String(error), "error");
        else showError(error);
    }
};

// The sample database (a shop in a SQLite file of the app) as the file of this connection
ConnectionDialog.useSampleFile = async function (fields) {
    try {
        const path = await Backend.sampleSqliteFile();
        if (!fields.name.getValue().trim()) fields.name.setValue(ConnectionDialog.SAMPLE_NAME);
        ConnectionDialog.setFile(fields, path);
        if (fields.dialog) fields.dialog.setStatus("The sample database of the app: a shop (customers, products, orders). Save the connection to open it.", "success");
    } catch (error) {
        if (fields.dialog) fields.dialog.setStatus(String(error), "error");
        else showError(error);
    }
};

// GROUP: The SSH server (seen when its box is checked). The host and the port above are then the database server as
// the SSH server sees it (127.0.0.1: the SSH server itself).
ConnectionDialog.createSshFields = function (fields, data) {

    const ssh = Object.assign({}, ConnectionDialog.NEW_SSH, data.ssh || {});
    const hasKeptSecret = Boolean(data.id && data.keepPassword && ConnectionDialog.needsSshSecret(data.ssh));

    fields.sshGroup = VGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
    fields.sshGroup.css = { flexShrink: "0" };

        // GROUP: The SSH host and its port in a row
        HGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
            fields.sshHost = ConnectionDialog.createField("SSH host", ssh.host, { placeholder: "Ex: db.example.com" });
            fields.sshHost.css = { minWidth: "0px" };
            fields.sshPort = ConnectionDialog.createField("SSH port", String(ssh.port), { width: ConnectionDialog.PORT_WIDTH, maxLength: 5 });
            fields.sshPort.shrink = 0;
        endGroup();

        // GROUP: The SSH user and how it logs in, in a row
        HGroup({ width: "100%", height: "auto", align: "left top", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
            fields.sshUser = ConnectionDialog.createField("SSH user", ssh.user, { maxLength: 80 });
            fields.sshUser.css = { minWidth: "0px" };
            fields.sshLogin = SchemaDialog.createSelect("Log in with", ConnectionDialog.LOGIN_WIDTH, {
                options: ConnectionDialog.LOGINS,
                value: ConnectionDialog.findLogin(ssh),
                onChange: function () { ConnectionDialog.showLoginFields(fields); },
            });
        endGroup();

        // GROUP: The key file and its button in a row
        fields.sshKeyRow = HGroup({ width: "100%", height: "auto", align: "left bottom", gap: ConnectionDialog.ROW_GAP, clipContent: 0 });
            fields.sshKeyFile = ConnectionDialog.createField("Key file", ssh.keyFile, { placeholder: "Ex: ~/.ssh/id_ed25519", maxLength: 1000 });
            fields.sshKeyFile.css = { minWidth: "0px" };
            const btnChoose = createQuietButton("Choose...", "", function () { ConnectionDialog.chooseKeyFile(fields); });
            btnChoose.shrink = 0;
        endGroup();

        fields.sshSecret = PasswordField({
            width: "100%",
            styleName: STYLE_NAME,
            titleText: "SSH password",
            placeholder: hasKeptSecret ? "Kept (empty: it stays as it is)" : "",
            required: 0,
            minLength: 0,
            maxLength: 200,
            warningText: "",
        });

        // LABEL: What the SSH agent is (seen with it)
        fields.lblAgent = Label({
            width: "100%",
            text: "The keys of the SSH agent of this computer (ssh-add) are offered to the server; the agent signs, so no key or password is given or kept here.",
            fontSize: SIZE.small,
            textColor: COLORS.softText,
            css: { whiteSpace: "normal" },
        });

    endGroup();

    // WHY after the fields: objects made in a hidden group are not laid out (CLAUDE.md of js-components)
    ConnectionDialog.showLoginFields(fields);
    fields.sshGroup.visible = data.ssh ? 1 : 0;

};

// The value of the box "Log in with" of an SSH server
ConnectionDialog.findLogin = function (ssh) {
    if (ssh.useAgent) return "agent";
    if (ssh.keyFile) return "keyFile";
    return "password";
};

// A password or the passphrase of a key file is given for this SSH server (none without one, none with the agent)
ConnectionDialog.needsSshSecret = function (ssh) {
    return Boolean(ssh) && !ssh.useAgent;
};

// The fields of the way the SSH user logs in: the key file, its passphrase or the password, a word on the agent
ConnectionDialog.showLoginFields = function (fields) {
    const login = fields.sshLogin.getValue();
    fields.sshKeyRow.visible = (login == "keyFile") ? 1 : 0;
    fields.sshSecret.visible = (login == "agent") ? 0 : 1;
    fields.sshSecret.setTitleText(login == "keyFile" ? "The passphrase of the key (empty: it has none)" : "SSH password");
    fields.lblAgent.visible = (login == "agent") ? 1 : 0;
};

ConnectionDialog.chooseKeyFile = async function (fields) {
    try {
        const path = await Backend.chooseKeyFile();
        if (path) fields.sshKeyFile.setValue(path);
    } catch (error) {
        showError(error);
    }
};

// A port of a field: its number, or 0 when it is not one
ConnectionDialog.readPort = function (field) {
    const text = field.getValue().trim();
    const port = Number(text);
    const isPort = /^\d+$/.test(text) && port >= 1 && port <= ConnectionDialog.MAX_PORT;
    return isPort ? port : 0;
};

// The SSH server of the fields (null without its box) and the first error of them ("" when none)
ConnectionDialog.readSshFields = function (fields) {
    if (!fields.useSsh.checked) return { ssh: null, error: "" };
    const login = fields.sshLogin.getValue();
    const ssh = {
        host: fields.sshHost.getValue().trim(),
        port: ConnectionDialog.readPort(fields.sshPort),
        user: fields.sshUser.getValue().trim(),
        // WHY only for "Key file": Rust logs in with a password when it is empty
        keyFile: (login == "keyFile") ? fields.sshKeyFile.getValue().trim() : "",
        useAgent: (login == "agent"),
    };
    let error = "";
    if (!ssh.host) error = "The SSH server needs a host.";
    else if (!ssh.port) error = "The SSH port is a number from 1 to " + ConnectionDialog.MAX_PORT + ".";
    else if (!ssh.user) error = "The SSH server needs a user.";
    else if (login == "keyFile" && !ssh.keyFile) error = "Choose the key file of the SSH user.";
    return { ssh: ssh, error: error };
};

// The connection of the fields: { connection, password, sshSecret, error }
ConnectionDialog.readFields = function (fields, data) {
    const kind = fields.kind.getValue();
    if (ConnectionDialog.usesFile({ kind: kind })) return ConnectionDialog.readFileFields(fields, data, kind);
    const name = fields.name.getValue().trim();
    const host = fields.host.getValue().trim();
    const port = ConnectionDialog.readPort(fields.port);
    const sshRead = ConnectionDialog.readSshFields(fields);
    const answer = { connection: null, password: fields.password.getValue(), sshSecret: fields.sshSecret.getValue(), error: "" };
    if (!name) answer.error = "A connection needs a name.";
    else if (!host) answer.error = "A connection needs a host.";
    else if (!port) answer.error = "The port is a number from 1 to " + ConnectionDialog.MAX_PORT + ".";
    else answer.error = sshRead.error;
    answer.connection = {
        id: data.id,
        name: name,
        kind: kind,
        host: host,
        port: port,
        user: fields.user.getValue().trim(),
        file: "",
        database: fields.database.getValue().trim(),
        useTls: Boolean(fields.useTls.checked),
        keepPassword: Boolean(fields.keepPassword.checked),
        ssh: sshRead.ssh,
        readOnly: Boolean(fields.readOnly.checked),
    };
    return answer;
};

// A connection to a file: its name and its file (no password, no SSH server)
ConnectionDialog.readFileFields = function (fields, data, kind) {
    const name = fields.name.getValue().trim();
    const file = fields.file.getValue().trim();
    const answer = { connection: null, password: null, sshSecret: null, error: "" };
    if (!name) answer.error = "A connection needs a name.";
    else if (!file) answer.error = "Choose the file of the database.";
    answer.connection = { id: data.id, name: name, kind: kind, host: "", port: 0, user: "", file: file, database: "", useTls: false, keepPassword: false, ssh: null, readOnly: Boolean(fields.readOnly.checked) };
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
    const password = ConnectionDialog.getTestSecret(read.password, data, App.passwords);
    const sshSecret = ConnectionDialog.getTestSecret(read.sshSecret, data, App.sshSecrets);
    const connect = function (acceptedHostKey) {
        return Backend.testConnection(read.connection, password, sshSecret, data.id, acceptedHostKey);
    };
    return connectTrusting(read.connection.ssh, connect).then(function (version) {
        dialog.setStatus("It works: " + ConnectionDialog.kindName(read.connection.kind) + " " + version, "success");
        return false;
    }, function (error) {
        dialog.setStatus(String(error), "error");
        return false;
    });
};

// A secret a test sends: the typed one; null takes the kept one of a saved connection (Rust reads it by its id).
// memory: App.passwords or App.sshSecrets (the secrets given in this run)
ConnectionDialog.getTestSecret = function (typed, data, memory) {
    if (typed) return typed;
    if (data.id && memory.has(data.id)) return memory.get(data.id);
    if (data.id && data.keepPassword) return null;
    return "";
};

// A secret Save sends: the typed one; null keeps the kept one as it is (with no box checked it is forgotten); with
// none kept yet, the one given in this run (memory: App.passwords or App.sshSecrets); undefined: none is known, it is
// asked before Save. A new connection keeps its field as it is written: empty is a password too (root without one).
ConnectionDialog.getSavedSecret = function (typed, hasKept, connection, memory) {
    if (!connection.keepPassword) return null;
    if (typed) return typed;
    if (hasKept) return null;
    if (!connection.id) return "";
    if (memory.has(connection.id)) return memory.get(connection.id);
    return undefined;
};

ConnectionDialog.save = async function (dialog, fields, data) {
    const read = ConnectionDialog.readFields(fields, data);
    if (read.error) {
        dialog.setStatus(read.error, "error");
        return false;
    }
    const hasKept = Boolean(data.id && data.keepPassword);
    let password = ConnectionDialog.getSavedSecret(read.password, hasKept, read.connection, App.passwords);
    const needsSshSecret = ConnectionDialog.needsSshSecret(read.connection.ssh);
    let sshSecret = needsSshSecret ? ConnectionDialog.getSavedSecret(read.sshSecret, hasKept && ConnectionDialog.needsSshSecret(data.ssh), read.connection, App.sshSecrets) : null;
    // WHY asked: the box was checked after the connection was saved without its passwords, and their fields are empty;
    // an empty password kept without a word is refused by the server at every open
    if (password === undefined || sshSecret === undefined) {
        const asked = await ConnectionDialog.askSecrets(read.connection, {
            password: password === undefined,
            ssh: sshSecret === undefined,
            messageText: "Write the passwords to keep in " + getPasswordStoreName() + " (an empty one is kept empty).",
            confirmText: "Save",
        });
        if (!asked) return false;
        if (password === undefined) password = asked.password;
        if (sshSecret === undefined) sshSecret = asked.sshSecret;
    }
    return Backend.saveConnection(read.connection, password, sshSecret).then(function (saved) {
        // WHY in memory: a secret that is not kept is not asked again in this run
        if (!saved.keepPassword && read.password) App.passwords.set(saved.id, read.password);
        if (!saved.keepPassword && needsSshSecret && read.sshSecret) App.sshSecrets.set(saved.id, read.sshSecret);
        if (saved.keepPassword) App.passwords.delete(saved.id);
        if (saved.keepPassword || !needsSshSecret) App.sshSecrets.delete(saved.id);
        onConnectionSaved(saved);
        return true;
    }, function (error) {
        dialog.setStatus(String(error), "error");
        return false;
    });
};

// WHY asked before Rust deletes it: the open connection closes with it, and its changed cells and open transactions
// would be lost without a word (another connection chosen asks the same)
ConnectionDialog.deleteConnection = async function (data) {
    const isOpen = Boolean(App.open && App.open.connection.id == data.id);
    const changedTabs = isOpen ? getChangedTabs() : [];
    if (changedTabs.length && !(await confirmLeave(changedTabs))) return false;
    try {
        await Backend.deleteConnection(data.id);
    } catch (error) {
        showError(error);
        return false;
    }
    onConnectionDeleted(data.id);
    return true;
};

ConnectionDialog.createSecretField = function (titleText) {
    return PasswordField({ width: "100%", styleName: STYLE_NAME, titleText: titleText, placeholder: "", required: 0, minLength: 0, maxLength: 200, warningText: "" });
};

// A promise of { password, sshSecret } (null: the question was closed). The SSH secret only for an SSH server that
// needs one (not with the SSH agent).
// ask: { password, ssh } (false: not asked, null in the answer), messageText (why they are asked), confirmText,
// onEdit (a button that closes the question and edits the connection)
ConnectionDialog.askSecrets = function (connection, ask = {}) {
    const isPasswordAsked = (ask.password !== false);
    const isSshAsked = ConnectionDialog.needsSshSecret(connection.ssh) && ask.ssh !== false;
    return new Promise(function (resolve) {
        let secrets = null;
        let passwordField = null;
        let sshField = null;
        const buttons = [
            { key: "cancel", text: "Cancel", type: "secondary" },
            { key: "connect", text: ask.confirmText || "Connect", type: "primary", onClick: function () { secrets = { password: passwordField ? passwordField.getValue() : null, sshSecret: sshField ? sshField.getValue() : null }; } },
        ];
        if (ask.onEdit) buttons.unshift({ key: "edit", text: "Edit…", type: "secondary", align: "left" });
        Dialog({
            styleName: STYLE_NAME,
            width: ConnectionDialog.PASSWORD_WIDTH,
            titleText: "The password of " + connection.name,
            messageText: ask.messageText || describeConnection(connection),
            content: function () {
                if (isPasswordAsked) passwordField = ConnectionDialog.createSecretField("Password");
                if (isSshAsked) sshField = ConnectionDialog.createSecretField(connection.ssh.keyFile ? "The passphrase of the SSH key" : "SSH password");
            },
            buttons: buttons,
            onClose: function (self, reason, buttonKey) {
                resolve(secrets);
                if (buttonKey == "edit") ask.onEdit();
            },
        });
    });
};
