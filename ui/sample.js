/* Bismillah */

/*

sample.js - Ozden DB v0.3

THE SAMPLE ANSWERS: the commands of backend.js answered in a browser (no Rust, no server), so the page can be drawn,
tried and photographed. The data is a small copy of tools/sample-shop.sql: the database "shop" with its customers
(1 284 rows), a table of two key columns, a table with no key, a view and a table of odd names.
The page in a browser: http://127.0.0.1:5505/__projects/ozden-db/ui/index.html (?empty: no connection yet;
?dark / ?light: the theme of the window).

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const Sample = {};

Sample.WAIT = 60; // ms: an answer comes a little later, as from a server
Sample.QUERY_WAIT = 400; // ms: a query runs long enough to see its Stop button
Sample.VERSION = "8.4.3";
Sample.CUSTOMER_COUNT = 1284;
Sample.FIRST_NAMES = ["Ayşe", "John", "Elif", "Marco", "Zeynep", "Lena", "Mehmet", "Sofia", "Can", "Emma", "Deniz"];
Sample.LAST_NAMES = ["Yılmaz", "Smith", "Kaya", "Rossi", "Demir", "Fischer", "Öz", "García", "Arslan", "Brown", "Şahin"];
Sample.CITIES = ["İstanbul", "Ankara", "İzmir", "London", "Roma", "Berlin", "Madrid", "Bursa", "Antalya", "Leeds"];
Sample.DATABASES = ["information_schema", "mysql", "performance_schema", "shop", "sys"];

Sample.connections = (location.search.includes("empty")) ? [] : [
    { id: "c1", name: "local", kind: "mysql", host: "127.0.0.1", port: 3306, user: "root", database: "", useTls: false, keepPassword: true },
];

const SAMPLE_MINUTE = 60000;
Sample.history = [
    { connectionId: "c1", database: "shop", sql: "SELECT city, COUNT(*) AS customers\nFROM customers\nGROUP BY city\nORDER BY customers DESC;", ranAt: Date.now() - 4 * SAMPLE_MINUTE },
    { connectionId: "c1", database: "shop", sql: "UPDATE products SET stock = stock + 10 WHERE category = 'book';", ranAt: Date.now() - 52 * SAMPLE_MINUTE },
    { connectionId: "c1", database: "shop", sql: "SELECT o.id, c.name, o.ordered_on, o.status FROM orders o JOIN customers c ON c.id = o.customer_id WHERE o.status = 'new' ORDER BY o.ordered_on DESC LIMIT 50;", ranAt: Date.now() - 3 * 60 * SAMPLE_MINUTE },
    { connectionId: "c1", database: "shop", sql: "SHOW CREATE TABLE order_items;", ranAt: Date.now() - 2 * 24 * 60 * SAMPLE_MINUTE },
];

// The SSH servers the sample knows, and the key every new one shows
Sample.knownHosts = new Set();
Sample.HOST_KEY = "SHA256:q3Nf8mZbV0xTqk7nL2pE1wYcR5uJ9dHs4aGiK6oBtXM";

Sample.later = function (value, ms = Sample.WAIT) {
    return new Promise(function (resolve) { setTimeout(function () { resolve(value); }, ms); });
};

Sample.fail = function (text, ms = Sample.WAIT) {
    return new Promise(function (resolve, reject) { setTimeout(function () { reject(text); }, ms); });
};

Sample.answer = function (command, args) {
    const handler = Sample.commands[command];
    if (!handler) return Sample.fail("The sample has no command " + command + ".");
    return handler(args);
};

// *** THE TABLES: a column is [name, kind, typeName, isNullable, defaultValue, isAuto]

Sample.column = function (name, kind, typeName, isNullable = 0, defaultValue = null, isAuto = 0) {
    return { name: name, kind: kind, typeName: typeName, isKey: false, isNullable: Boolean(isNullable), defaultValue: defaultValue, isAuto: Boolean(isAuto) };
};

Sample.makeCustomer = function (n) {
    const first = Sample.FIRST_NAMES[n % Sample.FIRST_NAMES.length];
    const last = Sample.LAST_NAMES[(n * 7) % Sample.LAST_NAMES.length];
    const day = String(1 + n % 28).padStart(2, "0");
    const minute = String(n % 60).padStart(2, "0");
    const hasAvatar = (n % 6 == 0);
    return [
        String(n),
        first + " " + last,
        (n % 9 == 0) ? null : first.toLowerCase().normalize("NFD").replace(/[^a-z]/g, "") + n + "@example.com",
        Sample.CITIES[n % 10],
        "2026-11-" + day + " 09:" + minute + ":00",
        (n % 7 == 0) ? "0" : "1",
        ((n * 37) % 5000) + "." + String(n % 100).padStart(2, "0"),
        (n % 5 == 0) ? String(9007199254740993n + BigInt(n)) : null,
        (n % 4 == 0) ? '{"theme": "dark", "news": ' + (n % 8 == 0) + "}" : null,
        hasAvatar ? { binary: 8, hex: "89504E47" + n.toString(16).toUpperCase().padStart(8, "0") } : null,
    ];
};

Sample.makeTables = function () {
    const customers = [];
    for (let n = 1; n <= Sample.CUSTOMER_COUNT; n++) customers.push(Sample.makeCustomer(n));
    return {
        customers: {
            kind: "table",
            key: ["id"],
            columns: [
                Sample.column("id", "number", "int unsigned", 0, null, 1), Sample.column("name", "text", "varchar(80)"),
                Sample.column("email", "text", "varchar(120)", 1), Sample.column("city", "text", "varchar(40)"),
                Sample.column("created_at", "date", "datetime"), Sample.column("is_active", "number", "tinyint(1)", 0, "1"),
                Sample.column("balance", "number", "decimal(12,2)", 0, "0.00"), Sample.column("external_id", "number", "bigint unsigned", 1),
                Sample.column("preferences", "json", "json", 1), Sample.column("avatar", "binary", "varbinary(32)", 1),
            ],
            rows: customers,
        },
        order_items: {
            kind: "table",
            key: ["order_id", "product_id"],
            columns: [Sample.column("order_id", "number", "int unsigned"), Sample.column("product_id", "number", "int unsigned"), Sample.column("quantity", "number", "smallint")],
            rows: [["1", "4", "2"], ["1", "9", "1"], ["2", "4", "5"]],
        },
        log_lines: {
            kind: "table",
            key: [],
            columns: [Sample.column("logged_at", "date", "datetime"), Sample.column("line", "text", "varchar(200)")],
            rows: [["2026-11-02 09:00:00", "started"], ["2026-11-02 09:00:01", "ready"], ["2026-11-02 09:14:22", "stopped"]],
        },
        "odd `name": {
            kind: "table",
            key: ["id"],
            columns: [Sample.column("id", "number", "int"), Sample.column("select", "text", "varchar(20)"), Sample.column("<b>html</b>", "text", "varchar(60)", 1)],
            rows: [["1", "a word", "<img src=x onerror=alert(1)>"], ["2", "another", null]],
        },
        recent_orders: {
            kind: "view",
            key: [],
            columns: [Sample.column("id", "number", "int unsigned"), Sample.column("customer", "text", "varchar(80)"), Sample.column("total", "number", "decimal(12,2)")],
            rows: [["3000", "Emma Brown", "84.20"], ["2999", "Can Arslan", "12.00"]],
        },
    };
};
Sample.tables = Sample.makeTables();

// The text of a query after the comments at its start (the sample knows a statement by its first word)
Sample.withoutComments = function (sql) {
    return sql.replace(/^(\s*(--[^\n]*\n|#[^\n]*\n|\/\*[\s\S]*?\*\/))*/, "");
};

