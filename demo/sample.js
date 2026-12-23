/* Bismillah */

/*

sample.js - Ozden DB v0.4

THE SAMPLE ANSWERS: the commands of backend.js answered in a browser (no Rust, no server), so the page can be drawn,
tried and photographed. The data is a small copy of tools/sample-shop.sql: the database "shop" with its customers
(1 284 rows), their orders, a table of two key columns, a table with no key, a view and a table of odd names; the
foreign keys of orders and order_items. Three connections show them: MySQL (the database shop), PostgreSQL (the
schema public) and a SQLite file (main), each with the quotes, the types and the statements of its kind.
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
Sample.SQLITE_VERSION = "3.50.2";
Sample.POSTGRES_VERSION = "18.1";
// The version of the server of a kind (the sample data is the one of MySQL for every server)
Sample.versionOf = function (kind) {
    if (kind == "sqlite") return Sample.SQLITE_VERSION;
    if (kind == "postgres") return Sample.POSTGRES_VERSION;
    return Sample.VERSION;
};
Sample.CUSTOMER_COUNT = 1284;
Sample.FIRST_NAMES = ["Ayşe", "John", "Elif", "Marco", "Zeynep", "Lena", "Mehmet", "Sofia", "Can", "Emma", "Deniz"];
Sample.LAST_NAMES = ["Yılmaz", "Smith", "Kaya", "Rossi", "Demir", "Fischer", "Öz", "García", "Arslan", "Brown", "Şahin"];
Sample.CITIES = ["İstanbul", "Ankara", "İzmir", "London", "Roma", "Berlin", "Madrid", "Bursa", "Antalya", "Leeds"];
Sample.DATABASES = ["information_schema", "mysql", "performance_schema", "shop", "sys"];

Sample.connections = (location.search.includes("empty")) ? [] : [
    { id: "c1", name: "local", kind: "mysql", host: "127.0.0.1", port: 3306, user: "root", database: "", useTls: false, keepPassword: true },
    { id: "c2", name: "shop on PostgreSQL", kind: "postgres", host: "127.0.0.1", port: 5432, user: "postgres", database: "shop", useTls: false, keepPassword: true },
    { id: "c3", name: "shop.sqlite", kind: "sqlite", host: "", port: 0, user: "", file: "~/data/shop.sqlite", database: "", useTls: false, keepPassword: false },
];

// The tables of shop in each kind: the databases of its tree, the one that holds them, its quote of a name
Sample.KINDS = {
    mysql: { label: "MySQL", databases: Sample.DATABASES, home: "shop", quoteMark: "`" },
    postgres: { label: "PostgreSQL", databases: ["public"], home: "public", quoteMark: "\"" },
    sqlite: { label: "SQLite", databases: ["main"], home: "main", quoteMark: "\"" },
};
Sample.kind = "mysql"; // the kind of the open connection
Sample.isReadOnly = false; // the open connection is read only
Sample.isFirstList = true;

// WHY: the demo starts with its first example open (the app opens by itself only the connection that was open when
//     it was closed, and a browser keeps none). setTimeout: after the app has filled its list
Sample.openFirstExample = function () {
    setTimeout(function () {
        if (App.open || App.selConnection.value || Sample.connections.length == 0) return;
        App.selConnection.setValue(Sample.connections[0].id);
    }, 0);
};

Sample.kindInfo = function () {
    return Sample.KINDS[Sample.kind] || Sample.KINDS.mysql;
};

const SAMPLE_MINUTE = 60000;
Sample.history = [
    { connectionId: "c1", database: "shop", sql: "SELECT city, COUNT(*) AS customers\nFROM customers\nGROUP BY city\nORDER BY customers DESC;", ranAt: Date.now() - 4 * SAMPLE_MINUTE },
    { connectionId: "c1", database: "shop", sql: "UPDATE products SET stock = stock + 10 WHERE category = 'book';", ranAt: Date.now() - 52 * SAMPLE_MINUTE },
    { connectionId: "c1", database: "shop", sql: "SELECT o.id, c.name, o.ordered_on, o.status FROM orders o JOIN customers c ON c.id = o.customer_id WHERE o.status = 'new' ORDER BY o.ordered_on DESC LIMIT 50;", ranAt: Date.now() - 3 * 60 * SAMPLE_MINUTE },
    { connectionId: "c1", database: "shop", sql: "SHOW CREATE TABLE order_items;", ranAt: Date.now() - 2 * 24 * 60 * SAMPLE_MINUTE },
];

// The SSH servers the sample knows, and the key every new one shows
Sample.knownHosts = new Set();
Sample.savedTabs = new Map(); // the id of a connection -> its tabs
Sample.openTransactions = new Set(); // the sessions of the SQL tabs with a transaction open
Sample.openedFiles = []; // the paths take_opened_files gives (a browser opens no file from the system)
Sample.keptFiles = new Map(); // the token of a file chosen for a cell -> { binary, hex } (a browser reads no file)
// The first bytes of a PNG file: the sample "reads" one of this size
Sample.FILE_START = { binary: 2048, hex: "89504E470D0A1A0A0000000D49484452" };
Sample.HOST_KEY = "SHA256:q3Nf8mZbV0xTqk7nL2pE1wYcR5uJ9dHs4aGiK6oBtXM";

// What a read-only connection runs (in small: ALLOWED_WORDS of core/src/read_only.rs)
Sample.READING_WORDS = ["SELECT", "WITH", "SHOW", "DESCRIBE", "EXPLAIN", "USE", "SET", "START", "BEGIN", "COMMIT", "ROLLBACK"];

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

// *** THE STRUCTURE: what the driver answers, in small (the real statements are written by core/src/mysql_schema.rs)

Sample.quote = function (name) {
    const mark = Sample.kindInfo().quoteMark;
    return mark + String(name).split(mark).join(mark + mark) + mark;
};

// The type of a column as the kind of the open connection names it (the tables keep the types of MySQL)
Sample.typeOfKind = function (typeName) {
    if (Sample.kind == "postgres") return Sample.postgresType(typeName);
    if (Sample.kind == "sqlite") return Sample.sqliteType(typeName);
    return typeName;
};

Sample.postgresType = function (typeName) {
    if (/^(tiny|small)int/.test(typeName)) return "smallint";
    if (/^bigint/.test(typeName)) return "bigint";
    if (/^int/.test(typeName)) return "integer";
    if (typeName.startsWith("decimal")) return typeName.replace("decimal", "numeric");
    if (typeName == "datetime") return "timestamp";
    if (typeName == "json") return "jsonb";
    if (typeName.startsWith("enum")) return "text";
    if (/binary|blob/.test(typeName)) return "bytea";
    return typeName;
};

Sample.sqliteType = function (typeName) {
    if (/int/.test(typeName)) return "INTEGER";
    if (/^(decimal|numeric)/.test(typeName)) return "NUMERIC";
    if (/^(real|float|double)/.test(typeName)) return "REAL";
    if (/binary|blob/.test(typeName)) return "BLOB";
    return "TEXT";
};

// The columns of a table with the types of the kind
Sample.columnsOfKind = function (table) {
    return table.columns.map(function (column) {
        return Object.assign({}, column, { typeName: Sample.typeOfKind(column.typeName), isKey: table.key.includes(column.name) });
    });
};

Sample.definitionOf = function (column) {
    let defaultValue = { kind: column.isNullable ? "null" : "none" };
    if (column.defaultValue !== null) defaultValue = { kind: "text", value: column.defaultValue };
    return { name: column.name, typeName: column.typeName, isNullable: column.isNullable, default: defaultValue, isAuto: column.isAuto, onUpdate: "", comment: column.comment || "", charset: "", collation: "" };
};

Sample.indexesOf = function (table) {
    const primary = table.key.length ? [{ name: "PRIMARY", columns: table.key.slice(), isUnique: true, indexType: "BTREE" }] : [];
    return primary.concat(table.indexes || []);
};

Sample.columnSql = function (column) {
    if (Sample.kind != "mysql") return Sample.columnSqlOfKind(column);
    let sql = Sample.quote(column.name) + " " + column.typeName.trim().toLowerCase() + (column.isNullable ? " NULL" : " NOT NULL");
    if (column.default.kind == "null") sql += " DEFAULT NULL";
    if (column.default.kind == "text") sql += " DEFAULT '" + column.default.value.split("'").join("''") + "'";
    if (column.default.kind == "expression") sql += " DEFAULT " + column.default.value;
    if (column.isAuto) sql += " AUTO_INCREMENT";
    if (column.onUpdate) sql += " ON UPDATE " + column.onUpdate;
    if (column.comment) sql += " COMMENT '" + column.comment.split("'").join("''") + "'";
    return sql;
};

// A column of PostgreSQL or SQLite: no NULL word, no comment in it; an auto column of PostgreSQL is an identity
Sample.columnSqlOfKind = function (column) {
    let sql = Sample.quote(column.name) + " " + column.typeName.trim() + (column.isNullable ? "" : " NOT NULL");
    if (column.default.kind == "text") sql += " DEFAULT '" + column.default.value.split("'").join("''") + "'";
    if (column.default.kind == "expression") sql += " DEFAULT " + column.default.value;
    if (column.isAuto) sql += " GENERATED BY DEFAULT AS IDENTITY";
    return sql;
};

// { sql } or { error }
Sample.statementOf = function (database, table, change) {
    const target = Sample.quote(database) + "." + Sample.quote(table);
    const action = change.action;
    if (!table) return { error: "A table needs a name." };
    if (action == "addColumn" || action == "changeColumn") {
        const error = Sample.checkColumn(change.column);
        if (error) return { error: error };
    }
    if (action == "addColumn") {
        let position = "";
        if (change.after === "") position = " FIRST";
        if (change.after) position = " AFTER " + Sample.quote(change.after);
        return { sql: "ALTER TABLE " + target + " ADD COLUMN " + Sample.columnSql(change.column) + position };
    }
    if (action == "changeColumn") return Sample.changeColumnSql(target, change);
    if (action == "dropColumn") return { sql: "ALTER TABLE " + target + " DROP COLUMN " + Sample.quote(change.name) };
    if (action == "addIndex") return Sample.addIndexSql(table, target, change);
    if (action == "dropIndex") {
        if (Sample.kind != "mysql") return { sql: "DROP INDEX " + Sample.quote(database) + "." + Sample.quote(change.name) };
        return { sql: "ALTER TABLE " + target + " DROP INDEX " + Sample.quote(change.name) };
    }
    if (action == "renameTable") {
        if (Sample.kind != "mysql") return { sql: "ALTER TABLE " + target + " RENAME TO " + Sample.quote(change.newName) };
        return { sql: "RENAME TABLE " + target + " TO " + Sample.quote(database) + "." + Sample.quote(change.newName) };
    }
    if (action == "dropTable") return { sql: "DROP TABLE " + target };
    if (action == "createTable") return Sample.createTableSql(target, change.columns || []);
    return { error: "The sample has no change " + action + "." };
};

// The error of a column the sample can not write ("": it can)
Sample.checkColumn = function (column) {
    if (!column.name) return "A column needs a name.";
    if (!/^[a-z]+(\([0-9, ]+\))?( unsigned)?$/i.test(column.typeName.trim())) return "\"" + column.typeName + "\" is not a type this editor writes: write it in the SQL tab.";
    return "";
};

// MySQL writes the whole column again; PostgreSQL and SQLite rename it (the sample changes no type there)
Sample.changeColumnSql = function (target, change) {
    if (Sample.kind == "mysql") return { sql: "ALTER TABLE " + target + " CHANGE COLUMN " + Sample.quote(change.name) + " " + Sample.columnSql(change.column) };
    if (change.column.name == change.name) return { error: "Write a new name: the sample changes only the name of a column here." };
    return { sql: "ALTER TABLE " + target + " RENAME COLUMN " + Sample.quote(change.name) + " TO " + Sample.quote(change.column.name) };
};

// An index of PostgreSQL or SQLite is a statement of its own (a name of SQLite is needed: the sample makes one)
Sample.addIndexSql = function (table, target, change) {
    const columns = " (" + change.columns.map(Sample.quote).join(", ") + ")";
    if (Sample.kind == "mysql") {
        const named = change.name ? " " + Sample.quote(change.name) : "";
        return { sql: "ALTER TABLE " + target + " ADD " + (change.isUnique ? "UNIQUE INDEX" : "INDEX") + named + columns };
    }
    const name = change.name || table + "_" + change.columns.join("_") + "_idx";
    return { sql: "CREATE " + (change.isUnique ? "UNIQUE INDEX " : "INDEX ") + Sample.quote(name) + " ON " + target + columns };
};

// The key id of a new table, as each kind writes it
Sample.NEW_KEY = {
    mysql: "`id` INT UNSIGNED NOT NULL AUTO_INCREMENT",
    postgres: "\"id\" integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY",
    sqlite: "\"id\" INTEGER PRIMARY KEY",
};

// The new table with its key id, then its columns (the checks of the app: none named id, no two with one name)
Sample.createTableSql = function (target, columns) {
    const parts = [Sample.NEW_KEY[Sample.kind]];
    const seen = ["id"];
    for (const column of columns) {
        const error = Sample.checkColumn(column);
        if (error) return { error: error };
        const name = column.name.trim().toLowerCase();
        if (name == "id") return { error: "The table has its key id already: give the column another name." };
        if (seen.includes(name)) return { error: "Two columns are named " + column.name.trim() + "." };
        seen.push(name);
        parts.push(Sample.columnSql(column));
    }
    if (Sample.kind == "mysql") parts.push("PRIMARY KEY (`id`)");
    return { sql: "CREATE TABLE " + target + " (" + parts.join(", ") + ")" };
};

Sample.kindOfType = function (typeName) {
    const base = typeName.trim().toLowerCase().split(/[ (]/)[0];
    if (["tinyint", "smallint", "mediumint", "int", "integer", "bigint", "decimal", "float", "double", "year"].includes(base)) return "number";
    if (["date", "datetime", "timestamp", "time"].includes(base)) return "date";
    if (base == "json") return "json";
    if (base.includes("blob") || base.includes("binary")) return "binary";
    return "text";
};

Sample.makeColumn = function (definition) {
    const column = Sample.column(definition.name, Sample.kindOfType(definition.typeName), definition.typeName.trim().toLowerCase(), definition.isNullable, (definition.default.kind == "text") ? definition.default.value : null, definition.isAuto);
    column.comment = definition.comment;
    return column;
};

// The change on the sample tables; returns an error text ("" when it is done)
Sample.changeSchema = function (name, change) {
    const table = Sample.tables[name];
    const action = change.action;
    if (action == "createTable") {
        if (table) return "Error 1050 (42S01): Table '" + name + "' already exists";
        const columns = [Sample.column("id", "number", "int unsigned", 0, null, 1)];
        (change.columns || []).forEach(function (definition) { columns.push(Sample.makeColumn(definition)); });
        Sample.tables[name] = { kind: "table", key: ["id"], columns: columns, rows: [] };
        return "";
    }
    if (!table) return "Error 1146 (42S02): Table '" + name + "' doesn't exist";
    const indexOf = function (columnName) { return table.columns.findIndex(function (column) { return column.name == columnName; }); };
    if (action == "addColumn") {
        let at = table.columns.length;
        if (change.after === "") at = 0;
        if (change.after) at = indexOf(change.after) + 1;
        const column = Sample.makeColumn(change.column);
        table.columns.splice(at, 0, column);
        table.rows.forEach(function (row) { row.splice(at, 0, column.defaultValue); });
    }
    if (action == "changeColumn") {
        const at = indexOf(change.name);
        if (at == -1) return "Error 1054 (42S22): Unknown column '" + change.name + "' in 'sample'";
        const column = Sample.makeColumn(change.column);
        column.isKey = table.columns[at].isKey;
        table.columns[at] = column;
        table.key = table.key.map(function (keyName) { return (keyName == change.name) ? column.name : keyName; });
    }
    if (action == "dropColumn") {
        const at = indexOf(change.name);
        if (at == -1) return "Error 1091 (42000): Can't DROP '" + change.name + "'; check that column/key exists";
        table.columns.splice(at, 1);
        table.rows.forEach(function (row) { row.splice(at, 1); });
        table.key = table.key.filter(function (keyName) { return keyName != change.name; });
    }
    if (action == "addIndex") {
        table.indexes = (table.indexes || []).concat([{ name: change.name || change.columns[0], columns: change.columns.slice(), isUnique: change.isUnique, indexType: "BTREE" }]);
    }
    if (action == "dropIndex") {
        table.indexes = (table.indexes || []).filter(function (index) { return index.name != change.name; });
    }
    if (action == "renameTable") {
        Sample.tables[change.newName] = table;
        delete Sample.tables[name];
    }
    if (action == "dropTable") delete Sample.tables[name];
    return "";
};

// *** THE TABLES: a column is [name, kind, typeName, isNullable, defaultValue, isAuto]

Sample.column = function (name, kind, typeName, isNullable = 0, defaultValue = null, isAuto = 0) {
    const column = { name: name, kind: kind, typeName: typeName, isKey: false, isNullable: Boolean(isNullable), defaultValue: defaultValue, isAuto: Boolean(isAuto) };
    // (as Rust reads them from the type of an ENUM: the values of the sample have no quote or comma in them)
    if (typeName.startsWith("enum(")) column.choices = typeName.slice(5, -1).split(",").map(function (text) { return text.slice(1, -1); });
    return column;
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
        hasAvatar ? { binary: 1200 + n * 37, hex: Sample.FILE_START.hex } : null,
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
                Sample.column("preferences", "json", "json", 1), Sample.column("avatar", "binary", "mediumblob", 1),
            ],
            indexes: [{ name: "city", columns: ["city"], isUnique: false, indexType: "BTREE" }],
            rows: customers,
        },
        orders: {
            kind: "table",
            key: ["id"],
            columns: [
                Sample.column("id", "number", "int unsigned", 0, null, 1), Sample.column("customer_id", "number", "int unsigned"),
                Sample.column("ordered_on", "date", "date"), Sample.column("status", "text", "enum('new','paid','sent','cancelled')", 0, "new"),
            ],
            indexes: [{ name: "customer_id", columns: ["customer_id"], isUnique: false, indexType: "BTREE" }],
            rows: [["1", "8", "2026-01-02", "paid"], ["2", "15", "2026-01-03", "sent"], ["3", "8", "2026-01-04", "new"], ["4", "22", "2026-01-05", "cancelled"]],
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

// The foreign keys of the sample (as in tools/sample-shop.sql: no ON DELETE, so a delete of a referenced row fails)
Sample.makeForeignKey = function (name, table, columns, referencedTable, referencedColumns) {
    return {
        name: name,
        database: "shop",
        table: table,
        columns: columns,
        referencedDatabase: "shop",
        referencedTable: referencedTable,
        referencedColumns: referencedColumns,
        onDelete: "NO ACTION",
        onUpdate: "NO ACTION",
    };
};
Sample.FOREIGN_KEYS = [
    Sample.makeForeignKey("orders_customer", "orders", ["customer_id"], "customers", ["id"]),
    Sample.makeForeignKey("items_order", "order_items", ["order_id"], "orders", ["id"]),
];

// A foreign key in the database of the open kind
Sample.keyInHome = function (key) {
    const home = Sample.kindInfo().home;
    return Object.assign({}, key, { database: home, referencedDatabase: home });
};

// { foreignKeys, referencedBy } of a table
Sample.linksOf = function (name) {
    return {
        foreignKeys: Sample.FOREIGN_KEYS.filter(function (key) { return key.table == name; }).map(Sample.keyInHome),
        referencedBy: Sample.FOREIGN_KEYS.filter(function (key) { return key.referencedTable == name; }).map(Sample.keyInHome),
    };
};

// The SELECT of a page, as grid::page_sql_text writes it: the condition, the chosen column then the key, the page
Sample.pageSqlOf = function (table, request) {
    const lines = ["SELECT *", "FROM " + Sample.quote(request.database) + "." + Sample.quote(request.table)];
    const filter = (request.filter || "").trim();
    if (filter) lines.push("WHERE " + filter);
    const hasColumn = table.columns.some(function (column) { return column.name == request.orderBy; });
    const names = hasColumn ? [request.orderBy] : [];
    table.key.forEach(function (name) { if (!names.includes(name)) names.push(name); });
    const direction = (hasColumn && request.descending) ? " DESC" : " ASC";
    if (names.length > 0) lines.push("ORDER BY " + names.map(function (name) { return Sample.quote(name) + direction; }).join(", "));
    lines.push("LIMIT " + request.limit + (request.offset ? " OFFSET " + request.offset : ""));
    return lines.join("\n") + ";";
};

// The text of a query after the comments at its start (the sample knows a statement by its first word)
Sample.withoutComments = function (sql) {
    return sql.replace(/^(\s*(--[^\n]*\n|#[^\n]*\n|\/\*[\s\S]*?\*\/))*/, "");
};

