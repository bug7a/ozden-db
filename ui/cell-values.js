/* Bismillah */

/*

cell-values.js - Ozden DB v0.4

THE VALUES OF A CELL BY THE TYPE OF ITS COLUMN: what a field of the table may keep (a whole number of its size, a
number with its decimals, a date, a time, a text of its length), read from the type the server names (Ex: "int
unsigned", "decimal(12,2)", "timestamp with time zone"). A value is checked as a text and written as the person typed
it (only the spaces around a number or a date go): never through a number of JavaScript, so a BIGINT or a DECIMAL keeps
every digit. The server checks it again at Save; this check says why at the cell, before it.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

// The biggest value of each whole number type (signed: from -max - 1; unsigned: 0 to 2 * max + 1)
const INTEGER_MAX = {
    tinyint: 127n, smallint: 32767n, mediumint: 8388607n, int: 2147483647n, integer: 2147483647n,
    bigint: 9223372036854775807n, int2: 32767n, int4: 2147483647n, int8: 9223372036854775807n,
    smallserial: 32767n, serial: 2147483647n, bigserial: 9223372036854775807n, oid: 2147483647n,
};
const SQLITE_INTEGER_MAX = 9223372036854775807n; // every whole number of SQLite is a 64 bit one
const MYSQL_TIME_HOURS = 838; // a TIME of MySQL goes from -838:59:59 to 838:59:59
const INTEGER_TEXT = /^[+-]?\d+$/;
const DECIMAL_TEXT = /^[+-]?(\d+\.?\d*|\.\d+)$/;
const FLOAT_TEXT = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const COMMA_DECIMAL_TEXT = /^[+-]?\d*,\d+$/;
const YEAR_TEXT = /^\d{4}$/;
const DATE_PART = "(\\d{4})-(\\d{2})-(\\d{2})";
const TIME_PART = "(\\d{2}):(\\d{2})(?::(\\d{2})(\\.\\d{1,6})?)?";
const ZONE_PART = "(\\s?(?:Z|[+-]\\d{2}(?::?\\d{2})?))?";
const MYSQL_TIME_TEXT = /^-?(\d{1,3}):(\d{2})(?::(\d{2})(\.\d{1,6})?)?$/;
const ZERO_DATE = "0000-00-00";
const POSTGRES_ENDLESS = ["infinity", "-infinity"]; // a date or a time stamp of PostgreSQL with no end
const POSTGRES_NOT_NUMBERS = ["nan", "infinity", "-infinity"]; // a float (and a numeric since PostgreSQL 14)
const DATE_TEXT_LENGTH = 10; // "YYYY-MM-DD"
const DAY_START_TIME = "00:00:00";
const MYSQL_SECOND_DIGITS = 0; // the digits of a second a time keeps when its type names none
const MOST_SECOND_DIGITS = 6;
const MONEY_DIGITS = 2; // after the dot

const CELL_VALUE_TEXTS = {
    integer: "A whole number, Ex: 42",
    unsigned: "A whole number of 0 or more, Ex: 42 (the column is unsigned)",
    decimal: "A number, Ex: 3.75",
    float: "A number, Ex: 3.75 or 1.5e-7",
    comma: "Write the decimals after a dot, Ex: 1.5",
    year: "A year of 4 digits, Ex: 2026",
    date: "A date as YYYY-MM-DD, Ex: 2026-12-08",
    datetime: "A date and a time as YYYY-MM-DD HH:MM:SS, Ex: 2026-12-08 14:30:00",
    datetimeZone: "A date and a time with its zone, Ex: 2026-12-08 14:30:00+03",
    time: "A time as HH:MM:SS, Ex: 14:30:00",
    timeZone: "A time with its zone, Ex: 14:30:00+03",
    sqliteNumber: " (or a number of seconds or days)",
    choice: "One of the values of the column: ",
};

// The values of a column of yes / no, in the text each server writes them (true first)
const BOOLEAN_CHOICES = {
    mysql: [{ value: "1", label: "1 (true)" }, { value: "0", label: "0 (false)" }],
    postgres: [{ value: "true", label: "true" }, { value: "false", label: "false" }],
    sqlite: [{ value: "1", label: "1 (true)" }, { value: "0", label: "0 (false)" }],
};

const CellValues = {};

// *** THE TYPE OF A COLUMN

// What a column takes, read from the type the server names. form: "integer", "decimal", "float", "year", "date",
// "datetime", "time", "money", "text" or "free" (a value the page does not check: an interval, a JSON...)
CellValues.readType = function (column, connectionKind) {
    const type = String(column.typeName || "").toLowerCase().trim();
    if (column.kind == "number") return CellValues.readNumberType(type, connectionKind);
    if (column.kind == "date") return CellValues.readDateType(type, connectionKind);
    if (column.kind == "text") return { form: "text", maxLetters: CellValues.readMaxLetters(type, connectionKind) };
    return { form: "free" };
};

// The values a cell of the column is chosen from: [{ value, label }] of an ENUM (its values) or of yes / no
// (tinyint(1) of MySQL, boolean of PostgreSQL, a BOOLEAN of SQLite); [] for the others
CellValues.readChoices = function (column, connectionKind) {
    const choices = column.choices || [];
    if (choices.length) return choices.map(function (value) { return { value: value, label: value }; });
    if (CellValues.isBoolean(column, connectionKind)) return BOOLEAN_CHOICES[connectionKind].slice();
    return [];
};

// Types of the kind "binary" that are not plain bytes: a bit field, a shape of MySQL (Rust: takes_file of grid.rs)
const NOT_FILE_TYPES = ["bit", "geometry", "point", "linestring", "polygon", "multipoint", "multilinestring", "multipolygon", "geometrycollection", "geomcollection"];

// true: a file can be written into a cell of the column (BLOB, BINARY, VARBINARY, bytea)
CellValues.takesFile = function (column) {
    const baseType = String(column.typeName || "").toLowerCase().split(/[( ]/)[0];
    return column.kind == "binary" && !NOT_FILE_TYPES.includes(baseType);
};

CellValues.isBoolean = function (column, connectionKind) {
    const type = String(column.typeName || "").toLowerCase().trim();
    if (connectionKind == "mysql") return /^tinyint\(1\)/.test(type) || type == "bool" || type == "boolean";
    if (connectionKind == "postgres") return type == "boolean";
    if (connectionKind == "sqlite") return /^bool/.test(type);
    return false;
};

CellValues.readNumberType = function (type, connectionKind) {
    const baseName = type.split(/[\s(]/)[0];
    const isUnsigned = /\bunsigned\b/.test(type);
    // WHY: SQLite keeps any number in any column; the name of its type only says what it is for
    if (connectionKind == "sqlite") {
        if (type.includes("int")) return { form: "integer", max: SQLITE_INTEGER_MAX, isUnsigned: false };
        return { form: "float", allowsNotNumber: false };
    }
    if (INTEGER_MAX[baseName]) return { form: "integer", max: INTEGER_MAX[baseName], isUnsigned: isUnsigned || baseName == "oid" };
    if (baseName == "year") return { form: "year" };
    if (["decimal", "numeric", "dec", "fixed"].includes(baseName)) {
        const size = type.match(/\((\d+)(?:\s*,\s*(\d+))?\)/);
        const precision = size ? Number(size[1]) : 0; // 0: no limit (a numeric of PostgreSQL)
        const scale = (size && size[2]) ? Number(size[2]) : 0;
        return { form: "decimal", precision: precision, scale: scale, isUnsigned: isUnsigned, allowsNotNumber: connectionKind == "postgres" };
    }
    if (["float", "double", "real", "float4", "float8"].includes(baseName)) {
        return { form: "float", isUnsigned: isUnsigned, allowsNotNumber: connectionKind == "postgres" };
    }
    if (baseName == "money") return { form: "money" };
    return { form: "free" };
};

CellValues.readDateType = function (type, connectionKind) {
    const rules = {
        hasZone: type.includes("with time zone"),
        allowsNumber: connectionKind == "sqlite",
        allowsZeroDate: connectionKind == "mysql",
        allowsEndless: connectionKind == "postgres",
        secondDigits: CellValues.readSecondDigits(type, connectionKind),
    };
    if (type.startsWith("interval")) return { form: "free" };
    if (type.includes("timestamp") || type.includes("datetime")) return Object.assign(rules, { form: "datetime" });
    if (type.startsWith("date")) return Object.assign(rules, { form: "date" });
    if (type.startsWith("time")) return Object.assign(rules, { form: "time", isMysqlTime: connectionKind == "mysql" });
    return { form: "free" };
};

// The digits of a second a time keeps: "timestamp(3) with time zone" 3, "datetime" of MySQL 0
CellValues.readSecondDigits = function (type, connectionKind) {
    const size = type.match(/\((\d+)\)/);
    if (size) return Number(size[1]);
    return (connectionKind == "mysql") ? MYSQL_SECOND_DIGITS : MOST_SECOND_DIGITS;
};

// The most letters of a text column (0: no limit). WHY not SQLite: it keeps a text of any length in any column
CellValues.readMaxLetters = function (type, connectionKind) {
    if (connectionKind == "sqlite") return 0;
    const size = type.match(/^(?:var)?char\((\d+)\)|^character(?: varying)?\((\d+)\)/);
    if (!size) return 0;
    return Number(size[1] || size[2]);
};

// *** THE CHECK OF A TEXT

// "" when the column takes the text, else why not (a text for the person). The text as it will be written: after
// cleanText(), not empty (an empty field is NULL or an empty text: TableTab decides).
CellValues.check = function (column, text, connectionKind) {
    const choices = column.choices || [];
    if (choices.length && !choices.includes(text)) return CELL_VALUE_TEXTS.choice + choices.join(", ");
    const type = CellValues.readType(column, connectionKind);
    if (type.form == "integer") return CellValues.checkInteger(text, type);
    if (type.form == "decimal") return CellValues.checkDecimal(text, type, column.typeName);
    if (type.form == "float") return CellValues.checkFloat(text, type);
    if (type.form == "money") return CellValues.checkMoney(text);
    if (type.form == "year") return YEAR_TEXT.test(text) ? "" : CELL_VALUE_TEXTS.year;
    if (type.form == "date" || type.form == "datetime" || type.form == "time") return CellValues.checkDate(text, type);
    if (type.form == "text") return CellValues.checkLength(text, type, column.typeName);
    return "";
};

// The spaces around a number or a date go: the server would refuse them or keep them as a part of the value
CellValues.cleanText = function (column, text) {
    if (column.kind == "number" || column.kind == "date") return text.trim();
    return text;
};

CellValues.checkInteger = function (text, type) {
    if (!INTEGER_TEXT.test(text)) return CELL_VALUE_TEXTS.integer;
    const number = BigInt(text);
    if (type.isUnsigned && number < 0n) return CELL_VALUE_TEXTS.unsigned;
    const max = type.isUnsigned ? type.max * 2n + 1n : type.max;
    const min = type.isUnsigned ? 0n : -type.max - 1n;
    if (number > max) return "Too big: at most " + max;
    if (number < min) return "Too small: at least " + min;
    return "";
};

CellValues.checkDecimal = function (text, type, typeName) {
    if (type.allowsNotNumber && POSTGRES_NOT_NUMBERS.includes(text.toLowerCase())) return "";
    if (COMMA_DECIMAL_TEXT.test(text)) return CELL_VALUE_TEXTS.comma;
    if (!DECIMAL_TEXT.test(text)) return CELL_VALUE_TEXTS.decimal;
    if (type.isUnsigned && text.startsWith("-")) return CELL_VALUE_TEXTS.unsigned;
    if (!type.precision) return "";
    const parts = text.replace(/^[+-]/, "").split(".");
    const wholeDigits = parts[0].replace(/^0+/, "").length;
    const decimalDigits = (parts[1] || "").length;
    // WHY an error: the server would round the decimals (or refuse the number) without a word at the cell
    if (decimalDigits > type.scale) return "At most " + type.scale + " digits after the dot (" + typeName + ")";
    if (wholeDigits > type.precision - type.scale) return "At most " + (type.precision - type.scale) + " digits before the dot (" + typeName + ")";
    return "";
};

CellValues.checkFloat = function (text, type) {
    if (type.allowsNotNumber && POSTGRES_NOT_NUMBERS.includes(text.toLowerCase())) return "";
    if (COMMA_DECIMAL_TEXT.test(text)) return CELL_VALUE_TEXTS.comma;
    if (!FLOAT_TEXT.test(text)) return CELL_VALUE_TEXTS.float;
    if (type.isUnsigned && text.startsWith("-")) return CELL_VALUE_TEXTS.unsigned;
    return "";
};

// A plain number; the money as the server writes it ("$1,234.56") is checked by Rust
CellValues.checkMoney = function (text) {
    if (COMMA_DECIMAL_TEXT.test(text)) return CELL_VALUE_TEXTS.comma;
    if (!DECIMAL_TEXT.test(text)) return "";
    const decimals = (text.split(".")[1] || "").replace(/0+$/, "");
    return (decimals.length > MONEY_DIGITS) ? "At most " + MONEY_DIGITS + " digits after the dot (money)" : "";
};

CellValues.checkLength = function (text, type, typeName) {
    if (!type.maxLetters) return "";
    const count = Array.from(text).length;
    if (count <= type.maxLetters) return "";
    return "At most " + type.maxLetters + " letters (" + typeName + "): " + count + " now";
};

CellValues.checkDate = function (text, type) {
    if (type.allowsEndless && POSTGRES_ENDLESS.includes(text.toLowerCase()) && type.form != "time") return "";
    if (type.allowsNumber && FLOAT_TEXT.test(text)) return "";
    const why = CellValues.describeDateForm(type);
    if (type.form == "time") return CellValues.checkTime(text, type, why);
    const zone = type.hasZone ? ZONE_PART : "";
    const pattern = (type.form == "date") ? DATE_PART : DATE_PART + "(?:[ T]" + TIME_PART + ")?" + zone;
    const parts = text.match(new RegExp("^" + pattern + "$"));
    if (!parts) return why;
    if (type.allowsZeroDate && text.startsWith(ZERO_DATE)) return CellValues.checkClock(parts[4], parts[5], parts[6], why);
    const dayError = CellValues.checkDay(Number(parts[1]), Number(parts[2]), Number(parts[3]));
    if (dayError) return dayError;
    return CellValues.checkClock(parts[4], parts[5], parts[6], why) || CellValues.checkSecondDigits(parts[7], type);
};

CellValues.checkTime = function (text, type, why) {
    if (type.isMysqlTime) {
        const parts = text.match(MYSQL_TIME_TEXT);
        if (!parts) return why;
        if (Number(parts[1]) > MYSQL_TIME_HOURS) return "At most " + MYSQL_TIME_HOURS + " hours";
        return CellValues.checkClock("00", parts[2], parts[3], why) || CellValues.checkSecondDigits(parts[4], type);
    }
    const zone = type.hasZone ? ZONE_PART : "";
    const parts = text.match(new RegExp("^" + TIME_PART + zone + "$"));
    if (!parts) return why;
    return CellValues.checkClock(parts[1], parts[2], parts[3], why) || CellValues.checkSecondDigits(parts[4], type);
};

// fraction: ".5" after the seconds (undefined: not written). WHY an error: the server would round it without a word
CellValues.checkSecondDigits = function (fraction, type) {
    const needed = (fraction || "").replace(/0+$/, "").replace(".", "").length;
    if (needed <= type.secondDigits) return "";
    if (type.secondDigits == 0) return "Whole seconds only: the column keeps no part of a second";
    return "At most " + type.secondDigits + " digits of a second";
};

// hours, minutes, seconds: texts of the match (undefined: not written)
CellValues.checkClock = function (hours, minutes, seconds, why) {
    if (hours !== undefined && Number(hours) > 23) return why;
    if (minutes !== undefined && Number(minutes) > 59) return why;
    if (seconds !== undefined && Number(seconds) > 59) return why;
    return "";
};

CellValues.checkDay = function (year, month, day) {
    const shown = year + "-" + String(month).padStart(2, "0") + "-" + String(day).padStart(2, "0");
    if (month < 1 || month > 12 || day < 1 || day > CellValues.daysInMonth(year, month)) return "There is no such day: " + shown;
    return "";
};

CellValues.daysInMonth = function (year, month) {
    return new Date(Date.UTC(year, month, 0)).getUTCDate();
};

CellValues.describeDateForm = function (type) {
    let text = CELL_VALUE_TEXTS[type.form];
    if (type.hasZone) text = (type.form == "time") ? CELL_VALUE_TEXTS.timeZone : CELL_VALUE_TEXTS.datetimeZone;
    if (type.allowsNumber) text += CELL_VALUE_TEXTS.sqliteNumber;
    return text;
};

// *** HELPS OF THE FIELD

// A whole number one more or one less (the arrow keys), as a text; null: the text is not a whole number
CellValues.stepInteger = function (text, step) {
    const clean = text.trim();
    if (!INTEGER_TEXT.test(clean)) return null;
    return String(BigInt(clean) + BigInt(step));
};

// The date at the start of a text ("YYYY-MM-DD"), or "" (no date there, or a zero date)
CellValues.readDatePart = function (text) {
    const parts = String(text || "").trim().match(new RegExp("^" + DATE_PART));
    if (!parts || parts[0] == ZERO_DATE) return "";
    if (CellValues.checkDay(Number(parts[1]), Number(parts[2]), Number(parts[3]))) return "";
    return parts[0];
};

// The text with another date: only the date changes (the time, its decimals and its zone stay). A text with no date
// becomes the date (a date and a time: at the start of the day)
CellValues.putDate = function (text, date, type) {
    const clean = String(text || "").trim();
    if (new RegExp("^" + DATE_PART).test(clean)) return date + clean.slice(DATE_TEXT_LENGTH);
    if (type.form == "datetime") return date + " " + DAY_START_TIME;
    return date;
};
