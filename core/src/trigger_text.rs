// Bismillah
//
// trigger_text.rs - Ozden DB v0.4
// WHAT A TRIGGER SAYS OF A TABLE (uses.rs asks before a change of the structure): its text is read word by word, and each
// name is looked up: the column of which table it is ("c.name" with "FROM clients c" is of clients), and whether the rows of
// the table are taken whole (INSERT INTO log VALUES (...), SELECT NEW.*, SELECT * FROM log): such a statement counts the
// columns, so one more or one less stops it, or moves its values into other columns. WHY what is not known is taken for a
// use: a change refused for nothing can be made in an SQL tab, a trigger that fails stops every write of its table.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Language {
    MySql,
    Postgres,
    Sqlite,
}

/// What a change takes from the texts that name it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Lost<'a> {
    /// The table gets another name
    Table,
    /// The table goes, with its own triggers
    Dropped,
    /// A column gets another name
    Name(&'a str),
    /// A column goes
    Column(&'a str),
    /// A column comes
    Count,
}

impl<'a> Lost<'a> {
    pub fn column(&self) -> Option<&'a str> {
        match self {
            Self::Name(column) | Self::Column(column) => Some(column),
            Self::Table | Self::Dropped | Self::Count => None,
        }
    }
}

/// How a trigger uses what the change takes away
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Use {
    Named,
    /// It takes or gives whole rows of the table
    WholeRows,
}

/// What a change takes away, looked for in the text of a trigger
pub(crate) struct Target<'a> {
    /// The table and what changes with it (a partition of PostgreSQL): (its schema, its name)
    pub tables: &'a [(String, String)],
    /// Where a table named without its schema is looked for
    pub near: &'a [&'a str],
    /// The name of the column is written as the language compares it
    pub lost: Lost<'a>,
    /// The trigger is of one of the tables: NEW and OLD are its rows
    pub is_own: bool,
    /// The names its changed rows have as tables (REFERENCING NEW TABLE AS ... of PostgreSQL)
    pub row_tables: &'a [String],
    /// Where the column stands among the columns of the table (1: the first one); PostgreSQL lets an INSERT give only the
    /// values of the first ones
    pub column_place: Option<usize>,
    pub language: Language,
}

/// The table a word before a column stands for ("c" of c.name)
#[derive(Clone, Copy, Debug, PartialEq)]
enum Owner {
    Ours,
    Other,
    NotKnown,
}

/// A table of a FROM, a JOIN or an UPDATE
struct TableRef<'a> {
    /// Where its name stands
    place: usize,
    alias: Option<&'a str>,
}

/// What a text is read as
#[derive(Debug, PartialEq)]
pub(crate) enum Part {
    /// A word of the language or a name, in small letters, as the server compares it
    Word(String),
    /// A name in its quotes: never a word of the language
    Quoted(String),
    /// A text (only where a row may be read as a JSON: parts_of)
    Text(String),
    Sign(char),
}

const ROW_NAMES: &[&str] = &["new", "old"];
const INSERT_WORDS: &[&str] = &["insert", "replace"];
/// The words that may stand between INSERT and the table
const INSERT_MODIFIERS: &[&str] = &["into", "ignore", "low_priority", "high_priority", "delayed"];
/// The words a list of tables begins after
const TABLE_WORDS: &[&str] = &["from", "join", "straight_join", "update"];
/// The words that begin the rows of an INSERT
const ROW_WORDS: &[&str] = &["values", "value", "select", "with", "table"];
/// The words that begin a query in parentheses
const QUERY_WORDS: &[&str] = &["select", "with", "values", "table"];
/// The words before a * that is every column (not a product, not COUNT(*))
const STAR_WORDS: &[&str] = &["select", "distinct", "distinctrow", "all", "returning"];
/// The words after it
const AFTER_STAR_WORDS: &[&str] = &["from", "into"];
/// The words before "( NEW.* )" where its columns are so many values; after the name of a function it is one value
const VALUES_WORDS: &[&str] = &[
    "values",
    "row",
    "select",
    "distinct",
    "on",
    "in",
    "any",
    "some",
    "all",
    "and",
    "or",
    "not",
    "when",
    "then",
    "else",
    "returning",
    "by",
    "where",
];
/// The words that stand right before a table out of TABLE_WORDS and INSERT_WORDS
const OTHER_TABLE_WORDS: &[&str] = &[
    "table",
    "truncate",
    "only",
    "lock",
    "analyze",
    "copy",
    "references",
];
/// The words before TABLE in a statement that does not read its rows
const NOT_READ_WORDS: &[&str] = &[
    "create",
    "alter",
    "drop",
    "truncate",
    "lock",
    "temporary",
    "temp",
    "unlogged",
    "new",
    "old",
];
/// The words that may stand between FROM or UPDATE and the table
const TABLE_MODIFIERS: &[&str] = &["only", "lateral", "low_priority", "ignore"];
/// The units of a time, which may be the names of columns
const UNITS: &[&str] = &[
    "microsecond",
    "second",
    "minute",
    "hour",
    "day",
    "week",
    "month",
    "quarter",
    "year",
];
/// The units of MySQL made of two (INTERVAL '8:30' HOUR_MINUTE): words of the language only, never a column
const MYSQL_TWO_UNITS: &[&str] = &[
    "second_microsecond",
    "minute_microsecond",
    "minute_second",
    "hour_microsecond",
    "hour_second",
    "hour_minute",
    "day_microsecond",
    "day_second",
    "day_minute",
    "day_hour",
    "year_month",
];
/// The functions whose first word is one
const UNIT_FUNCTIONS: &[&str] = &["extract", "timestampadd", "timestampdiff"];
/// The words a value follows, beside the ones of NOT_NAMES
const OPERATOR_WORDS: &[&str] = &[
    "between",
    "binary",
    "collate",
    "distinct",
    "div",
    "escape",
    "interval",
    "like",
    "mod",
    "regexp",
    "rlike",
    "separator",
    "update",
    "xor",
];
/// The words that begin a statement with tables in parentheses
const STATEMENT_WORDS: &[&str] = &[
    "select", "with", "values", "table", "delete", "update", "insert", "merge",
];
/// The words that are no table and no alias of one
const NOT_NAMES: &[&str] = &[
    "and",
    "as",
    "begin",
    "by",
    "case",
    "cross",
    "do",
    "else",
    "elsif",
    "end",
    "except",
    "exists",
    "fetch",
    "for",
    "force",
    "from",
    "full",
    "group",
    "having",
    "if",
    "ignore",
    "in",
    "inner",
    "intersect",
    "into",
    "is",
    "join",
    "lateral",
    "left",
    "limit",
    "lock",
    "loop",
    "natural",
    "not",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "outer",
    "partition",
    "returning",
    "right",
    "select",
    "set",
    "straight_join",
    "tablesample",
    "then",
    "union",
    "use",
    "using",
    "values",
    "when",
    "where",
    "while",
    "window",
    "with",
];