Sample.readOnlyReason = function (table) {
    if (Sample.isReadOnly) return "This connection is read only.";
    if (table.kind == "view") return "A view: its rows are not changed here.";
    if (table.key.length == 0) return "No primary key: a row can not be found again to change it.";
    return "";
};

// A new row: the values given, an AUTO_INCREMENT value, the defaults. A text: the error of a value that is missing.
// The value a cell of an edit takes: a file chosen for it is its bytes; null when its token is not kept
Sample.valueOfEdit = function (edit) {
    if (!edit.file) return edit.value;
    return Sample.keptFiles.get(edit.file) || null;
};

// true: a cell still has the value the page read (bytes: their size and first bytes)
Sample.isSameValue = function (value, read) {
    if (!read.bytesStart) return value == read.value;
    const isBytes = (value !== null && typeof value == "object");
    return isBytes && value.binary == read.bytesStart.binary && value.hex == read.bytesStart.hex;
};

// The row of a cell request, when its cell still has the bytes the page read; else the text of the error
Sample.findCell = function (args) {
    const table = Sample.findTable(args.database, args.table);
    if (!table) return "The table is not in the sample.";
    const indexOf = function (name) { return table.columns.findIndex(function (column) { return column.name == name; }); };
    const row = table.rows.find(function (item) {
        return table.key.every(function (name, index) { return item[indexOf(name)] == args.cell.key[index]; });
    });
    if (!row) return "The row is not in the table any more: show the rows again.";
    const value = row[indexOf(args.cell.column)];
    if (!Sample.isSameValue(value, { bytesStart: args.cell.bytesStart })) return "Another session changed " + args.cell.column + " of the row: show the rows again.";
    return value;
};

