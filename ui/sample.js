/* Bismillah */

/*

sample.js - Ozden DB v0.1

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

// *** THE TABLES: a column is [name, kind, typeName, isNullable]

Sample.column = function (name, kind, typeName, isNullable = 0) {
    return { name: name, kind: kind, typeName: typeName, isKey: false, isNullable: Boolean(isNullable) };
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
                Sample.column("id", "number", "int unsigned"), Sample.column("name", "text", "varchar(80)"),
                Sample.column("email", "text", "varchar(120)", 1), Sample.column("city", "text", "varchar(40)"),
                Sample.column("created_at", "date", "datetime"), Sample.column("is_active", "number", "tinyint(1)"),
                Sample.column("balance", "number", "decimal(12,2)"), Sample.column("external_id", "number", "bigint unsigned", 1),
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

Sample.readOnlyReason = function (table) {
    if (table.kind == "view") return "A view: its rows are not changed here.";
    if (table.key.length == 0) return "No primary key: a row can not be found again to change it.";
    return "";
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
        const info = { database: request.database, table: request.table, kind: table.kind, columns: columns, key: table.key, canEdit: (reason == ""), readOnlyReason: reason };
        return Sample.later({ info: info, rows: rows.slice(request.offset, request.offset + request.limit), total: rows.length, offset: request.offset, millis: 8 });
    },

    save_changes: function (args) {
        const table = Sample.findTable(args.database, args.table);
        const keyIndexes = table.key.map(function (name) { return table.columns.findIndex(function (column) { return column.name == name; }); });
        for (const change of args.changes) {
            const row = table.rows.find(function (item) { return keyIndexes.every(function (index, i) { return item[index] == change.key[i]; }); });
            if (!row) return Sample.fail("A row was not found by its key (it was changed or deleted since it was read): nothing is saved.");
            change.values.forEach(function (edit) {
                const index = table.columns.findIndex(function (column) { return column.name == edit.column; });
                row[index] = edit.value;
            });
        }
        return Sample.later(args.changes.length);
    },

    run_query: function (args) {
        if (args.sql.includes("emial")) {
            return Sample.later({ results: [], error: "Error 1054 (42S22): Unknown column 'emial' in 'field list'", millis: 2 }, Sample.QUERY_WAIT);
        }
        if (/^\s*(update|insert|delete)/i.test(args.sql)) {
            return Sample.later({ results: [{ hasRows: false, columns: [], rows: [], rowCount: 0, affectedRows: 1, lastInsertId: null }], error: null, millis: 3 }, Sample.QUERY_WAIT);
        }
        const columns = [Sample.column("city", "text", "varchar"), Sample.column("customers", "number", "bigint")];
        const rows = [["İstanbul", "129"], ["Ankara", "129"], ["İzmir", "129"], ["London", "128"], ["Roma", "128"]];
        return Sample.later({ results: [{ hasRows: true, columns: columns, rows: rows, rowCount: rows.length, affectedRows: 0, lastInsertId: null }], error: null, millis: 4 }, Sample.QUERY_WAIT);
    },

    cancel_query: function () {
        return Sample.later(true);
    },

};