impl Target<'_> {
    /// None: the trigger goes on after the change
    pub fn use_in(&self, parts: &[Part]) -> Option<Use> {
        let refs = table_refs(parts);
        if matches!(self.lost, Lost::Table | Lost::Dropped) {
            let is_used = (0..parts.len()).any(|place| {
                self.is_table(parts, place) && self.stands_for_table(parts, &refs, place)
            });
            return is_used.then_some(Use::Named);
        }
        let is_in_records = self.is_in_records(parts, &refs);
        let is_named = self.lost.column().is_some_and(|column| {
            (0..parts.len()).any(|place| match &parts[place] {
                Part::Text(text) => text == column && is_in_records && is_key_of_json(parts, place),
                _ => {
                    name_at(parts, place) == Some(column)
                        && self.is_of_ours(parts, &refs, place, is_in_records)
                }
            })
        });
        // (jsonb_populate_record(NULL::log, to_jsonb(NEW)): every column by its name)
        let is_copied_by_names = || {
            let is_copy =
                |part: &Part| matches!(part, Part::Word(word) if word.contains("populate_record"));
            matches!(self.lost, Lost::Name(_)) && is_in_records && parts.iter().any(is_copy)
        };
        if is_named || is_copied_by_names() {
            return Some(Use::Named);
        }
        let has_other_count = matches!(self.lost, Lost::Column(_) | Lost::Count);
        let takes_whole_rows = has_other_count
            && (0..parts.len()).any(|place| {
                self.is_filled_whole(parts, place)
                    || self.is_read_whole(parts, &refs, place, is_in_records)
            });
        takes_whole_rows.then_some(Use::WholeRows)
    }

    /// Is every column of the table read by a * (SELECT *, l.*)?
    pub fn reads_every_column(&self, parts: &[Part]) -> bool {
        let refs = table_refs(parts);
        let is_in_records = self.is_in_records(parts, &refs);
        (0..parts.len()).any(|place| self.is_read_whole(parts, &refs, place, is_in_records))
    }

    /// May a variable of the text hold a row of the table? WHY not when it is only written: "INSERT INTO log VALUES (r.*)"
    /// gives the row of another one
    fn is_in_records(&self, parts: &[Part], refs: &[TableRef]) -> bool {
        let takes_own_row = |place: usize| {
            is_word(parts, place, ROW_NAMES)
                && !(place > 0 && is_word(parts, place - 1, &["return"]))
                && !(parts.get(place + 1) == Some(&Part::Sign('.'))
                    && name_at(parts, place + 2).is_some())
        };
        let gives_row = |place: usize| {
            self.is_table(parts, place)
                && (statement_of(parts, place).any(|at| is_word(parts, at, &["returning"]))
                    || (self.language == Language::Postgres
                        && is_type_or_text(parts, first_of_name(parts, place), place)))
        };
        refs.iter().any(|found| self.is_ours(parts, found.place))
            || (0..parts.len())
                .any(|place| (self.is_own && takes_own_row(place)) || gives_row(place))
    }

    /// Is the column named at place one of the table?
    fn is_of_ours(
        &self,
        parts: &[Part],
        refs: &[TableRef],
        place: usize,
        is_in_records: bool,
    ) -> bool {
        if is_function_or_unit(parts, place, self.language) {
            return false;
        }
        if let Some(row) = qualifier(parts, place) {
            // (excluded.size of ON CONFLICT: the row that was to be written)
            if row == "excluded" {
                return statement_of(parts, place).any(|at| {
                    self.is_table(parts, at) && is_after_insert(parts, first_of_name(parts, at))
                });
            }
            return match self.owner_of(parts, refs, row) {
                Owner::Ours => true,
                Owner::Other => false,
                Owner::NotKnown => is_in_records,
            };
        }
        // SELECT c.title AS name, @name: a name given there, '...'::name: a type. FROM name, name.size: a table
        let is_given = place > 0
            && (is_word(parts, place - 1, &["as"])
                || parts[place - 1] == Part::Sign('@')
                || (place > 1 && parts[place - 2..place] == [Part::Sign(':'), Part::Sign(':')]));
        let is_table_name = refs.iter().any(|found| found.place == place)
            || parts.get(place + 1) == Some(&Part::Sign('.'));
        if is_given || is_table_name {
            return false;
        }
        if let Some(target) = insert_target(parts, place) {
            return self.is_table(parts, target);
        }
        // (SET size = size: the first one is the column)
        let is_set = parts.get(place + 1) == Some(&Part::Sign('='));
        if !is_set && name_at(parts, place).is_some_and(|name| is_variable(parts, name)) {
            return false;
        }
        // WHY the whole statement: which of its tables has the column is not known here
        statement_of(parts, place).any(|at| {
            self.is_table(parts, at)
                || (refs.iter().any(|found| found.place == at) && self.is_ours(parts, at))
        })
    }

    fn owner_of(&self, parts: &[Part], refs: &[TableRef], row: &str) -> Owner {
        if ROW_NAMES.contains(&row) {
            return match self.is_own {
                true => Owner::Ours,
                false => Owner::Other,
            };
        }
        let named: Vec<&TableRef> = refs
            .iter()
            .filter(|found| found.alias == Some(row) || name_at(parts, found.place) == Some(row))
            .collect();
        if named.iter().any(|found| self.is_ours(parts, found.place)) {
            return Owner::Ours;
        }
        let has_its_name = self.tables.iter().any(|(_, table)| table == row);
        match named.is_empty() || has_its_name {
            true => Owner::NotKnown,
            false => Owner::Other,
        }
    }

    /// The table, or the changed rows of its own trigger as a table
    fn is_ours(&self, parts: &[Part], place: usize) -> bool {
        let is_row_table = || {
            self.is_own
                && qualifier(parts, place).is_none()
                && name_at(parts, place)
                    .is_some_and(|name| self.row_tables.iter().any(|row| row == name))
        };
        self.is_table(parts, place) || is_row_table()
    }

    fn is_table(&self, parts: &[Part], place: usize) -> bool {
        let Some(name) = name_at(parts, place) else {
            return false;
        };
        let schema = qualifier(parts, place);
        self.tables.iter().any(|(of_schema, table)| {
            table == name
                && match schema {
                    Some(schema) => schema == of_schema,
                    None => self.near.contains(&of_schema.as_str()) && !is_made_there(parts, name),
                }
        })
    }

    /// Is the name at place, which is the one of the table, not the one of a column or of a variable? WHY: a table may
    /// have the name of a column of another one (status), and it goes without stopping what writes that column
    fn stands_for_table(&self, parts: &[Part], refs: &[TableRef], place: usize) -> bool {
        if refs.iter().any(|found| found.place == place) {
            return true;
        }
        let first = first_of_name(parts, place);
        let is_after = |first: usize, words: &[&str]| first > 0 && is_word(parts, first - 1, words);
        let statement = statement_of(parts, place);
        let has_before =
            |words: &[&str]| (statement.start..place).any(|at| is_word(parts, at, words));
        if is_after(first, OTHER_TABLE_WORDS)
            // DELETE FROM a USING log; EXECUTE '...' USING status
            || (is_after(first, &["using"]) && has_before(&["delete", "merge"]))
            // CREATE TEMPORARY TABLE a LIKE log; DROP TABLE IF EXISTS log
            || (is_after(first, &["like", "exists"]) && has_before(&["create", "drop"]))
            || (self.language == Language::Postgres && is_type_or_text(parts, first, place))
        {
            return true;
        }
        // (SELECT a INTO status: a variable)
        is_after_insert(parts, first)
            || is_after(first, &["merge"])
            || is_merge_target(parts, first)
    }

    /// INSERT INTO log VALUES (...), with no list of the columns: every column of the table has its value there. place: of
    /// the name of the table. WHY not a new column in PostgreSQL: a value less than the columns is right there
    fn is_filled_whole(&self, parts: &[Part], place: usize) -> bool {
        if !self.is_table(parts, place)
            || (self.language == Language::Postgres && self.lost == Lost::Count)
        {
            return false;
        }
        let first = first_of_name(parts, place);
        // MERGE INTO log USING ... THEN INSERT VALUES (...)
        let is_merged = is_merge_target(parts, first)
            && statement_of(parts, place)
                .any(|at| is_word(parts, at, INSERT_WORDS) && is_word(parts, at + 1, ROW_WORDS));
        is_merged
            || (is_after_insert(parts, first)
                && rows_start(parts, place + 1)
                    .is_some_and(|rows| self.reaches_column(parts, rows)))
    }

    /// false: the INSERT gives no value to the column, which stands behind the ones it fills. rows: rows_start()
    fn reaches_column(&self, parts: &[Part], rows: usize) -> bool {
        let is_exact = self.language != Language::Postgres || !is_word(parts, rows, &["values"]);
        match self.column_place.filter(|_| !is_exact) {
            Some(column_place) => {
                given_count(parts, rows + 1).is_none_or(|count| column_place <= count)
            }
            None => true,
        }
    }

    /// SELECT NEW.*, SELECT * FROM log, TABLE log: every column of the table, one after the other. place: of the sign or
    /// the word
    fn is_read_whole(
        &self,
        parts: &[Part],
        refs: &[TableRef],
        place: usize,
        is_in_records: bool,
    ) -> bool {
        if is_word(parts, place, &["table"]) {
            let is_read = place == 0 || !is_word(parts, place - 1, NOT_READ_WORDS);
            return is_read
                && self.feeds_columns(parts, place)
                && self.is_ours(parts, last_of_name(parts, place + 1));
        }
        if place == 0
            || parts.get(place) != Some(&Part::Sign('*'))
            || !self.feeds_columns(parts, place)
        {
            return false;
        }
        if parts[place - 1] == Part::Sign('.') {
            // to_jsonb(NEW.*)
            if is_argument(parts, place) {
                return false;
            }
            // NEW.*, (NEW).*, ($1).*
            let row = match parts.get(place.wrapping_sub(2)) {
                Some(Part::Sign(')')) => name_at(parts, place.wrapping_sub(3)),
                _ => name_at(parts, place.wrapping_sub(2)),
            };
            return match row.map_or(Owner::NotKnown, |row| self.owner_of(parts, refs, row)) {
                Owner::Ours => true,
                Owner::Other => false,
                Owner::NotKnown => is_in_records,
            };
        }
        // (SELECT DISTINCT ON (a) * FROM log: what comes after it tells it too)
        let is_last = is_word(parts, place + 1, AFTER_STAR_WORDS)
            || parts.get(place + 1) == Some(&Part::Sign(','));
        let is_every_column = parts[place - 1] == Part::Sign(',')
            || is_word(parts, place - 1, STAR_WORDS)
            || (is_last && parts[place - 1] != Part::Sign('('));
        // (EXISTS (SELECT * ...) counts no column)
        let is_asked = place > 2
            && parts[place - 2] == Part::Sign('(')
            && is_word(parts, place - 3, &["exists"]);
        let sources = match is_word(parts, place - 1, &["returning"]) {
            true => statement_of(parts, place).collect(),
            false => query_after(parts, place),
        };
        is_every_column
            && !is_asked
            && refs
                .iter()
                .any(|found| sources.contains(&found.place) && self.is_ours(parts, found.place))
    }

    /// Do the columns of this query go into others by their places? WHY always in MySQL: a SELECT of a trigger there fills a
    /// table or variables, one for each column. In PostgreSQL it may fill a record, which has the columns by their names
    fn feeds_columns(&self, parts: &[Part], place: usize) -> bool {
        if self.language != Language::Postgres {
            return true;
        }
        let statement = statement_of(parts, place);
        let has_before =
            |words: &[&str]| (statement.start..place).any(|at| is_word(parts, at, words));
        let has_insert_after = (place..statement.end).any(|at| is_word(parts, at, INSERT_WORDS));
        // SELECT * INTO a, b FROM log; FOR a, b IN SELECT * FROM log (one column more: it is left out there)
        let fills_some = self.lost != Lost::Count
            && statement.clone().any(|at| {
                let first = at + 1 + usize::from(is_word(parts, at + 1, &["strict"]));
                is_word(parts, at, &["into", "for"])
                    && parts.get(last_of_name(parts, first) + 1) == Some(&Part::Sign(','))
            });
        has_before(INSERT_WORDS)
            || has_before(&["cursor", "open"])
            || (has_before(&["with"]) && has_insert_after)
            || fills_some
    }
}