// A small picture made in the page, as the bytes of a PNG (the sample has no file of the cell)
Sample.makePicture = function () {
    const canvas = document.createElement("canvas");
    canvas.width = 240;
    canvas.height = 160;
    const context = canvas.getContext("2d");
    context.fillStyle = "#3B82C4";
    context.fillRect(0, 0, 240, 160);
    context.fillStyle = "#F4C542";
    context.beginPath();
    context.arc(170, 56, 26, 0, Math.PI * 2);
    context.fill();
    context.fillStyle = "#2E7D4F";
    context.fillRect(0, 112, 240, 48);
    return new Promise(function (resolve) {
        canvas.toBlob(function (blob) { resolve(blob.arrayBuffer()); }, "image/png");
    });
};

Sample.makeNewRow = function (table, values) {
    const given = new Map(values.map(function (edit) { return [edit.column, Sample.valueOfEdit(edit)]; }));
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
    if (!table || Sample.databaseOf(table) != database) return null;
    return table;
};

// The database of a table: the home of the kind, or the one the page made it in
Sample.databaseOf = function (table) {
    return table.database || Sample.kindInfo().home;
};

Sample.tableNamesOf = function (database) {
    return Object.keys(Sample.tables).sort().filter(function (name) { return Sample.databaseOf(Sample.tables[name]) == database; });
};

