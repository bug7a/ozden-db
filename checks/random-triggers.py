# Bismillah
#
# random-triggers.py - Ozden DB v0.4
# TRIGGERS NOBODY WROTE BY HAND, for the judge of core/tests/trigger_judge.rs: the statements of a person (an INSERT, an
# UPDATE, a DELETE, with joins, aliases, subqueries, dates, names in quotes, comments and texts that hold the name of a
# column), put together by chance over its tables. The server says whether a trigger still works after a change of the
# structure, so what the app reads wrong is found without anyone thinking of it first.
#     python3 checks/random-triggers.py mysql 100 1 > /tmp/triggers.txt        (kind, count, seed)
#     OZDEN_DB_JUDGE_FILE=/tmp/triggers.txt cargo test -p ozden-db-core --test trigger_judge mysql -- --nocapture
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

import random
import sys

KIND, COUNT, SEED = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
pick = random.Random(SEED)

# The tables of the judge (TABLES): the columns that hold a text; every one has "id", a number
TABLES = {
    "log": ["status", "note", "amount"],
    "kept": ["status", "note", "amount"],
    "buyers": ["status", "note"],
    "status": ["code"],
    "days": ["date", "day"],
    "shifts": ["start", "hour"],
}
ORDERS = ["status", "note", "amount"]
ALIASES = ["l", "b", "x", "status", "note", "day", "t1"]
DEPTH_MAX = 3
QUOTE = {"mysql": "`", "postgres": '"', "sqlite": '"'}[KIND]


def chance(percent):
    return pick.random() * 100 < percent


def name(word):
    """A name as a person writes it: bare, in quotes, in capitals"""
    if chance(12):
        return QUOTE + word + QUOTE
    return word.upper() if chance(4) else word


def table_name(word):
    return QUOTE + word + QUOTE if chance(10) else word


class Scope:
    """The tables a statement reads here: [(the name before the dot, its text columns)]"""

    def __init__(self, sources, outer=None):
        self.sources = sources
        self.outer = outer

    def column(self, wanted=None):
        sources = self.sources
        if self.outer and self.outer.sources and chance(20):
            return self.outer.column(wanted)
        place, columns = pick.choice(sources)
        column = wanted or pick.choice(columns)
        if wanted is None and not columns:
            column = "id"
        is_told_apart = len(sources) > 1 or self.outer
        if place and (chance(85) if is_told_apart else chance(35)):
            return name(place) + "." + name(column)
        return name(column)


def new_row(column=None):
    return pick.choice(["NEW", "NEW", "NEW", "new"]) + "." + name(column or pick.choice(ORDERS))


def literal():
    words = ["x", "ls", "bn", "dd", "status", "note of the day", "NEW.status", "it''s", "log", "", "day"]
    return "'" + pick.choice(words) + "'"


def day_text():
    return "'2026-01-0" + str(pick.randint(1, 9)) + "'"


def number(scope, depth):
    choices = [str(pick.randint(1, 9)), "NEW.id"]
    if scope.sources:
        choices += [scope.column("id")] * 2
    if depth < DEPTH_MAX:
        choices += [
            "LENGTH(" + text(scope, depth + 1) + ")",
            "(SELECT COUNT(*) FROM " + table_name(pick.choice(list(TABLES))) + ")",
            number(scope, depth + 1) + " + 1",
        ]
    return pick.choice(choices)


def moment(scope, depth):
    """A date worked out, in the words of the kind"""
    hour = "hour" if any("hour" in columns for _, columns in scope.sources) else None
    day = day_text()
    if KIND == "mysql":
        count = pick.choice([str(pick.randint(1, 9)), "'2'", "(1 + 1)", "NEW.id", "NEW.id * 2"] + ([scope.column("hour")] * 3 if hour else []))
        unit = pick.choice(["DAY", "HOUR", "MINUTE", "MONTH", "day", "hour", "WEEK", "YEAR"])
        return pick.choice(
            [
                f"DATE_ADD({day}, INTERVAL {count} {unit})",
                f"DATE_SUB({day}, INTERVAL {count} {unit})",
                f"CAST({day} AS DATE) + INTERVAL {count} {unit}",
                f"TIMESTAMPADD({unit}, 2, {day})",
                f"TIMESTAMPDIFF({unit}, {day}, {day_text()})",
                f"EXTRACT({unit} FROM {day})",
                f"{unit}({day})" if unit.upper() not in ("MINUTE",) else f"DAY({day})",
                f"DATE({day})",
                f"DATE_FORMAT({day}, '%Y')",
            ]
        )
    if KIND == "postgres":
        unit = pick.choice(["DAY", "HOUR", "day", "hour", "month", "YEAR"])
        times = pick.choice(["", " * 2", " * NEW.id"] + ([" * " + scope.column("hour") + "::int"] * 3 if hour else []))
        return pick.choice(
            [
                f"({day}::date + INTERVAL '1 {unit}'{times})::text",
                f"({day}::date + INTERVAL '1' {unit}{times})::text",
                f"({day}::date + INTERVAL '1 2' DAY TO HOUR)::text",
                f"EXTRACT({unit} FROM {day}::timestamp)::text",
                f"date_trunc('{unit}', {day}::timestamp)::text",
                f"(date {day})::text",
                f"to_char({day}::date, 'YYYY')",
                f"CAST({day} AS date)::text",
            ]
        )
    return pick.choice([f"date({day}, '+1 day')", f"strftime('%d', {day})", f"datetime({day})", f"CAST({day} AS text)"])