/// The count of the values in "( ... )" that begins at place. None: it is not known (NEW.*)
fn given_count(parts: &[Part], place: usize) -> Option<usize> {
    let end = after_parentheses(parts, place);
    let mut count = 1;
    let mut at = place + 1;
    while at + 1 < end {
        match parts.get(at)? {
            Part::Sign('*') if parts[at - 1] == Part::Sign('.') => return None,
            Part::Sign('(') => {
                at = after_parentheses(parts, at);
                continue;
            }
            Part::Sign(',') => count += 1,
            _ => {}
        }
        at += 1;
    }
    Some(count)
}

/// Where the rows of an INSERT begin ("VALUES", "SELECT"). None: the list of its columns comes after the name of the table
fn rows_start(parts: &[Part], after: usize) -> Option<usize> {
    let mut next = after;
    loop {
        // INSERT INTO log PARTITION (p0) VALUES ...
        if is_word(parts, next, &["partition"]) {
            next = after_parentheses(parts, next + 1);
        // INSERT INTO log AS l VALUES ...
        } else if is_word(parts, next, &["as"]) {
            next += 2;
        // INSERT INTO log OVERRIDING SYSTEM VALUE VALUES ...
        } else if is_word(parts, next, &["overriding"]) {
            next += 3;
        } else {
            break;
        }
    }
    if is_word(parts, next, ROW_WORDS) {
        return Some(next);
    }
    // INSERT INTO log (SELECT ...), and not INSERT INTO log ("values", at): PostgreSQL takes it without its quotes too
    let is_column = is_word(parts, next + 1, &["values"])
        && matches!(parts.get(next + 2), Some(Part::Sign(',' | ')')));
    let is_query = parts.get(next) == Some(&Part::Sign('('))
        && is_word(parts, next + 1, QUERY_WORDS)
        && !is_column;
    is_query.then_some(next + 1)
}

/// The place after "( ... )" that begins at place
fn after_parentheses(parts: &[Part], place: usize) -> usize {
    let mut depth = 0;
    for (at, part) in parts.iter().enumerate().skip(place) {
        match part {
            Part::Sign('(') => depth += 1,
            Part::Sign(')') => depth -= 1,
            _ => {}
        }
        if depth <= 0 {
            return at + 1;
        }
    }
    parts.len()
}

/// true: the text makes a temporary table of this name, so it means that one
fn is_made_there(parts: &[Part], name: &str) -> bool {
    (1..parts.len()).any(|at| {
        let after = match is_word(parts, at + 1, &["if"]) {
            // IF NOT EXISTS
            true => at + 4,
            false => at + 1,
        };
        is_word(parts, at, &["table"])
            && is_word(parts, at - 1, &["temporary", "temp"])
            && name_at(parts, after) == Some(name)
    })
}