// *** A NEW DATABASE, AND THE DROP OF ONE (the real ones: core/src/mysql_databases.rs, pg_databases.rs)

Sample.contentOf = function (database) {
    const tables = Sample.tableNamesOf(database).map(function (name) { return Sample.tables[name]; });
    const countOf = function (kind) { return tables.filter(function (table) { return table.kind == kind; }).length; };
    const isSystem = (Sample.kind == "mysql" && database != "shop" && Sample.DATABASES.includes(database));
    return {
        tables: countOf("table"),
        views: countOf("view"),
        rows: tables.reduce(function (sum, table) { return sum + ((table.kind == "table") ? table.rows.length : 0); }, 0),
        hasMoreRows: false,
        others: [],
        lockedReason: isSystem ? database + " is a database of the server itself: the server does not work without it." : "",
    };
};

// An export, a copy or an import that is on its way: key -> { step, rows, percent, isStopped }
Sample.works = new Map();
Sample.WORK_STEP = 250; // ms: long enough to see the window of a work

// Plays a work: steps: the states it goes through. The answer: makeAnswer(), when it was not stopped
Sample.playWork = async function (key, steps, makeAnswer) {
    const work = { state: null, isStopped: false };
    Sample.works.set(key, work);
    for (const step of steps) {
        work.state = step;
        await Sample.later(null, Sample.WORK_STEP);
        if (work.isStopped) break;
    }
    Sample.works.delete(key);
    if (work.isStopped) throw "It was stopped.";
    return makeAnswer();
};

Sample.exportDatabase = function (key, request) {
    const names = Sample.tableNamesOf(request.database).filter(function (name) {
        return Sample.tables[name].kind == "table" && (!request.tables || request.tables.includes(name));
    });
    const countOf = function (name) { return (request.content == "structure") ? 0 : Sample.tables[name].rows.length; };
    let rows = 0;
    const steps = names.map(function (name) {
        rows += countOf(name);
        return { step: name, rows: rows, percent: null };
    });
    return Sample.playWork(key, steps, function () {
        const notes = (Sample.kind == "sqlite") ? [] : ["Users, passwords and permissions are not in the file: they belong to the server, not to the database."];
        return { tables: names.map(function (name) { return { name: name, rows: countOf(name) }; }), notes: notes };
    });
};

Sample.homeTableNames = function () {
    return Sample.tableNamesOf(Sample.kindInfo().home).filter(function (name) { return Sample.tables[name].kind == "table"; });
};

// database: the new one ("": a new SQLite file). It stays empty: the sample has each table once
Sample.importDatabase = function (key, database) {
    const names = Sample.homeTableNames();
    let rows = 0;
    const checking = [30, 80].map(function (percent) { return { step: "", rows: 0, percent: percent }; });
    const writing = names.map(function (name, index) {
        rows += Sample.tables[name].rows.length;
        return { step: name, rows: rows, percent: Math.round((index + 1) * 100 / names.length) };
    });
    return Sample.playWork(key, checking.concat(writing), function () {
        const error = database ? Sample.changeDatabase(database, "create") : "";
        if (error) throw error;
        return { tables: names.map(function (name) { return { name: name, rows: Sample.tables[name].rows.length }; }), notes: [] };
    });
};

Sample.databaseSqlOf = function (database, change) {
    if (Sample.kind == "mysql") return (change == "create") ? "CREATE DATABASE " + Sample.quote(database) + " CHARACTER SET utf8mb4" : "DROP DATABASE " + Sample.quote(database);
    return (change == "create") ? "CREATE SCHEMA " + Sample.quote(database) : "DROP SCHEMA " + Sample.quote(database) + " CASCADE";
};