def text(scope, depth=0):
    if depth >= DEPTH_MAX or chance(45):
        choices = [literal(), new_row()]
        if scope.sources:
            choices += [scope.column()] * 3
        return pick.choice(choices)
    a, b = text(scope, depth + 1), text(scope, depth + 1)
    both = f"CONCAT({a}, {b})" if KIND == "mysql" else f"{a} || {b}"
    trimmed = f"TRIM({a})" if KIND == "sqlite" else pick.choice([f"TRIM({a})", f"TRIM('d' FROM {a})", f"TRIM(LEADING 'd' FROM {a})"])
    part = f"SUBSTR({a}, 1, 2)" if KIND == "sqlite" else pick.choice([f"SUBSTR({a}, 1, 2)", f"SUBSTRING({a} FROM 1 FOR 2)"])
    return pick.choice(
        [
            both,
            f"COALESCE({a}, {b})",
            f"NULLIF({a}, {b})",
            f"UPPER({a})",
            f"REPLACE({a}, 's', {b})",
            trimmed,
            part,
            f"CASE WHEN {condition(scope, depth + 1)} THEN {a} ELSE {b} END",
            f"CASE {a} WHEN {literal()} THEN {b} END",
            f"CAST({a} AS {'CHAR' if KIND == 'mysql' else 'text'})",
            f"(SELECT {one_value(scope, depth + 1)})",
            moment(scope, depth),
            moment(scope, depth),
        ]
    )


def one_value(outer, depth):
    """A subquery of one value, without its SELECT"""
    words, scope = from_list(outer, depth, 1)
    return f"MAX({text(scope, depth + 1)}) FROM {words}" + where(scope, depth)


def condition(scope, depth=0):
    a = text(scope, depth + 1)
    inner_words, inner = from_list(scope, depth + 1, 1)
    choices = [
        f"{a} = {text(scope, depth + 1)}",
        f"{a} <> {literal()}",
        f"{a} IS NOT NULL",
        f"{a} LIKE '%s%'",
        f"{a} IN ('ls', {literal()})",
        f"{a} BETWEEN 'a' AND 'z'",
        f"{number(scope, depth + 1)} < {number(scope, depth + 1)}",
    ]
    if KIND != "mysql":
        choices.append(f"{a} IS DISTINCT FROM {literal()}")
    if depth < DEPTH_MAX:
        choices += [
            f"{a} IN (SELECT {inner.column()} FROM {inner_words})",
            f"EXISTS (SELECT {pick.choice(['1', '*', inner.column()])} FROM {inner_words}{where(inner, depth + 1)})",
            f"{condition(scope, depth + 1)} {pick.choice(['AND', 'OR'])} {condition(scope, depth + 1)}",
            f"NOT ({condition(scope, depth + 1)})",
        ]
    return pick.choice(choices)


def where(scope, depth):
    return " WHERE " + condition(scope, depth + 1) if chance(60) else ""


def source(depth, taken):
    """A table of a FROM: (its words, the name before the dot, its columns)"""
    if depth < 2 and chance(12):
        words, inner = from_list(None, depth + 1, 1)
        place, columns = inner.sources[0]
        column = pick.choice(columns)
        alias = free_alias(taken)
        seen = pick.choice([column, "word"])
        as_word = f" AS {seen}" if seen != column else ""
        dot = f"{place}." if chance(50) else ""
        return f"(SELECT {dot}id, {dot}{column}{as_word} FROM {words}) {alias}", alias, [seen]
    table = pick.choice(list(TABLES))
    if table in taken or chance(50):
        alias = free_alias(taken)
        return f"{table_name(table)} {pick.choice(['', 'AS '])}{alias}", alias, TABLES[table]
    return table_name(table), table, TABLES[table]


def free_alias(taken):
    return pick.choice([alias for alias in ALIASES if alias not in taken])