/// PostgreSQL: "row log%ROWTYPE", "size log.size%TYPE", "NULL::log", "DECLARE row log;", and a name written as a text for
/// an EXECUTE ('log'). first: where the name begins, with its schema
fn is_type_or_text(parts: &[Part], first: usize, place: usize) -> bool {
    let sign = |at: usize| match parts.get(at) {
        Some(Part::Sign(sign)) => Some(*sign),
        _ => None,
    };
    let last = last_of_name(parts, place);
    let before = first.checked_sub(1);
    let sign_before = before.and_then(sign);
    let is_declared = || {
        let body = (0..parts.len()).find(|at| is_word(parts, *at, &["begin"]));
        body.is_some_and(|body| place < body)
            && before.is_some_and(|at| {
                name_at(parts, at).is_some() && !is_word(parts, at, &["declare", "default"])
            })
    };
    sign(last + 1) == Some('%')
        || sign_before == Some(':')
        || (sign_before == Some('\'') && sign(last + 1) == Some('\''))
        || is_declared()
}

/// Is the name at place a word of the language, not a column with the same name: date('now'), INTERVAL 1 DAY,
/// EXTRACT(DAY FROM a), TIMESTAMPDIFF(DAY, a, b)?
fn is_function_or_unit(parts: &[Part], place: usize, language: Language) -> bool {
    if parts.get(place + 1) == Some(&Part::Sign('(')) {
        return true;
    }
    if place == 0 || !is_word(parts, place, UNITS) {
        return false;
    }
    if parts[place - 1] == Part::Sign('(') {
        return place > 1 && is_word(parts, place - 2, UNIT_FUNCTIONS);
    }
    match language {
        Language::MySql => is_unit_of_mysql(parts, place),
        Language::Postgres => is_unit_of_postgres(parts, place),
        Language::Sqlite => false,
    }
}

/// MySQL: INTERVAL, a number that may be worked out (INTERVAL NEW.hour * 2 HOUR), and its unit: a word right after a value
fn is_unit_of_mysql(parts: &[Part], place: usize) -> bool {
    if is_word(parts, place - 1, &["interval"]) {
        // WHY what comes after it: INTERVAL '1' DAY (a text is left out of the parts), or INTERVAL day * 2 HOUR
        return !has_unit_after(parts, place);
    }
    if !is_own_unit(parts, place) {
        return false;
    }
    let mut depth = 0;
    for at in (statement_of(parts, place).start..place).rev() {
        match parts[at] {
            Part::Sign(')') => depth += 1,
            Part::Sign('(') if depth == 0 => return false,
            Part::Sign('(') => depth -= 1,
            _ if depth > 0 => {}
            Part::Sign(',') => return false,
            Part::Word(_) if is_word(parts, at, &["interval"]) => return true,
            // (the interval before it has its unit)
            Part::Word(_) if at > 0 && is_own_unit(parts, at) => return false,
            _ => {}
        }
    }
    false
}

/// Does the INTERVAL whose first word stands at place have its unit after it?
fn has_unit_after(parts: &[Part], place: usize) -> bool {
    let mut depth = 0;
    for at in place + 1..statement_of(parts, place).end {
        match parts[at] {
            Part::Sign('(') => depth += 1,
            Part::Sign(')') if depth == 0 => return false,
            Part::Sign(')') => depth -= 1,
            _ if depth > 0 => {}
            Part::Sign(',') => return false,
            Part::Word(_) if is_word(parts, at, &["interval"]) => return false,
            Part::Word(_) if is_own_unit(parts, at) => return true,
            _ => {}
        }
    }
    false
}

/// A unit of MySQL right after a value (place is not the first one)
fn is_own_unit(parts: &[Part], place: usize) -> bool {
    let is_unit = is_word(parts, place, UNITS) || is_word(parts, place, MYSQL_TWO_UNITS);
    is_unit && is_end_of_value(&parts[place - 1])
}

/// Does a value end with this part (a number, a column, a parenthesis)? A word right after it is no column
fn is_end_of_value(part: &Part) -> bool {
    match part {
        Part::Word(word) => {
            word == "end"
                || !(NOT_NAMES.contains(&word.as_str()) || OPERATOR_WORDS.contains(&word.as_str()))
        }
        Part::Quoted(_) | Part::Sign(')') => true,
        _ => false,
    }
}

/// PostgreSQL: INTERVAL '1' DAY, INTERVAL '1 5' DAY TO HOUR: the number is always a text, and the unit stands right after it
fn is_unit_of_postgres(parts: &[Part], place: usize) -> bool {
    if is_word(parts, place - 1, &["to"]) {
        return place > 1 && is_word(parts, place - 2, UNITS);
    }
    let is_quote = |at: usize| parts[at] == Part::Sign('\'');
    let mut first = place;
    let mut step_back = |is_of_text: &dyn Fn(usize) -> bool| {
        while first > 0 && is_of_text(first - 1) {
            first -= 1;
        }
    };
    // (a text is left out of the parts, or is one of them, or, in a text of an EXECUTE, comes word by word in its quotes)
    if is_quote(place - 1) {
        step_back(&is_quote);
        step_back(&|at| !is_quote(at));
        step_back(&is_quote);
    } else if matches!(parts[place - 1], Part::Text(_)) {
        first -= 1;
    }
    first > 0 && is_word(parts, first - 1, &["interval"])
}

/// Is what stands at place the argument of a function: to_jsonb(NEW.*)?
fn is_argument(parts: &[Part], place: usize) -> bool {
    parenthesis_around(parts, place).is_some_and(|at| {
        name_at(parts, at - 1).is_some()
            && !is_word(parts, at - 1, VALUES_WORDS)
            && !is_word(parts, at + 1, QUERY_WORDS)
    })
}

/// The place of the "(" a place is in, in its statement; something stands before it
fn parenthesis_around(parts: &[Part], place: usize) -> Option<usize> {
    let mut depth = 0;
    for at in (1..place).rev() {
        match parts[at] {
            Part::Sign(';') => return None,
            Part::Sign(')') => depth += 1,
            Part::Sign('(') if depth > 0 => depth -= 1,
            Part::Sign('(') => return Some(at),
            _ => {}
        }
    }
    None
}

/// The table whose column stands at place in the list of an INSERT: "log" of INSERT INTO log (id, name)
fn insert_target(parts: &[Part], place: usize) -> Option<usize> {
    let list = parenthesis_around(parts, place)?;
    let target = match list > 2 && is_word(parts, list - 2, &["as"]) {
        // INSERT INTO log AS l (id, name)
        true => list - 3,
        false => list - 1,
    };
    name_at(parts, target)?;
    is_after_insert(parts, first_of_name(parts, target)).then_some(target)
}

/// Is the name that begins at first the table an INSERT writes into?
fn is_after_insert(parts: &[Part], first: usize) -> bool {
    let start = start_of_modifiers(parts, first);
    start > 0 && is_word(parts, start - 1, INSERT_WORDS)
}

/// MERGE INTO log
fn is_merge_target(parts: &[Part], first: usize) -> bool {
    let start = start_of_modifiers(parts, first);
    start > 0 && is_word(parts, start - 1, &["merge"])
}