// Returns an error text ("" when it is done)
Sample.changeDatabase = function (database, change) {
    const info = Sample.kindInfo();
    if (change == "create") {
        if (info.databases.includes(database)) return "Error 1007 (HY000): Can't create database '" + database + "'; database exists";
        info.databases = info.databases.concat([database]).sort();
        return "";
    }
    const reason = Sample.contentOf(database).lockedReason;
    if (reason) return reason;
    info.databases = info.databases.filter(function (name) { return name != database; });
    Sample.tableNamesOf(database).forEach(function (name) { delete Sample.tables[name]; });
    return "";
};

// SHOW CREATE TABLE of MySQL
Sample.mysqlCreateSql = function (table, columns, indexes) {
    const lines = columns.map(function (column) {
        const isAuto = (column.extra == "auto_increment");
        const defaultPart = (column.defaultValue !== null) ? " DEFAULT '" + column.defaultValue + "'" : "";
        return "  " + Sample.quote(column.name) + " " + column.typeName + (column.isNullable ? " DEFAULT NULL" : " NOT NULL") + defaultPart + (isAuto ? " AUTO_INCREMENT" : "");
    });
    indexes.forEach(function (index) {
        const names = index.columns.map(Sample.quote).join(",");
        if (index.name == "PRIMARY") lines.push("  PRIMARY KEY (" + names + ")");
        else lines.push("  " + (index.isUnique ? "UNIQUE KEY " : "KEY ") + Sample.quote(index.name) + " (" + names + ")");
    });
    return "CREATE TABLE " + Sample.quote(table) + " (\n" + lines.join(",\n") + "\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci";
};

// The CREATE statements of PostgreSQL or SQLite: the table, then each index of its own
Sample.createSqlOfKind = function (database, table, columns, indexes) {
    const target = Sample.quote(database) + "." + Sample.quote(table);
    const lines = columns.map(function (column) {
        const defaultPart = (column.defaultValue !== null) ? " DEFAULT '" + column.defaultValue + "'" : "";
        const isAuto = (column.extra == "auto_increment" && Sample.kind == "postgres");
        return "  " + Sample.quote(column.name) + " " + column.typeName + (column.isNullable ? "" : " NOT NULL") + defaultPart + (isAuto ? " GENERATED BY DEFAULT AS IDENTITY" : "");
    });
    const statements = [];
    indexes.forEach(function (index) {
        const names = index.columns.map(Sample.quote).join(", ");
        if (index.name == "PRIMARY") lines.push("  PRIMARY KEY (" + names + ")");
        else statements.push("CREATE " + (index.isUnique ? "UNIQUE INDEX " : "INDEX ") + Sample.quote(index.name) + " ON " + target + " (" + names + ");");
    });
    statements.unshift("CREATE TABLE " + target + " (\n" + lines.join(",\n") + "\n);");
    return statements.join("\n");
};