Sample.readOnlyReason = function (table) {
    if (table.kind == "view") return "A view: its rows are not changed here.";
    if (table.key.length == 0) return "No primary key: a row can not be found again to change it.";
    return "";
};

// A new row: the values given, an AUTO_INCREMENT value, the defaults. A text: the error of a value that is missing.
Sample.makeNewRow = function (table, values) {
    const given = new Map(values.map(function (edit) { return [edit.column, edit.value]; }));
    const row = [];
    for (const [index, column] of table.columns.entries()) {
        if (given.has(column.name)) row.push(given.get(column.name));
        else if (column.isAuto) row.push(String(1 + Math.max(0, ...table.rows.map(function (item) { return parseInt(item[index]) || 0; }))));
        else if (column.defaultValue !== null || column.isNullable) row.push(column.defaultValue);
        else return "Error 1364 (HY000): Field '" + column.name + "' doesn't have a default value";
    }
    return row;
};

Sample.findTable = function (database, name) {
    const table = Sample.tables[name];
    if (database != "shop" || !table) return null;
    return table;
};

// The sample knows one kind of condition: column = 'text' (or a number). Any other condition shows every row.
Sample.filterRows = function (table, filter) {
    if (filter.includes(";")) throw "The condition is one expression: it can not have a \";\" in it.";
    const match = filter.trim().match(/^`?(\w+)`?\s*=\s*'?([^']*)'?$/);
    if (!match) return table.rows;
    const index = table.columns.findIndex(function (column) { return column.name == match[1]; });
    if (index == -1) throw "Error 1054 (42S22): Unknown column '" + match[1] + "' in 'where clause'";
    return table.rows.filter(function (row) { return row[index] == match[2]; });
};