/// Where "LOW_PRIORITY IGNORE INTO" before a name begins
fn start_of_modifiers(parts: &[Part], first: usize) -> usize {
    let mut start = first;
    while start > 0 && is_word(parts, start - 1, INSERT_MODIFIERS) {
        start -= 1;
    }
    start
}

/// Is this the name of a variable: DECLARE a, status INT; DECLARE a text; status text; BEGIN?
fn is_variable(parts: &[Part], name: &str) -> bool {
    let declares = (0..parts.len()).filter(|at| is_word(parts, *at, &["declare"]));
    declares.into_iter().any(|start| {
        let end = (start..parts.len())
            .find(|at| is_word(parts, *at, &["begin"]))
            .unwrap_or(parts.len());
        (start + 1..end).any(|at| {
            let is_first = at == start + 1 || parts[at - 1] == Part::Sign(';');
            let is_next = parts[at - 1] == Part::Sign(',') && is_declared_with(parts, start, at);
            name_at(parts, at) == Some(name) && (is_first || is_next)
        })
    })
}

/// "status" of DECLARE a, b, status INT: only names and commas from the first one to it
fn is_declared_with(parts: &[Part], start: usize, place: usize) -> bool {
    (start + 1..place).all(|at| match (at - start) % 2 {
        1 => name_at(parts, at).is_some(),
        _ => parts[at] == Part::Sign(','),
    })
}

/// to_jsonb(NEW)->>'size': the column by its name in a text
fn is_key_of_json(parts: &[Part], place: usize) -> bool {
    place > 1
        && parts[place - 1] == Part::Sign('>')
        && matches!(parts[place - 2], Part::Sign('-' | '>'))
}

/// The places of the statement a place is in
fn statement_of(parts: &[Part], place: usize) -> std::ops::Range<usize> {
    let is_end = |at: &usize| parts[*at] == Part::Sign(';');
    let start = (0..place).rev().find(is_end).map_or(0, |at| at + 1);
    let end = (place..parts.len()).find(is_end).unwrap_or(parts.len());
    start..end
}

/// The places of the query of the * at place: the rest of it, without the queries in it
fn query_after(parts: &[Part], place: usize) -> Vec<usize> {
    let mut places = Vec::new();
    let mut at = place + 1;
    let mut depth = 0;
    while let Some(part) = parts.get(at) {
        match part {
            Part::Sign(';') => break,
            Part::Sign('(') if is_word(parts, at + 1, QUERY_WORDS) => {
                at = after_parentheses(parts, at);
                continue;
            }
            Part::Sign('(') => depth += 1,
            Part::Sign(')') if depth == 0 => break,
            Part::Sign(')') => depth -= 1,
            _ => {}
        }
        places.push(at);
        at += 1;
    }
    places
}

/// The tables the statements read or change, each with the name it has there
fn table_refs(parts: &[Part]) -> Vec<TableRef<'_>> {
    let mut refs = Vec::new();
    for start in 0..parts.len() {
        // (ON DUPLICATE KEY UPDATE size = 1: a column comes)
        let is_of_key = start > 0 && is_word(parts, start - 1, &["key"]);
        if !is_word(parts, start, TABLE_WORDS) || is_of_key || is_from_of_value(parts, start) {
            continue;
        }
        let mut next = start + 1;
        loop {
            while is_word(parts, next, TABLE_MODIFIERS) {
                next += 1;
            }
            // (a table in parentheses: FROM (log JOIN other))
            while parts.get(next) == Some(&Part::Sign('(')) {
                next += 1;
            }
            if name_at(parts, next).is_none() || is_word(parts, next, NOT_NAMES) {
                break;
            }
            let place = last_of_name(parts, next);
            next = place + 1;
            if is_word(parts, next, &["partition"]) {
                next = after_parentheses(parts, next + 1);
            }
            next += usize::from(is_word(parts, next, &["as"]));
            let alias = name_at(parts, next).filter(|_| !is_word(parts, next, NOT_NAMES));
            next += usize::from(alias.is_some());
            refs.push(TableRef { place, alias });
            if parts.get(next) != Some(&Part::Sign(',')) {
                break;
            }
            next += 1;
        }
    }
    refs
}

/// Is the FROM at place no list of tables: EXTRACT(DAY FROM a), TRIM('x' FROM a), a IS DISTINCT FROM b?
fn is_from_of_value(parts: &[Part], place: usize) -> bool {
    if place == 0 || !is_word(parts, place, &["from"]) {
        return false;
    }
    let is_in_function = || {
        parenthesis_around(parts, place).is_some_and(|at| {
            // (a statement in parentheses, or in the text of a format() PostgreSQL executes, has its own tables)
            let has_statement = (at + 1..place).any(|at| is_word(parts, at, STATEMENT_WORDS));
            name_at(parts, at - 1).is_some() && !has_statement
        })
    };
    is_word(parts, place - 1, &["distinct"]) || is_in_function()
}

/// The name at place, in quotes or not
pub(crate) fn name_at(parts: &[Part], place: usize) -> Option<&str> {
    match parts.get(place) {
        Some(Part::Word(name) | Part::Quoted(name)) => Some(name),
        _ => None,
    }
}

/// true: one of these words of the language stands at place
fn is_word(parts: &[Part], place: usize, words: &[&str]) -> bool {
    matches!(parts.get(place), Some(Part::Word(word)) if words.contains(&word.as_str()))
}

/// The place of "orders" in shop.orders, which begins at place
fn last_of_name(parts: &[Part], place: usize) -> usize {
    let mut last = place;
    while parts.get(last + 1) == Some(&Part::Sign('.')) && name_at(parts, last + 2).is_some() {
        last += 2;
    }
    last
}

/// The place of "shop" in shop.orders, of which place is the last name
fn first_of_name(parts: &[Part], place: usize) -> usize {
    match qualifier(parts, place) {
        Some(_) => place - 2,
        None => place,
    }
}

/// "shop" of shop.orders
fn qualifier(parts: &[Part], place: usize) -> Option<&str> {
    (place > 1 && parts[place - 1] == Part::Sign('.')).then(|| name_at(parts, place - 2))?
}

/// What a trigger does, without "CREATE TRIGGER ... ON orders FOR EACH ROW" (SQLite: without what stands before its
/// BEGIN): its own table is named there
pub(crate) fn body_of(parts: &[Part], language: Language) -> &[Part] {
    let start_words: &[&str] = match language {
        Language::Sqlite => &["begin"],
        _ => &["for", "each", "row"],
    };
    let is_start = |place: &usize| {
        start_words
            .iter()
            .enumerate()
            .all(|(next, word)| is_word(parts, place + next, &[word]))
    };
    let start = (0..parts.len()).find(is_start);
    &parts[start.map_or(0, |place| place + start_words.len())..]
}