// The sample knows the conditions of filter_text (the window of the WHERE) and column = 'text' (or a number). Any other
// condition shows every row.
Sample.filterRows = function (table, filter) {
    if (filter.includes(";")) throw "The condition is one expression: it can not have a \";\" in it.";
    const written = Sample.writtenFilters.get(filter.trim());
    if (written) return table.rows.filter(function (row) { return Sample.isFound(table, row, written); });
    const searched = Sample.readSearch(table, filter);
    if (searched) return searched;
    const match = filter.trim().match(/^[`"]?(\w+)[`"]?\s*=\s*'?([^']*)'?$/);
    if (!match) return table.rows;
    const index = table.columns.findIndex(function (column) { return column.name == match[1]; });
    if (index == -1) throw "Error 1054 (42S22): Unknown column '" + match[1] + "' in 'where clause'";
    return table.rows.filter(function (row) { return row[index] == match[2]; });
};

// *** THE WINDOW OF THE WHERE, in small (Rust: core/src/filter.rs)

Sample.writtenFilters = new Map(); // a text filter_text wrote -> its rows

Sample.ASK_SIGNS = { equals: "=", notEquals: "<>", less: "<", lessOrEqual: "<=", greater: ">", greaterOrEqual: ">=" };

Sample.literal = function (column, value) {
    const isNumber = (column.kind == "number" && /^-?\d+(\.\d+)?$/.test(value));
    return isNumber ? value : "'" + String(value).replace(/'/g, "''") + "'";
};

Sample.dayAfter = function (day) {
    const date = new Date(day + "T00:00:00Z");
    date.setUTCDate(date.getUTCDate() + 1);
    return date.toISOString().slice(0, 10);
};

// "`city` IN ('Ankara', 'İzmir')"
Sample.writeCondition = function (columns, row) {
    if (row.ask == "sql") return "(" + row.values[0] + ")";
    const column = columns.find(function (one) { return one.name == row.column; });
    const name = Sample.quote(row.column);
    const values = row.values.map(function (value) { return Sample.literal(column, value); });
    const like = (Sample.kind == "postgres") ? " ILIKE '" : " LIKE '";
    const part = String(row.values[0] || "").replace(/'/g, "''");
    if (row.ask == "isNull") return name + " IS NULL";
    if (row.ask == "isNotNull") return name + " IS NOT NULL";
    if (row.ask == "contains") return name + like + "%" + part + "%'";
    if (row.ask == "startsWith") return name + like + part + "%'";
    if (row.ask == "endsWith") return name + like + "%" + part + "'";
    const isDays = (row.ask == "between" && /^(datetime|timestamp)/i.test(column.typeName) && /^\d{4}-\d\d-\d\d$/.test(row.values[1]));
    if (isDays) return name + " >= " + values[0] + " AND " + name + " < '" + Sample.dayAfter(row.values[1]) + "'";
    if (row.ask == "between") return name + " BETWEEN " + values.join(" AND ");
    let text = "";
    if (row.ask == "inList" && values.length) text = name + " IN (" + values.join(", ") + ")";
    if (row.ask == "notInList" && values.length) text = name + " NOT IN (" + values.join(", ") + ")";
    if (Sample.ASK_SIGNS[row.ask]) text = name + " " + Sample.ASK_SIGNS[row.ask] + " " + values[0];
    if (!row.withNull) return text;
    return text ? "(" + text + " OR " + name + " IS NULL)" : name + " IS NULL";
};

// The conditions an OR joins: [[the ones joined with AND], ...]
Sample.groupConditions = function (rows) {
    const groups = [];
    rows.forEach(function (row, index) {
        if (index == 0 || row.isOr) groups.push([]);
        groups[groups.length - 1].push(row);
    });
    return groups;
};

Sample.isFound = function (table, cells, rows) {
    return Sample.groupConditions(rows).some(function (group) {
        return group.every(function (row) { return Sample.isAnswer(table, cells, row); });
    });
};

Sample.isAnswer = function (table, cells, row) {
    if (row.ask == "sql") return true;
    const index = table.columns.findIndex(function (column) { return column.name == row.column; });
    const cell = cells[index];
    if (row.ask == "isNull") return cell === null;
    if (cell === null) return row.withNull;
    if (row.ask == "isNotNull") return true;
    const isNumber = (table.columns[index].kind == "number");
    const compare = function (value) { return isNumber ? parseFloat(cell) - parseFloat(value) : String(cell).localeCompare(String(value)); };
    const text = String(cell).toLowerCase();
    const part = String(row.values[0] || "").toLowerCase();
    const isDay = /^\d{4}-\d\d-\d\d$/.test(row.values[1] || "");
    const answers = {
        equals: function () { return compare(row.values[0]) == 0; },
        notEquals: function () { return compare(row.values[0]) != 0; },
        less: function () { return compare(row.values[0]) < 0; },
        lessOrEqual: function () { return compare(row.values[0]) <= 0; },
        greater: function () { return compare(row.values[0]) > 0; },
        greaterOrEqual: function () { return compare(row.values[0]) >= 0; },
        between: function () { return compare(row.values[0]) >= 0 && (isDay ? String(cell) < Sample.dayAfter(row.values[1]) : compare(row.values[1]) <= 0); },
        contains: function () { return text.includes(part); },
        startsWith: function () { return text.startsWith(part); },
        endsWith: function () { return text.endsWith(part); },
        inList: function () { return row.values.includes(String(cell)); },
        notInList: function () { return !row.values.includes(String(cell)); },
    };
    return answers[row.ask]();
};

// The rows of a condition of search_filter ("`id` LIKE '%8%' OR `name` LIKE '%8%'"), or null for another condition
Sample.readSearch = function (table, filter) {
    const parts = filter.trim().split(" OR ").map(function (part) { return part.match(/^[`"](\w+)[`"] LIKE '%(.*)%'$/); });
    if (!filter.trim() || parts.some(function (part) { return !part; })) return null;
    const indexes = parts.map(function (part) { return table.columns.findIndex(function (column) { return column.name == part[1]; }); });
    const text = parts[0][2].replace(/''/g, "'").toLowerCase();
    return table.rows.filter(function (row) {
        return indexes.some(function (index) { return index != -1 && row[index] !== null && String(row[index]).toLowerCase().includes(text); });
    });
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
        const answer = Sample.later(Sample.connections.slice());
        if (Sample.isFirstList) {
            Sample.isFirstList = false;
            answer.then(Sample.openFirstExample);
        }
        return answer;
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
        return Sample.later(Sample.versionOf(args.settings.kind), 300);
    },

    new_sqlite_file: function () {
        return Sample.later(null);
    },

    sample_sqlite_file: function () {
        return Sample.later("/sample/sample-shop.sqlite");
    },

    open_connection: function (args) {
        const connection = Sample.connections.find(function (item) { return item.id == args.id; });
        Sample.kind = connection ? connection.kind : "mysql";
        Sample.isReadOnly = Boolean(connection && connection.readOnly);
        return Sample.later({ handle: 1, serverVersion: Sample.versionOf(Sample.kind) });
    },

    close_connection: function () {
        return Sample.later(null);
    },

    tree_children: function (args) {
        if (args.path.length == 0) {
            return Sample.later(Sample.kindInfo().databases.map(function (name) { return { name: name, kind: "database", hasChildren: true }; }));
        }
        const names = Sample.tableNamesOf(args.path[0]);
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
        const columns = Sample.columnsOfKind(table);
        const reason = Sample.readOnlyReason(table);
        const engine = (table.kind == "view" || Sample.kind != "mysql") ? "" : "InnoDB";
        const info = { database: request.database, table: request.table, kind: table.kind, columns: columns, key: table.key, canEdit: (reason == ""), readOnlyReason: reason, engine: engine, isTransactional: (table.kind != "view"), keptByTriggers: [] };
        Object.assign(info, Sample.linksOf(request.table));
        const orderBy = table.columns.some(function (column) { return column.name == request.orderBy; }) ? request.orderBy : "";
        return Sample.later({ info: info, rows: rows.slice(request.offset, request.offset + request.limit), total: rows.length, offset: request.offset, orderBy: orderBy, millis: 8 });
    },

    table_structure: function (args) {
        const table = Sample.findTable(args.database, args.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table '" + args.database + "." + args.table + "' doesn't exist");
        const isTable = (table.kind == "table");
        const columns = Sample.columnsOfKind(table).map(function (column) {
            return {
                name: column.name, typeName: column.typeName, isNullable: column.isNullable, isKey: table.key.includes(column.name),
                defaultValue: column.defaultValue, extra: column.isAuto ? "auto_increment" : "", comment: column.comment || "",
                definition: isTable ? Sample.definitionOf(column) : null,
                lockedReason: isTable ? "" : "A view is changed in the SQL tab.",
            };
        });
        const indexes = isTable ? Sample.indexesOf(table) : [];
        const createSql = (Sample.kind == "mysql") ? Sample.mysqlCreateSql(args.table, columns, indexes) : Sample.createSqlOfKind(args.database, args.table, columns, indexes);
        const engine = (isTable && Sample.kind == "mysql") ? "InnoDB" : "";
        const structure = { database: args.database, table: args.table, kind: table.kind, columns: columns, indexes: indexes, createSql: createSql, engine: engine };
        return Sample.later(Object.assign(structure, Sample.linksOf(args.table)));
    },

    // The sample writes a value in quotes only (Rust writes a backslash or a control character as hex)
    row_filter: function (args) {
        const link = args.link;
        if (link.values.some(function (value) { return value === null; })) return Sample.fail("The value is NULL: it points at no row.");
        const parts = link.columns.map(function (column, index) {
            return Sample.quote(column) + " = '" + String(link.values[index]).replace(/'/g, "''") + "'";
        });
        return Sample.later(parts.join(" AND "));
    },

    // (the form Sample.filterRows reads: a LIKE of each column)
    search_filter: function (args) {
        const text = args.text.trim();
        if (!text) return Sample.later("");
        const parts = args.columns.map(function (column) { return Sample.quote(column) + " LIKE '%" + text.replace(/'/g, "''") + "%'"; });
        return Sample.later(parts.join(" OR "));
    },

    filter_text: function (args) {
        const errors = args.rows.map(function (row) {
            const column = args.columns.find(function (one) { return one.name == row.column; });
            if (!column || column.kind != "number" || ["inList", "notInList"].includes(row.ask)) return "";
            const wrong = row.values.find(function (value) { return !/^\s*[+-]?\d+(\.\d+)?\s*$/.test(value); });
            return (wrong === undefined) ? "" : column.name + " is a number: \"" + wrong + "\" is not one.";
        });
        if (errors.some(Boolean)) return Sample.later({ filter: "", errors: errors });
        const groups = Sample.groupConditions(args.rows);
        const texts = groups.map(function (group) {
            const text = group.map(function (row) { return Sample.writeCondition(args.columns, row); }).join(" AND ");
            return (groups.length > 1 && group.length > 1) ? "(" + text + ")" : text;
        });
        const isByHand = (args.rows.length == 1 && args.rows[0].ask == "sql");
        const filter = isByHand ? args.rows[0].values[0].trim() : texts.join(" OR ");
        if (filter && !isByHand) Sample.writtenFilters.set(filter, args.rows);
        return Sample.later({ filter: filter, errors: errors });
    },

    // (the rows of a text it wrote, and column = 'text'; Rust reads every text it can write)
    filter_rows: function (args) {
        const filter = args.filter.trim();
        const written = Sample.writtenFilters.get(filter);
        if (written) return Sample.later(JSON.parse(JSON.stringify(written)));
        const parts = filter ? filter.split(" AND ") : [];
        return Sample.later(parts.map(function (part) {
            const match = part.match(/^[`"]?(\w+)[`"]?\s*=\s*'?([^']*)'?$/);
            const isRow = match && args.columns.some(function (column) { return column.name == match[1]; });
            if (isRow) return { isOr: false, column: match[1], ask: "equals", values: [match[2]], withNull: false };
            return { isOr: false, column: "", ask: "sql", values: [part], withNull: false };
        }));
    },

    column_values: function (args) {
        const request = args.request;
        const table = Sample.findTable(request.database, request.table);
        const index = table.columns.findIndex(function (column) { return column.name == request.column; });
        const isNumber = (table.columns[index].kind == "number");
        const text = request.search.trim().toLowerCase();
        const all = table.rows.map(function (row) { return row[index]; }).filter(function (value) { return value !== null && String(value).toLowerCase().includes(text); });
        const values = Array.from(new Set(all)).sort(function (a, b) { return isNumber ? parseFloat(a) - parseFloat(b) : String(a).localeCompare(String(b)); });
        return Sample.later({ values: values.slice(0, request.limit), hasMore: values.length > request.limit });
    },

    value_filter: function (args) {
        const condition = (args.value === null) ? Sample.quote(args.column) + " IS NULL" : Sample.quote(args.column) + " = '" + String(args.value).replace(/'/g, "''") + "'";
        const filter = args.filter.trim();
        if (!filter) return Sample.later(condition);
        // (Rust reads the list word by word: core/src/conditions.rs)
        if (filter.split(" AND ").includes(condition)) return Sample.later(filter);
        return Sample.later((filter.includes(" OR ") ? "(" + filter + ")" : filter) + " AND " + condition);
    },

    preview_csv: function (args) {
        const header = ["id", "name", "Email", "city", "note"];
        const rows = [
            ["1285", "Ada Lovelace", "ada@example.com", "London", "the first"],
            ["1286", "Cahit Arf", null, "İzmir", "a \"quoted\" word"],
            ["1287", "Emmy Noether", "emmy@example.com", "Erlangen", ""],
        ];
        const delimiter = args.delimiter || ",";
        if (!args.hasHeader) rows.unshift(header);
        return Sample.later({ delimiter: delimiter, header: args.hasHeader ? header : [], rows: rows, stamp: "1" });
    },

    import_csv: function (args) {
        const table = Sample.findTable(args.import.database, args.import.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table doesn't exist");
        return Sample.later(3, 400);
    },

    database_columns: function (args) {
        if (args.database != Sample.kindInfo().home) return Sample.later([]);
        const columns = [];
        Sample.tableNamesOf(args.database).forEach(function (name) {
            Sample.columnsOfKind(Sample.tables[name]).forEach(function (column) {
                columns.push({ table: name, tableSql: name, name: column.name, nameSql: column.name, typeName: column.typeName });
            });
        });
        return Sample.later(columns);
    },

    database_foreign_keys: function (args) {
        if (args.database != Sample.kindInfo().home) return Sample.later([]);
        return Sample.later(Sample.FOREIGN_KEYS.map(Sample.keyInHome));
    },

    page_sql: function (args) {
        const request = args.request;
        const table = Sample.findTable(request.database, request.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table '" + request.database + "." + request.table + "' doesn't exist");
        return Sample.later(Sample.pageSqlOf(table, request));
    },

    schema_sql: function (args) {
        const statement = Sample.statementOf(args.database, args.table, args.change);
        if (statement.error) return Sample.fail(statement.error);
        return Sample.later(statement.sql);
    },

    change_schema: function (args) {
        const statement = Sample.statementOf(args.database, args.table, args.change);
        if (statement.error) return Sample.fail(statement.error, 300);
        const error = Sample.changeSchema(args.table, args.change);
        if (error) return Sample.fail(error, 300);
        if (args.change.action == "createTable") Sample.tables[args.table].database = args.database;
        return Sample.later(null, 300);
    },

    database_content: function (args) {
        return Sample.later(Sample.contentOf(args.database), 600);
    },

    database_sql: function (args) {
        return Sample.later(Sample.databaseSqlOf(args.database, args.change));
    },

    change_database: function (args) {
        const error = Sample.changeDatabase(args.database, args.change);
        if (error) return Sample.fail(error, 300);
        return Sample.later(null, 300);
    },

    // What a Save runs, in small (the real text: grid::save_sql_text and the drivers in Rust)
    save_sql: function (args) {
        const table = Sample.findTable(args.database, args.table);
        const reason = Sample.readOnlyReason(table);
        if (reason) return Sample.fail(reason);
        const target = Sample.quote(args.database) + "." + Sample.quote(args.table);
        const literal = function (value) {
            if (value === null) return "NULL";
            if (typeof value == "object") return "X'" + value.hex + "' /* the first " + (value.hex.length / 2) + " of " + value.binary + " bytes */";
            return "'" + String(value).replace(/'/g, "''") + "'";
        };
        const pair = function (name, value) { return Sample.quote(name) + " = " + literal(value); };
        const findByKey = function (key) { return table.key.map(function (name, index) { return pair(name, key[index]); }).join(" AND "); };
        const lines = [];
        args.edits.updates.forEach(function (change) {
            const set = change.values.map(function (edit) { return pair(edit.column, Sample.valueOfEdit(edit)); }).join(", ");
            lines.push("UPDATE " + target + " SET " + set + " WHERE " + findByKey(change.key) + ";");
        });
        args.edits.deletes.forEach(function (key) { lines.push("DELETE FROM " + target + " WHERE " + findByKey(key) + ";"); });
        args.edits.inserts.forEach(function (values) {
            const names = values.map(function (edit) { return Sample.quote(edit.column); }).join(", ");
            const texts = values.map(function (edit) { return literal(Sample.valueOfEdit(edit)); }).join(", ");
            lines.push("INSERT INTO " + target + " (" + names + ") VALUES (" + texts + ");");
        });
        const begin = { mysql: "START TRANSACTION;", postgres: "BEGIN;", sqlite: "BEGIN IMMEDIATE;" }[Sample.kind] || "BEGIN;";
        const top = ["-- What Save runs. Each statement must change exactly one row, or", "-- nothing is written. The values go to the server apart from the", "-- statements (as parameters): here they are written in, to be read.", ""];
        return Sample.later(top.concat([begin], lines, ["COMMIT;"]).join("\n"));
    },

    take_opened_files: function () {
        return Sample.later(Sample.openedFiles.splice(0));
    },

    keep_cell_file: function (args) {
        const token = "file-" + (Sample.keptFiles.size + 1);
        Sample.keptFiles.set(token, Object.assign({}, Sample.FILE_START));
        const name = args.path.split("/").pop();
        return Sample.later(Object.assign({ token: token, name: name }, Sample.FILE_START));
    },

    save_cell_file: function (args) {
        const value = Sample.findCell(args);
        if (typeof value == "string") return Sample.fail(value);
        return Sample.later(value.binary);
    },

    cell_picture: function (args) {
        const value = Sample.findCell(args);
        if (typeof value == "string") return Sample.fail(value);
        return Sample.makePicture();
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
        const changedElsewhere = edits.updates.find(function (change) {
            const row = findRow(change.key);
            return (change.old || []).some(function (read) { return !Sample.isSameValue(row[indexOf(read.column)], read); });
        });
        const allValues = edits.updates.flatMap(function (change) { return change.values; }).concat(edits.inserts.flat());
        const isFileGone = allValues.some(function (edit) { return edit.file && !Sample.keptFiles.has(edit.file); });
        if (isFileGone) return Sample.fail("A file chosen for a cell is no longer kept by the app: choose it again. Nothing is saved.");
        if (changedElsewhere) return Sample.fail("Another session changed a cell of a row after it was read. Nothing is saved: show the rows again to see the value it has now, then change it again.");
        const newRows = [];
        for (const values of edits.inserts) {
            const row = Sample.makeNewRow(table, values);
            if (typeof row == "string") return Sample.fail(row);
            newRows.push(row);
        }
        edits.updates.forEach(function (change) {
            const row = findRow(change.key);
            change.values.forEach(function (edit) { row[indexOf(edit.column)] = Sample.valueOfEdit(edit); });
        });
        edits.deletes.forEach(function (key) { table.rows.splice(table.rows.indexOf(findRow(key)), 1); });
        newRows.forEach(function (row) { table.rows.push(row); });
        return Sample.later(edits.updates.length + edits.deletes.length + edits.inserts.length);
    },

    // WHY a session keeps its transaction: the session of an SQL tab is its own connection (run_in_session of Rust)
    run_query: function (args) {
        const session = args.session || "";
        const run = function (results, error, more = {}) {
            const inTransaction = Boolean(session) && Sample.openTransactions.has(session);
            return Sample.later(Object.assign({ results: results, error: error, millis: 3, everyRow: false, warnings: [], notice: null, answerLost: false, sessionNote: null, inTransaction: inTransaction }, more), Sample.QUERY_WAIT);
        };
        const changed = function (count) {
            return { hasRows: false, columns: [], rows: [], rowCount: 0, affectedRows: count, lastInsertId: null, warnings: 0 };
        };
        if (args.sql.includes("emial")) {
            return run([], "Error 1054 (42S22): Unknown column 'emial' in 'field list'");
        }
        // WHY: the safe updates of the server, as run_query of Rust answers them
        const sql = Sample.withoutComments(args.sql);
        const word = (sql.match(/^\s*(\w+)/) || ["", ""])[1].toUpperCase();
        if (Sample.isReadOnly && !Sample.READING_WORDS.includes(word)) return run([], "This connection is read only: " + word + " is not run.");
        const isEveryRow = /^\s*(update|delete)\b/i.test(sql) && !/\b(where|limit)\b/i.test(sql);
        if (isEveryRow && !args.allowEveryRow) {
            return run([], "Error 1175 (HY000): This UPDATE or DELETE has no WHERE on a key column and no LIMIT: it may change every row of its table.", { everyRow: true });
        }
        if (/^\s*(commit|rollback)\b/i.test(sql)) {
            Sample.openTransactions.delete(session);
            return run([changed(0)], null);
        }
        if (/^\s*start transaction/i.test(sql) && !/\bcommit\b/i.test(sql)) {
            if (session) {
                Sample.openTransactions.add(session);
                return run([changed(0), changed(1)], null);
            }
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

    close_query_session: function (args) {
        Sample.openTransactions.delete(args.session);
        return Sample.later(null);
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

    // The tabs are kept while the page is open (a browser writes no file)
    load_tabs: function (args) {
        return Sample.later(Sample.savedTabs.get(args.connectionId) || { tabs: [], active: 0 });
    },

    save_tabs: function (args) {
        Sample.savedTabs.set(args.connectionId, args.saved);
        return Sample.later([]);
    },

    // WHY nothing more: a browser has no zoom of the app (settings-dialog.js says its own ⌘+ does it)
    save_preferences: function () {
        return Sample.later(null);
    },

    remember_open_connection: function () {
        return Sample.later(null);
    },

    // (never asked in a browser: settings-dialog.js)
    restart_app: function () {
        return Sample.later(null);
    },

    // WHY not the file: a browser has no package; the website links the file of the repository
    third_party_notices: function () {
        return Sample.later("THIRD-PARTY NOTICES OF OZDEN DB\n\nThe app shows here the licenses of its open source parts: the file THIRD-PARTY-NOTICES.txt of its package.\nThe same file: https://github.com/bug7a/ozden-db/blob/main/THIRD-PARTY-NOTICES.txt");
    },

    // No file is written in a browser: the answer is the count of the rows an export would write
    export_table: function (args) {
        const request = args.request;
        const table = Sample.findTable(request.database, request.table);
        if (!table) return Sample.fail("Error 1146 (42S02): Table '" + request.database + "." + request.table + "' doesn't exist");
        try {
            return Sample.later({ rows: Sample.filterRows(table, request.filter || "").length, retyped: [] });
        } catch (error) {
            return Sample.fail(String(error));
        }
    },

    export_database: function (args) {
        return Sample.exportDatabase(args.work, args.request);
    },

    copy_database: function (args) {
        const steps = [20, 45, 70, 95].map(function (percent) { return { step: "shop.sqlite", rows: 0, percent: percent }; });
        return Sample.playWork(args.work, steps, function () { return null; });
    },

    read_database_file: function () {
        const info = Sample.kindInfo();
        const tables = Sample.homeTableNames().map(function (name) { return Sample.tables[name]; });
        const rows = tables.reduce(function (sum, table) { return sum + table.rows.length; }, 0);
        const name = (Sample.kind == "postgres") ? info.home : "shop";
        return Sample.later({ kind: Sample.kind, content: "all", source: name + " (" + Sample.KINDS[Sample.kind].label + " " + Sample.versionOf(Sample.kind) + ")", name: name, tables: tables.length, rows: rows });
    },

    import_database: function (args) {
        return Sample.importDatabase(args.work, args.database);
    },

    import_to_sqlite_file: function (args) {
        return Sample.importDatabase(args.work, "");
    },

    work_progress: function (args) {
        const work = Sample.works.get(args.work);
        return Sample.later(work ? work.state : null);
    },

    stop_work: function (args) {
        const work = Sample.works.get(args.work);
        if (work) work.isStopped = true;
        return Sample.later(Boolean(work));
    },

    export_query: function (args) {
        const withoutComments = Sample.withoutComments(args.sql);
        if (!/^\s*(select|with|show|desc|explain|table|values|\()/i.test(withoutComments)) {
            return Sample.fail("An export runs a statement that reads rows (SELECT, SHOW...).");
        }
        return Sample.later({ rows: 5, retyped: [] });
    },

};