Sample.sortRows = function (table, rows, request) {
    const name = request.orderBy || table.key[0];
    const index = table.columns.findIndex(function (column) { return column.name == name; });
    if (index == -1) return rows;
    const isNumber = (table.columns[index].kind == "number");
    const sorted = rows.slice().sort(function (rowA, rowB) {
        const a = rowA[index];
        const b = rowB[index];
        if (a === null || b === null) return (a === null) - (b === null);
        if (isNumber) return parseFloat(a) - parseFloat(b);
        return String(a).localeCompare(String(b));
    });
    if (request.descending) sorted.reverse();
    return sorted;
};

// *** THE COMMANDS

Sample.commands = {

    list_connections: function () {
        return Sample.later(Sample.connections.slice());
    },

    save_connection: function (args) {
        const connection = Object.assign({}, args.connection);
        if (!connection.id) connection.id = "c" + Date.now();
        const index = Sample.connections.findIndex(function (item) { return item.id == connection.id; });
        if (index == -1) Sample.connections.push(connection);
        else Sample.connections[index] = connection;
        return Sample.later(connection);
    },

    delete_connection: function (args) {
        Sample.connections = Sample.connections.filter(function (item) { return item.id != args.id; });
        return Sample.later(null);
    },

    test_connection: function (args) {
        if (args.settings.host == "nowhere") return Sample.fail("Error 2005 (HY000): Unknown MySQL server host 'nowhere'", 600);
        const ssh = args.settings.ssh;
        const sshServer = ssh ? ssh.host + ":" + ssh.port : "";
        if (ssh && args.acceptedHostKey == Sample.HOST_KEY) Sample.knownHosts.add(sshServer);
        if (ssh && !Sample.knownHosts.has(sshServer)) return Sample.fail("SSH_UNKNOWN_HOST_KEY " + Sample.HOST_KEY + " ssh-ed25519", 300);
        return Sample.later(Sample.VERSION, 300);
    },

    open_connection: function () {
        return Sample.later({ handle: 1, serverVersion: Sample.VERSION });
    },

    close_connection: function () {
        return Sample.later(null);
    },

    tree_children: function (args) {
        if (args.path.length == 0) {
            return Sample.later(Sample.DATABASES.map(function (name) { return { name: name, kind: "database", hasChildren: true }; }));
        }
        if (args.path[0] != "shop") return Sample.later([]);
        const names = Object.keys(Sample.tables).sort();
        return Sample.later(names.map(function (name) { return { name: name, kind: Sample.tables[name].kind, hasChildren: false }; }));
    },

    table_page: function (args) {
        const request = args.request;
        const table = Sample.findTable(request.database, request.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table '" + request.database + "." + request.table + "' doesn't exist");
        let rows;
        try {
            rows = Sample.sortRows(table, Sample.filterRows(table, request.filter || ""), request);
        } catch (error) {
            return Sample.fail(String(error));
        }
        const columns = table.columns.map(function (column) { return Object.assign({}, column, { isKey: table.key.includes(column.name) }); });
        const reason = Sample.readOnlyReason(table);
        const engine = (table.kind == "view") ? "" : "InnoDB";
        const info = { database: request.database, table: request.table, kind: table.kind, columns: columns, key: table.key, canEdit: (reason == ""), readOnlyReason: reason, engine: engine, isTransactional: (engine != "") };
        return Sample.later({ info: info, rows: rows.slice(request.offset, request.offset + request.limit), total: rows.length, offset: request.offset, millis: 8 });
    },

    table_structure: function (args) {
        const table = Sample.findTable(args.database, args.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table '" + args.database + "." + args.table + "' doesn't exist");
        const columns = table.columns.map(function (column) {
            return {
                name: column.name, typeName: column.typeName, isNullable: column.isNullable, isKey: table.key.includes(column.name),
                defaultValue: column.defaultValue, extra: column.isAuto ? "auto_increment" : "", comment: "",
            };
        });
        const lines = columns.map(function (column) {
            const isAuto = (column.extra == "auto_increment");
            const defaultPart = (column.defaultValue !== null) ? " DEFAULT '" + column.defaultValue + "'" : "";
            return "  `" + column.name + "` " + column.typeName + (column.isNullable ? " DEFAULT NULL" : " NOT NULL") + defaultPart + (isAuto ? " AUTO_INCREMENT" : "");
        });
        if (table.key.length) lines.push("  PRIMARY KEY (" + table.key.map(function (name) { return "`" + name + "`"; }).join(",") + ")");
        const createSql = "CREATE TABLE `" + args.table + "` (\n" + lines.join(",\n") + "\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci";
        return Sample.later({ database: args.database, table: args.table, kind: table.kind, columns: columns, createSql: createSql });
    },

    // All or nothing, as the server: every row is found and every new row has its values before anything changes
    save_changes: function (args) {
        const table = Sample.findTable(args.database, args.table);
        const edits = args.edits;
        const indexOf = function (name) { return table.columns.findIndex(function (column) { return column.name == name; }); };
        const keyIndexes = table.key.map(indexOf);
        const findRow = function (key) {
            return table.rows.find(function (item) { return keyIndexes.every(function (index, i) { return item[index] == key[i]; }); });
        };
        const keys = edits.updates.map(function (change) { return change.key; }).concat(edits.deletes);
        if (!keys.every(findRow)) return Sample.fail("A changed row is not in the table any more (another session changed or deleted it). Nothing is saved: show the rows again.");
        const newRows = [];
        for (const values of edits.inserts) {
            const row = Sample.makeNewRow(table, values);
            if (typeof row == "string") return Sample.fail(row);
            newRows.push(row);
        }
        edits.updates.forEach(function (change) {
            const row = findRow(change.key);
            change.values.forEach(function (edit) { row[indexOf(edit.column)] = edit.value; });
        });
        edits.deletes.forEach(function (key) { table.rows.splice(table.rows.indexOf(findRow(key)), 1); });
        newRows.forEach(function (row) { table.rows.push(row); });
        return Sample.later(edits.updates.length + edits.deletes.length + edits.inserts.length);
    },

    run_query: function (args) {
        const run = function (results, error, more = {}) {
            return Sample.later(Object.assign({ results: results, error: error, millis: 3, everyRow: false, warnings: [], notice: null }, more), Sample.QUERY_WAIT);
        };
        const changed = function (count) {
            return { hasRows: false, columns: [], rows: [], rowCount: 0, affectedRows: count, lastInsertId: null, warnings: 0 };
        };
        if (args.sql.includes("emial")) {
            return run([], "Error 1054 (42S22): Unknown column 'emial' in 'field list'");
        }
        // WHY: the safe updates of the server, as run_query of Rust answers them
        const sql = Sample.withoutComments(args.sql);
        const isEveryRow = /^\s*(update|delete)\b/i.test(sql) && !/\b(where|limit)\b/i.test(sql);
        if (isEveryRow && !args.allowEveryRow) {
            return run([], "Error 1175 (HY000): This UPDATE or DELETE has no WHERE on a key column and no LIMIT: it may change every row of its table.", { everyRow: true });
        }
        if (/^\s*start transaction/i.test(sql) && !/\bcommit\b/i.test(sql)) {
            return run([changed(0), changed(1)], null, { notice: "The run left a transaction open (START TRANSACTION, or autocommit = 0, without COMMIT): Ozden DB took it back, so its changes are not saved. Write COMMIT in the same run to keep them." });
        }
        if (/^\s*(update|insert|delete)/i.test(sql)) {
            return run([changed(isEveryRow ? Sample.CUSTOMER_COUNT : 1)], null);
        }
        const columns = [Sample.column("city", "text", "varchar"), Sample.column("customers", "number", "bigint")];
        const rows = [["İstanbul", "129"], ["Ankara", "129"], ["İzmir", "129"], ["London", "128"], ["Roma", "128"]];
        return run([{ hasRows: true, columns: columns, rows: rows, rowCount: rows.length, affectedRows: 0, lastInsertId: null, warnings: 0 }], null);
    },

    cancel_query: function () {
        return Sample.later(true);
    },

    list_history: function (args) {
        return Sample.later(Sample.history.filter(function (item) { return item.connectionId == args.connectionId; }));
    },

    add_history: function (args) {
        const sql = args.sql.trim();
        if (!sql || /identified|password/i.test(sql)) return Sample.later(false);
        Sample.history = Sample.history.filter(function (item) { return !(item.connectionId == args.connectionId && item.database == args.database && item.sql == sql); });
        Sample.history.unshift({ connectionId: args.connectionId, database: args.database, sql: sql, ranAt: Date.now() });
        return Sample.later(true);
    },

    clear_history: function (args) {
        Sample.history = Sample.history.filter(function (item) { return item.connectionId != args.connectionId; });
        return Sample.later(null);
    },

    // No file is written in a browser: the answer is the count of the rows an export would write
    export_table: function (args) {
        const request = args.request;
        const table = Sample.findTable(request.database, request.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table '" + request.database + "." + request.table + "' doesn't exist");
        try {
            return Sample.later(Sample.filterRows(table, request.filter || "").length);
        } catch (error) {
            return Sample.fail(String(error));
        }
    },

    export_query: function (args) {
        const withoutComments = Sample.withoutComments(args.sql);
        if (!/^\s*(select|with|show|desc|explain|table|values|\()/i.test(withoutComments)) {
            return Sample.fail("An export runs a statement that reads rows (SELECT, SHOW...).");
        }
        return Sample.later(5);
    },

};