/// The names and the signs of a text; comments are left out, and the texts in it too. WHY not the texts of a function of
/// PostgreSQL with an EXECUTE: it runs them as statements
pub(crate) fn parts_of(text: &str, language: Language) -> Vec<Part> {
    let is_postgres = language == Language::Postgres;
    let lower = text.to_lowercase();
    let reads_texts = is_postgres && lower.contains("execute");
    let keeps_texts = is_postgres && (lower.contains("json") || lower.contains("hstore"));
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let size = if is_comment(rest, language) {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else if letter == '\'' && !reads_texts {
            let size = quoted_size(rest, letter, language == Language::MySql);
            if keeps_texts {
                let inner = rest[1..size].trim_end_matches('\'');
                parts.push(Part::Text(inner.to_string()));
            }
            size
        } else if letter == '[' && language == Language::Sqlite {
            let size = rest.find(']').map_or(rest.len(), |end| end + 1);
            let name = rest[1..size].trim_end_matches(']');
            parts.push(Part::Quoted(name.to_lowercase()));
            size
        } else if letter == '`' || letter == '"' {
            let size = quoted_size(rest, letter, false);
            let doubled = letter.to_string().repeat(2);
            let inner = &rest[1..size];
            let name = inner
                .strip_suffix(letter)
                .unwrap_or(inner)
                .replace(&doubled, &letter.to_string());
            parts.push(Part::Quoted(match language {
                Language::MySql | Language::Sqlite => name.to_lowercase(),
                Language::Postgres => name,
            }));
            size
        } else if is_of_word(letter) {
            let size = rest
                .find(|letter| !is_of_word(letter))
                .unwrap_or(rest.len());
            parts.push(Part::Word(rest[..size].to_lowercase()));
            size
        } else {
            if !letter.is_whitespace() {
                parts.push(Part::Sign(letter));
            }
            letter.len_utf8()
        };
        rest = &rest[size..];
    }
    parts
}

fn is_comment(rest: &str, language: Language) -> bool {
    rest.starts_with("--") || (language == Language::MySql && rest.starts_with('#'))
}

/// The size of a text or a name in quotes at the start of rest (a quote in it is written twice, or after a backslash)
pub(crate) fn quoted_size(rest: &str, quote: char, has_escapes: bool) -> usize {
    let mut letters = rest.char_indices().skip(1).peekable();
    while let Some((place, letter)) = letters.next() {
        if has_escapes && letter == '\\' {
            letters.next();
        } else if letter == quote && letters.next_if(|(_, next)| *next == quote).is_none() {
            return place + quote.len_utf8();
        }
    }
    rest.len()
}