def from_list(outer, depth, most=2):
    taken = set()
    words, place, columns = source(depth, taken)
    taken.add(place)
    sources = [(place, columns)]
    if most > 1 and chance(35):
        more, second, second_columns = source(depth, taken)
        sources.append((second, second_columns))
        how = pick.choice([", ", " JOIN ", " LEFT JOIN ", " CROSS JOIN "])
        on = pick.choice([f" ON {place}.id < {second}.id", f" ON {second}.{pick.choice(second_columns)} <> {place}.{pick.choice(columns)}", " USING (id)"])
        words += how + more + (on if "JOIN" in how and "CROSS" not in how else "")
    return words, Scope(sources, outer)


def comment():
    return pick.choice([" /* the status of the log */ ", " /* note */ "]) if chance(6) else " "


def columns_of(table):
    columns = TABLES[table]
    return pick.sample(columns, pick.randint(1, len(columns)))


def query(count, depth=0):
    words, scope = from_list(None, depth)
    cells = []
    for _ in range(count):
        cell = text(scope, depth + 1)
        cells.append(cell + (f" AS {pick.choice(['status', 'word', 'day'])}" if chance(15) else ""))
    tail = where(scope, depth)
    if chance(10):
        tail += " ORDER BY " + scope.column("id") if chance(50) else " ORDER BY 1"
    return f"SELECT{comment()}{pick.choice(['', '', '', 'DISTINCT '])}{', '.join(cells)} FROM {words}{tail}"


def insert():
    table = pick.choice(list(TABLES))
    columns = columns_of(table)
    target = f"INSERT INTO {table_name(table)} ({', '.join(name(column) for column in columns)})"
    if chance(45):
        return f"{target} VALUES ({', '.join(text(Scope([]), 1) for _ in columns)})"
    rows = query(len(columns))
    if chance(12):
        rows += " UNION ALL " + query(len(columns)).split(" ORDER BY ")[0]
        rows = rows.replace(" ORDER BY 1 UNION", " UNION")
    return f"{target} {rows}"


def insert_all():
    """A row of every column, or the row of another table"""
    table = pick.choice(list(TABLES))
    alike = [other for other in TABLES if len(TABLES[other]) == len(TABLES[table]) and other != table]
    if alike and chance(60):
        other = pick.choice(alike)
        alias = free_alias(set())
        return pick.choice([f"INSERT INTO {table} SELECT * FROM {other}", f"INSERT INTO {table} SELECT {alias}.* FROM {other} {alias}"])
    cells = ", ".join(text(Scope([]), 1) for _ in TABLES[table])
    return f"INSERT INTO {table} VALUES (NEW.id, {cells})"


def update():
    table = pick.choice(list(TABLES))
    alias = free_alias(set()) if chance(30) else ""
    scope = Scope([(alias or table, TABLES[table])])
    sets = ", ".join(f"{name(column)} = {text(scope, 1)}" for column in columns_of(table))
    as_alias = f" AS {alias}" if alias else ""
    return f"UPDATE {table_name(table)}{as_alias}{comment()}SET {sets}{where(scope, 0)}"


def delete():
    table = pick.choice(list(TABLES))
    return f"DELETE FROM {table_name(table)}{where(Scope([(table, TABLES[table])]), 0)}"


def block():
    """Statements in the words of the procedures of the kind"""
    inner = simple()
    test = condition(Scope([]), 1)
    if KIND == "mysql":
        variable = pick.choice(["status", "n", "day"])
        words, scope = from_list(None, 0, 1)
        return pick.choice(
            [
                f"IF {test} THEN {inner}; END IF",
                f"IF {test} THEN {inner}; ELSE {simple()}; END IF",
                f"SET @word = (SELECT {one_value(None, 1)}); INSERT INTO kept (note) VALUES (@word)",
                f"BEGIN DECLARE {variable} VARCHAR(40); SELECT MAX({text(scope, 2)}) INTO {variable} FROM {words}; INSERT INTO kept (note) VALUES ({variable}); END",
            ]
        )
    if KIND == "postgres":
        words, scope = from_list(None, 0, 1)
        return pick.choice(
            [
                f"IF {test} THEN {inner}; END IF",
                f"IF {test} THEN {inner}; ELSE {simple()}; END IF",
                f"PERFORM {text(scope, 1)} FROM {words}",
                "EXECUTE '" + inner.replace("'", "''") + "'" if "NEW" not in inner.upper() else f"IF {test} THEN {inner}; END IF",
            ]
        )
    return inner


def simple():
    return pick.choice([insert, insert, insert, insert_all, update, update, delete])()


def body():
    statements = [simple() if chance(80) else block() for _ in range(pick.choice([1, 1, 1, 2]))]
    return "; ".join(statements) + ";"


for _ in range(COUNT):
    print(body())