fn is_of_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || letter == '$'
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENTS: &str = "clients";

    /// What a trigger of clients says of the table when it loses this
    fn used(statement: &str, language: Language, table: &str, lost: Lost<'_>) -> Option<Use> {
        let tables = [("shop".to_string(), table.to_string())];
        let target = Target {
            tables: &tables,
            near: &["shop"],
            lost,
            is_own: table == CLIENTS,
            row_tables: &["added".to_string()],
            column_place: Some(3),
            language,
        };
        target.use_in(&parts_of(statement, language))
    }

    /// column None: the table gets another name
    fn is_named(statement: &str, language: Language, table: &str, column: Option<&str>) -> bool {
        used(
            statement,
            language,
            table,
            column.map_or(Lost::Table, Lost::Column),
        )
        .is_some()
    }

    #[test]
    fn a_trigger_names_the_column_of_its_own_table_or_of_the_one_it_writes() {
        let trigger = "BEGIN -- price of the clients\n INSERT INTO `Log` (customer, `note`) \
                       VALUES (NEW . `Name`, 'the it''s price \\' code'); SET NEW.size = old.renew_size; END";
        for (table, column, is_read) in [
            ("clients", "name", true),
            ("clients", "size", true),
            ("clients", "renew", false),
            ("clients", "customer", false),
            ("clients", "price", false),
            ("log", "note", true),
            ("log", "customer", true),
            ("log", "name", false),
            ("log", "code", false),
            ("other", "note", false),
        ] {
            let found = is_named(trigger, Language::MySql, table, Some(column));
            assert_eq!(found, is_read, "{table}.{column}");
        }
        assert!(is_named(trigger, Language::MySql, "log", None));
        assert!(!is_named(trigger, Language::MySql, "other", None));

        // With no list of the columns each one has its value, also the one that is not named
        for (insert, is_whole) in [
            ("INSERT INTO log VALUES (NEW.id)", true),
            ("insert into shop.log (SELECT id FROM other)", true),
            ("INSERT INTO log (id) VALUES (NEW.id)", false),
            ("INSERT INTO log SET id = NEW.id", false),
            ("INSERT INTO there.log VALUES (NEW.id)", false),
            ("INSERT INTO log (SELECT 'it''s', NEW.id)", true),
            ("UPDATE log SET id = NEW.id", false),
        ] {
            let found = is_named(insert, Language::MySql, "log", Some("note"));
            assert_eq!(found, is_whole, "{insert}");
        }
    }

    #[test]
    fn a_function_of_postgresql_is_read_with_its_statements_in_texts() {
        let plain =
            "BEGIN INSERT INTO shop.log (\"Note\", NAME) VALUES ('size', NEW.id); RETURN NEW; END";
        let by_text = "BEGIN EXECUTE 'INSERT INTO log (name) VALUES ($1)' USING NEW.id; END";
        for (source, column, is_read) in [
            (plain, "Note", true),
            (plain, "note", false),
            (plain, "name", true),
            (plain, "size", false),
            (by_text, "name", true),
        ] {
            let found = is_named(source, Language::Postgres, "log", Some(column));
            assert_eq!(found, is_read, "{column} in {source}");
        }
    }

    #[test]
    fn a_column_belongs_to_the_table_before_its_point() {
        const MYSQL: Language = Language::MySql;
        for (statement, column, is_read) in [
            (
                "INSERT INTO journal (sale, note) SELECT NEW.id, c.name FROM buyers c",
                "name",
                false,
            ),
            (
                "INSERT INTO journal (sale, note) SELECT NEW.id, c.name FROM buyers AS c",
                "name",
                false,
            ),
            (
                "INSERT INTO journal (sale) SELECT c.name FROM items i, shop.buyers c",
                "name",
                false,
            ),
            (
                "INSERT INTO journal (sale) SELECT buyers.name FROM items JOIN buyers",
                "name",
                false,
            ),
            (
                "UPDATE buyers b JOIN journal j ON j.sale = b.id SET b.seen = j.name",
                "name",
                true,
            ),
            ("UPDATE journal, buyers SET journal.name = 1", "name", true),
            (
                "UPDATE shop.journal SET shop.journal.name = 1",
                "name",
                true,
            ),
            (
                "SET @x = (SELECT j.name FROM journal j LIMIT 1)",
                "name",
                true,
            ),
            // The same letter for two tables; a query in parentheses: it may be of ours
            (
                "UPDATE journal c SET c.sale = 1; SET @x = (SELECT c.name FROM buyers c)",
                "name",
                true,
            ),
            (
                "SET @x = (SELECT x.name FROM (SELECT name FROM journal) x)",
                "name",
                true,
            ),
            // (a name given in the statement)
            (
                "INSERT INTO journal (sale) SELECT c.title AS name FROM buyers c",
                "name",
                false,
            ),
            // (a name in quotes is no word of the language)
            ("UPDATE journal `set` SET `set`.name = 1", "name", true),
        ] {
            let found = is_named(statement, MYSQL, "journal", Some(column));
            assert_eq!(found, is_read, "{column} in {statement}");
        }
        // A record of PostgreSQL may hold a row of the table
        let record = "SELECT * INTO r FROM journal; INSERT INTO other (a) VALUES (r.name)";
        assert!(is_named(
            record,
            Language::Postgres,
            "journal",
            Some("name")
        ));
        let of_other = "SELECT * INTO r FROM buyers; INSERT INTO other (a) VALUES (r.name)";
        assert!(!is_named(
            of_other,
            Language::Postgres,
            "journal",
            Some("name")
        ));
    }

    #[test]
    fn a_statement_that_takes_whole_rows_is_found() {
        use Language::{MySql, Postgres};
        // (the statement, its language, the table, is a drop found, is a new column found)
        for (statement, language, table, drop, more) in [
            ("INSERT log VALUES (NEW.id)", MySql, "log", true, true),
            ("INSERT LOW_PRIORITY IGNORE log VALUES (NEW.id)", MySql, "log", true, true),
            ("REPLACE log SELECT NEW.id", MySql, "log", true, true),
            ("REPLACE INTO `log` PARTITION (p0, p1) VALUES (NEW.id)", MySql, "log", true, true),
            ("INSERT INTO log (value, at) VALUES (NEW.id, 1)", MySql, "log", false, false),
            ("INSERT INTO log (`values`) VALUES (NEW.id)", MySql, "log", false, false),
            ("INSERT INTO log () VALUES ()", MySql, "log", false, false),
            ("INSERT INTO log VALUES (1, 2, 3)", Postgres, "log", true, false),("INSERT INTO log VALUES (1, coalesce(NEW.a, 2))", Postgres, "log", false, false),("INSERT INTO log VALUES (1, NEW.*)", Postgres, "log", true, false),
            ("INSERT INTO log AS l VALUES (1, (2), f(3, 4))", Postgres, "log", true, false),
            ("INSERT INTO log OVERRIDING SYSTEM VALUE VALUES (1, 2, 3)", Postgres, "log", true, false),
            ("INSERT INTO log (values, at) VALUES (1, 2)", Postgres, "log", false, false),
            ("INSERT INTO log DEFAULT VALUES", Postgres, "log", false, false),
            ("MERGE INTO log USING buyers b ON b.id = log.id WHEN NOT MATCHED THEN INSERT VALUES (1)", Postgres, "log", true, false),
            // The rows of the table, whole
            ("INSERT INTO kept SELECT * FROM log WHERE id = NEW.id", MySql, "log", true, true),
            ("INSERT INTO kept SELECT 1, l.* FROM log l", MySql, "log", true, true),
            ("INSERT INTO kept SELECT 1, b.* FROM log l, buyers b", MySql, "log", false, false),
            ("INSERT INTO kept SELECT * FROM buyers WHERE id IN (SELECT id FROM log)", MySql, "log", false, false),
            ("INSERT INTO kept SELECT * FROM (SELECT * FROM log) x", MySql, "log", true, true),
            ("INSERT INTO kept SELECT * FROM (buyers b JOIN log l ON l.id = b.id)", MySql, "log", true, true),
            ("INSERT INTO kept TABLE log", MySql, "log", true, true),
            ("SELECT * INTO @a, @b FROM log", MySql, "log", true, true),
            ("IF EXISTS (SELECT * FROM log) THEN SET NEW.id = 1; END IF", MySql, "log", false, false),
            ("SET NEW.id = (SELECT COUNT(*) * 2 FROM log)", MySql, "log", false, false),
            ("INSERT INTO `order` SELECT * FROM `group`", MySql, "group", true, true),
            ("INSERT INTO kept SELECT NEW.*", Postgres, CLIENTS, true, true),
            ("INSERT INTO kept VALUES ((OLD).*, now())", Postgres, CLIENTS, true, true),
            ("INSERT INTO kept SELECT NEW.*", Postgres, "log", false, false),
            ("INSERT INTO kept (body) VALUES (to_jsonb(NEW.*))", Postgres, CLIENTS, false, false),
            ("INSERT INTO kept (body) SELECT md5(l.*::text) FROM log l", Postgres, "log", false, false),
            ("INSERT INTO kept VALUES (f(1), NEW.*)", Postgres, CLIENTS, true, true),
            ("INSERT INTO kept SELECT * FROM f(array(SELECT l.* FROM log l))", Postgres, "log", true, true),
            ("INSERT INTO kept SELECT DISTINCT ON (item) * FROM log ORDER BY item", Postgres, "log", true, true),
            ("INSERT INTO kept SELECT SQL_NO_CACHE * FROM log", MySql, "log", true, true),
            ("INSERT INTO kept (a) SELECT (size) * 2 FROM log", MySql, "log", false, false),
            ("CREATE TEMP TABLE IF NOT EXISTS log ON COMMIT DROP AS SELECT 1; INSERT INTO kept SELECT * FROM log", Postgres, "log", false, false),
            ("EXECUTE 'INSERT INTO kept SELECT ($1).*' USING NEW", Postgres, CLIENTS, true, true),
            ("INSERT INTO kept SELECT * FROM added", Postgres, CLIENTS, true, true),
            ("INSERT INTO kept SELECT a.* FROM added a", Postgres, CLIENTS, true, true),
            ("INSERT INTO kept (a) SELECT a.id FROM added a", Postgres, CLIENTS, false, false),
            ("WITH gone AS (DELETE FROM log RETURNING *) INSERT INTO kept SELECT * FROM gone", Postgres, "log", true, true),
            ("SELECT * INTO a, b FROM log", Postgres, "log", true, false),
            ("SELECT * INTO STRICT a, b FROM log", Postgres, "log", true, false),
            ("SELECT * INTO r FROM log", Postgres, "log", false, false),
            ("PERFORM * FROM log; INSERT INTO kept VALUES (1)", Postgres, "log", false, false),
            ("FOR r IN SELECT * FROM log LOOP INSERT INTO kept VALUES (r.id); END LOOP", Postgres, "log", false, false),
            ("FOR a, b IN SELECT * FROM log LOOP NULL; END LOOP", Postgres, "log", true, false),
            ("TRUNCATE TABLE log; INSERT INTO kept VALUES (1)", Postgres, "log", false, false),
        ] {
            let dropped = used(statement, language, table, Lost::Column("note"));
            let added = used(statement, language, table, Lost::Count);
            let whole = |is_found: bool| is_found.then_some(Use::WholeRows);
            assert_eq!((dropped, added), (whole(drop), whole(more)), "{table}: {statement}");
        }
    }

    /// A word of the language is no column, and the column with its name beside it is one
    #[test]
    fn a_function_or_a_unit_is_not_a_column_with_its_name() {
        for (statement, column, is_column) in [
            ("UPDATE log SET note = date('now')", "date", false),
            ("UPDATE log SET note = date(date)", "date", true),
            ("UPDATE log SET note = date(NEW.date)", "date", false),
            ("UPDATE log SET note = now() + INTERVAL 1 DAY", "day", false),
            (
                "UPDATE log SET note = now() + INTERVAL '1' DAY",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = now() + INTERVAL (a + 1) DAY",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = now() + INTERVAL day DAY",
                "day",
                true,
            ),
            (
                "UPDATE log SET note = now() + INTERVAL 1 DAY, day = 2",
                "day",
                true,
            ),
            (
                "UPDATE log SET note = now() + INTERVAL a + 1 DAY",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = now() + INTERVAL 1 DAY LIKE day",
                "day",
                true,
            ),
            (
                "UPDATE log SET note = (now() + INTERVAL 1 DAY) LIKE day",
                "day",
                true,
            ),
            (
                "UPDATE log SET note = INTERVAL 1 DAY + a WHERE day > 2",
                "day",
                true,
            ),
            (
                "UPDATE log SET note = TIMESTAMPDIFF(DAY, a, b)",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = TIMESTAMPDIFF(DAY, day, b)",
                "day",
                true,
            ),
            ("UPDATE log SET note = EXTRACT(YEAR FROM a)", "year", false),
            ("UPDATE log SET note = COALESCE(year, a)", "year", true),
            ("INSERT INTO log (day, note) VALUES (1, 2)", "day", true),
            (
                "UPDATE log SET note = a + INTERVAL hour * 2 DAY",
                "hour",
                true,
            ),
            (
                "UPDATE log SET note = a + INTERVAL hour * 2 DAY",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = a + INTERVAL (2) * hour DAY",
                "hour",
                true,
            ),
            (
                "UPDATE log SET note = INTERVAL '1' DAY + (a - INTERVAL 2 HOUR)",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = a + INTERVAL '1' DAY WHERE hour = 1",
                "hour",
                true,
            ),
            ("UPDATE log SET note = EXTRACT(DAY FROM hour)", "hour", true),
            ("UPDATE log SET note = TRIM('0' FROM hour)", "hour", true),
            (
                "UPDATE log SET note = a + INTERVAL hour HOUR_MINUTE",
                "hour",
                true,
            ),
            (
                "UPDATE log SET note = a + INTERVAL day * 2 DAY_HOUR",
                "day",
                true,
            ),
        ] {
            let found = is_named(statement, Language::MySql, "log", Some(column));
            assert_eq!(found, is_column, "{statement}");
        }
        for (statement, column, is_column) in [
            (
                "UPDATE log SET note = a + INTERVAL '1 hour' * hour",
                "hour",
                true,
            ),
            (
                "UPDATE log SET note = a + INTERVAL '3 hours' WHERE day = b",
                "day",
                true,
            ),
            (
                "UPDATE log SET note = a + INTERVAL '1' DAY * 2",
                "day",
                false,
            ),
            (
                "UPDATE log SET note = a + INTERVAL '1 5' DAY TO HOUR",
                "hour",
                false,
            ),
            (
                "UPDATE log SET note = to_json(a) || INTERVAL '1' DAY",
                "day",
                false,
            ),
            (
                "EXECUTE 'UPDATE log SET note = a + INTERVAL ''1 5'' DAY'",
                "day",
                false,
            ),
            (
                "EXECUTE 'UPDATE log SET note = a + INTERVAL ''1'' * day'",
                "day",
                true,
            ),
            (
                "EXECUTE format('INSERT INTO kept (note) SELECT note FROM log')",
                "note",
                true,
            ),
            (
                "UPDATE log SET note = a WHERE a IS DISTINCT FROM day",
                "day",
                true,
            ),
        ] {
            let found = is_named(statement, Language::Postgres, "log", Some(column));
            assert_eq!(found, is_column, "{statement}");
        }
        // The shift of the own row, which begins so many hours after midnight
        for (statement, language) in [
            (
                "INSERT INTO kept (at) VALUES (DATE_ADD(NEW.work_date, INTERVAL NEW.hour HOUR))",
                Language::MySql,
            ),
            (
                "INSERT INTO kept (at) VALUES (NEW.work_date + INTERVAL '1 hour' * NEW.hour)",
                Language::Postgres,
            ),
        ] {
            let found = is_named(statement, language, CLIENTS, Some("hour"));
            assert!(found, "{statement}");
        }
    }

    /// What an old MariaDB keeps of a trigger (uses.rs): an INSERT that names no column does not read the table
    #[test]
    fn every_column_read_by_a_star_is_found() {
        for (statement, is_read) in [
            ("INSERT INTO kept SELECT * FROM log", true),
            ("INSERT INTO kept SELECT l.* FROM buyers b JOIN log l", true),
            ("SELECT * INTO a, b FROM log", true),
            (
                "INSERT INTO kept SELECT b.* FROM buyers b JOIN log l",
                false,
            ),
            ("INSERT INTO kept (note) SELECT note FROM log", false),
            ("INSERT INTO log VALUES (NEW.id, NEW.note)", false),
            ("INSERT INTO log SELECT * FROM buyers", false),
            ("SET @count = (SELECT COUNT(*) FROM log)", false),
        ] {
            let tables = [("shop".to_string(), "log".to_string())];
            let target = Target {
                tables: &tables,
                near: &["shop"],
                lost: Lost::Name("note"),
                is_own: false,
                row_tables: &[],
                column_place: None,
                language: Language::MySql,
            };
            let parts = parts_of(statement, Language::MySql);
            assert_eq!(target.reads_every_column(&parts), is_read, "{statement}");
        }
    }

    #[test]
    fn a_dropped_table_is_found_where_it_is_named() {
        use Language::{MySql, Postgres};
        for (statement, language, is_found) in [
            ("INSERT INTO log (id) VALUES (NEW.id)", MySql, true),
            ("INSERT INTO shop.log VALUES (NEW.id)", MySql, true),
            ("INSERT IGNORE log VALUES (NEW.id)", MySql, true),
            ("UPDATE buyers b, log SET b.seen = 1", MySql, true),
            ("DELETE b FROM buyers b JOIN shop.log l", MySql, true),
            ("CREATE TEMPORARY TABLE a LIKE log", MySql, true),
            ("INSERT INTO there.log VALUES (NEW.id)", MySql, false),
            ("UPDATE buyers SET seen = NEW.log", MySql, false),
            (
                "UPDATE buyers SET note = 'in the log' -- and the log",
                MySql,
                false,
            ),
            // A column, an alias or a variable of that name
            (
                "INSERT INTO kept (id, log) VALUES (NEW.id, NEW.log)",
                MySql,
                false,
            ),
            ("UPDATE buyers SET log = 1 WHERE log LIKE 'a'", MySql, false),
            ("SELECT log.id INTO log FROM buyers log", MySql, false),
            ("DELETE FROM buyers USING log", Postgres, true),
            ("TRUNCATE log", Postgres, true),
            ("DECLARE one log%ROWTYPE; BEGIN END", Postgres, true),
            ("DECLARE one log.size%TYPE; BEGIN END", Postgres, true),
            ("DECLARE one shop.log; BEGIN END", Postgres, true),
            (
                "DECLARE log text; BEGIN SELECT 1 INTO log; END",
                Postgres,
                false,
            ),
            ("BEGIN one := NULL::log; END", Postgres, true),
            (
                "BEGIN EXECUTE format('INSERT INTO %I VALUES (1)', 'log'); END",
                Postgres,
                true,
            ),
            (
                "BEGIN EXECUTE 'INSERT INTO kept VALUES ($1)' USING log; END",
                Postgres,
                false,
            ),
            (
                "CREATE TEMP TABLE log AS SELECT 1; INSERT INTO kept SELECT * FROM log",
                Postgres,
                false,
            ),
            (
                "CREATE TEMP TABLE log AS SELECT 1; INSERT INTO shop.log VALUES (1)",
                Postgres,
                true,
            ),
        ] {
            let found = used(statement, language, "log", Lost::Dropped);
            assert_eq!(found.is_some(), is_found, "{statement}");
        }
    }
}
