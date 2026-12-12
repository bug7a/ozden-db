// Bismillah
//
// written.rs - Ozden DB v0.4
// THE ONE GATE OF A WRITTEN VALUE: a column keeps a text as it is, or the text is refused before it reaches the server.
// WHY: in a strict mode too a server takes many texts as another value with no error: 12.345 in a DECIMAL(8,2) is
// 12.35, "11.12.2026" in a date of PostgreSQL is 12 November, "10:11:12" in a DATE of MySQL is 2010-11-12, a zone or a
// time is left out, "2" in an ENUM is its second value. A Save, a row of a CSV file and a default of the three kinds of
// database all come through here (check_editable of grid.rs, check_record, check_default): a new way of writing does
// too, and a new type gets its Rule. What a type can not take at all ("abc" in an INT) stays the error of the server.
// A FLOAT and a DOUBLE keep the nearest number they have: that is what they are. core/tests/round_trip/ tries every
// type with every text.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::import::{hex_bytes, CsvRecord};
use crate::json_text::repeated_key_reason;
use crate::mysql::enum_values;
use crate::mysql_type::{changed_json, has_digits_of_double};
use crate::sqlite::{is_any, is_number_column, ENDLESS, MINUS_ENDLESS};
use crate::{ColumnDefault, ColumnDefinition, ColumnInfo, DbResult};

/// The letters of a value an error shows
const SHOWN_LETTERS: usize = 40;
/// The digits of a second every time of PostgreSQL keeps at most
const POSTGRES_SECOND_DIGITS: i64 = 6;
/// The digits after the dot a numeric of PostgreSQL with no size keeps
const POSTGRES_NUMERIC_DIGITS: i64 = 16_383;
/// The bytes of a name of PostgreSQL: a longer one is cut
const POSTGRES_NAME_BYTES: usize = 63;
/// The places of the years PostgreSQL knows (4713 BC to 5874897)
const POSTGRES_YEAR_PLACES: usize = 7;
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const DAY_FORM: &str =
    "write a date as YYYY-MM-DD, Ex: 2026-12-31 (the server may read another form as another day)";
const TIME_FORM: &str = "write a time as HH:MM:SS, Ex: 14:30:00";

/// The kind of database that keeps the value
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Keeper {
    MySql { is_mariadb: bool },
    Postgres,
    Sqlite,
}

/// What a type keeps of a text
#[derive(Clone, Debug, PartialEq)]
enum Rule {
    /// A number with this many digits after the dot (a whole one: 0; numeric(2,-3) of PostgreSQL: -3)
    Number {
        digits: i64,
    },
    /// The nearest FLOAT or DOUBLE; FLOAT(7,3) of MySQL has 7 digits, 3 of them after the dot
    Float {
        is_single: bool,
        size: Option<(i64, i64)>,
    },
    Oid,
    Year,
    Date,
    DateTime {
        digits: i64,
        zone: Zone,
    },
    Time {
        digits: i64,
        zone: Zone,
    },
    Interval {
        digits: i64,
    },
    Money,
    /// "char" of PostgreSQL: one byte
    Letter,
    /// A text cut with no error when it is longer
    Name,
    /// A text whose spaces past this many letters are cut with no error
    Letters(usize),
    /// The same of a TINYTEXT and a TEXT, in bytes
    TextBytes(usize),
    /// An ENUM and a SET of MySQL
    Choice(Vec<String>),
    Set(Vec<String>),
    /// BINARY(n): a shorter value is filled up with zeros
    PaddedBytes(usize),
    Bits,
    MySqlJson,
    Jsonb,
    /// The values in an array or a range of PostgreSQL
    Each(Box<Rule>),
    /// A number of SQLite: 64 bits, or the DOUBLE that has the same digits
    SqliteNumber,
}

/// Does a time keep a zone (a text with none is the time of the session)
// WHY Lost for a TIMESTAMP of MySQL: the server turns "+05:30" into the time of the session, another text than the one
// written, and MariaDB leaves it out
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Lost,
    Kept,
}

/// A column and what it keeps
#[derive(Clone, Debug)]
pub(crate) struct ColumnRule {
    name: String,
    type_name: String,
    keeper: Keeper,
    rule: Rule,
}

impl ColumnRule {
    /// None: the column keeps every text as it is, or the server refuses it
    pub(crate) fn of(column: &ColumnInfo, keeper: Keeper) -> Option<Self> {
        let type_name = column.base_type.as_ref().unwrap_or(&column.type_name);
        Self::of_type(&column.name, type_name, keeper)
    }

    pub(crate) fn of_type(name: &str, type_name: &str, keeper: Keeper) -> Option<Self> {
        Some(Self {
            name: name.to_string(),
            type_name: type_name.trim().to_string(),
            keeper,
            rule: rule_of(type_name, keeper)?,
        })
    }

    /// Err: why the column would keep another value than the text
    pub(crate) fn check(&self, text: &str) -> DbResult<()> {
        match self.changed(&self.rule, text) {
            None => Ok(()),
            Some(reason) => Err(self.not_kept(&shown(text), &reason)),
        }
    }

    /// The same for the bytes of a file
    pub(crate) fn check_bytes(&self, bytes: &[u8]) -> DbResult<()> {
        match self.changed_bytes(bytes) {
            None => Ok(()),
            Some(reason) => Err(self.not_kept(&format!("{} bytes", bytes.len()), &reason)),
        }
    }

    fn not_kept(&self, what: &str, reason: &str) -> String {
        format!(
            "\"{}\" would not keep {what} as it is: {reason}.",
            self.name
        )
    }

    /// Why a type of the rule would keep another value than the text; None: it keeps it, or the server refuses it
    fn changed(&self, rule: &Rule, text: &str) -> Option<String> {
        let plain = text.trim_matches(|letter: char| letter.is_ascii_whitespace());
        let is_mysql = matches!(self.keeper, Keeper::MySql { .. });
        match rule {
            Rule::Number { digits } => self.changed_number(plain, *digits),
            Rule::Float { is_single, size } => self.changed_float(plain, *is_single, *size),
            Rule::Oid => changed_oid(plain).or_else(|| self.changed_spelling(plain)),
            Rule::Year => {
                let is_year = plain.len() == 4 && is_digits(plain);
                (!is_year).then(|| "write a year with its 4 digits, Ex: 2026".to_string())
            }
            Rule::Date => self.changed_day(plain, is_mysql),
            Rule::DateTime { digits, zone } => self.changed_moment(plain, *digits, *zone, is_mysql),
            Rule::Time { digits, zone } => {
                if is_mysql {
                    return self.changed_clock(plain.strip_prefix('-').unwrap_or(plain), *digits);
                }
                self.changed_zoned_clock(plain, *digits, *zone)
            }
            Rule::Interval { digits } => self.changed_interval(plain, *digits),
            Rule::Money => changed_money(plain),
            Rule::Letter => (text.len() > 1).then(|| "a \"char\" keeps one letter".to_string()),
            Rule::Name => (text.len() > POSTGRES_NAME_BYTES)
                .then(|| format!("a name keeps {POSTGRES_NAME_BYTES} bytes")),
            Rule::Letters(most) => {
                let is_cut = text.chars().count() > *most
                    && text.trim_end_matches(' ').chars().count() <= *most;
                is_cut.then(|| {
                    format!(
                        "{} keeps {most} letters, the spaces at its end are cut",
                        self.type_name
                    )
                })
            }
            Rule::TextBytes(most) => (text.len() > *most && text.ends_with(' ')).then(|| {
                format!(
                    "{} keeps {most} bytes, the spaces at its end are cut",
                    self.type_name
                )
            }),
            Rule::Choice(values) => (!values.iter().any(|value| value == text)).then(|| {
                format!(
                    "it is none of its values ({}), letter by letter",
                    values.join(", ")
                )
            }),
            Rule::Set(values) => changed_set(text, values),
            Rule::Bits => hex_bytes(text)
                .is_none()
                .then(|| "write the bits as 0x and their hex, Ex: 0x05".to_string()),
            Rule::PaddedBytes(_) => {
                let bytes = hex_bytes(text).unwrap_or_else(|| text.as_bytes().to_vec());
                self.changed_bytes(&bytes)
            }
            Rule::MySqlJson => changed_json(text),
            Rule::Jsonb => repeated_key_reason(text, "a jsonb"),
            Rule::Each(rule) => values_in(text)
                .iter()
                .find_map(|value| self.changed(rule, value)),
            Rule::SqliteNumber => changed_sqlite_number(plain),
        }
    }

    fn changed_bytes(&self, bytes: &[u8]) -> Option<String> {
        let Rule::PaddedBytes(size) = self.rule else {
            return None;
        };
        (bytes.len() < size).then(|| {
            format!(
                "{} keeps {size} bytes and fills up the rest with zeros",
                self.type_name
            )
        })
    }

    fn changed_number(&self, text: &str, digits: i64) -> Option<String> {
        let Some(needed) = digits_after_dot(text) else {
            return self.changed_spelling(text);
        };
        if needed <= digits {
            return None;
        }
        Some(match digits {
            0 => format!("{} keeps whole numbers", self.type_name),
            ..=-1 => format!(
                "{} keeps multiples of 1{}",
                self.type_name,
                "0".repeat(digits.unsigned_abs() as usize)
            ),
            _ => format!("{} keeps {digits} digits after the dot", self.type_name),
        })
    }

    /// A number PostgreSQL reads that is not written in plain digits: 0x41 is 65, 1_000 is 1000
    fn changed_spelling(&self, text: &str) -> Option<String> {
        let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
        let has_base = ["0x", "0X", "0b", "0B", "0o", "0O"]
            .iter()
            .any(|start| unsigned.starts_with(start));
        let is_other = self.keeper == Keeper::Postgres && (has_base || unsigned.contains('_'));
        is_other.then(|| "write a number with its digits only, Ex: 1000".to_string())
    }

    fn changed_float(
        &self,
        text: &str,
        is_single: bool,
        size: Option<(i64, i64)>,
    ) -> Option<String> {
        if digits_after_dot(text).is_none() {
            return self.changed_spelling(text);
        }
        if let Some((all, after_dot)) = size {
            if let Some(reason) = self.changed_number(text, after_dot) {
                return Some(reason);
            }
            // WHY: MariaDB writes 9999.999 for a default that is bigger, with no error
            let whole = (all - after_dot).max(0);
            let is_too_big = |number: f64| number.abs() >= 10f64.powf(whole as f64);
            if text.parse().is_ok_and(is_too_big) {
                return Some(format!(
                    "{} keeps {whole} digits before the dot",
                    self.type_name
                ));
            }
        }
        let (is_endless, is_zero) = if is_single {
            let kept: f32 = text.parse().ok()?;
            (kept.is_infinite(), kept == 0.0)
        } else {
            let kept: f64 = text.parse().ok()?;
            (kept.is_infinite(), kept == 0.0)
        };
        if self.keeper == Keeper::Sqlite && is_endless_of_sqlite(text) {
            return None;
        }
        if is_endless {
            return Some(format!("{} has no number as big as it", self.type_name));
        }
        let is_lost = is_zero && !is_zero_text(text);
        is_lost.then(|| format!("{} has no number as small as it", self.type_name))
    }

    fn changed_day(&self, text: &str, is_mysql: bool) -> Option<String> {
        if !is_mysql && is_endless(text) {
            return None;
        }
        let text = if is_mysql { text } else { without_era(text) };
        let Some(rest) = after_day(text, is_mysql) else {
            return Some(DAY_FORM.to_string());
        };
        if rest.is_empty() {
            return None;
        }
        let clock = rest.strip_prefix([' ', 'T']).and_then(read_clock);
        match clock {
            Some(clock) if clock.is_day_start() => None,
            _ => Some(format!("{} keeps only the day", self.type_name)),
        }
    }

    fn changed_moment(
        &self,
        text: &str,
        digits: i64,
        zone: Zone,
        is_mysql: bool,
    ) -> Option<String> {
        if !is_mysql && is_endless(text) {
            return None;
        }
        if is_mysql && is_digits(text.split('.').next().unwrap_or_default()) {
            return self.changed_digits(text, digits);
        }
        let text = if is_mysql { text } else { without_era(text) };
        let Some(rest) = after_day(text, is_mysql) else {
            return Some(DAY_FORM.to_string());
        };
        if rest.is_empty() {
            return None;
        }
        let Some(clock) = rest.strip_prefix([' ', 'T']) else {
            return Some(DAY_FORM.to_string());
        };
        self.changed_zoned_clock(clock, digits, zone)
    }

    /// "20261231143000.5": a date and a time of MySQL in digits only
    fn changed_digits(&self, text: &str, digits: i64) -> Option<String> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        if !matches!(whole.len(), 8 | 14) || !is_digits_or_empty(fraction) {
            return Some(DAY_FORM.to_string());
        }
        self.changed_second(fraction, digits)
    }

    fn changed_zoned_clock(&self, text: &str, digits: i64, zone: Zone) -> Option<String> {
        let (clock, written) = split_zone(text);
        if let Some(reason) = self.changed_clock(clock, digits) {
            return Some(reason);
        }
        let is_lost = zone == Zone::Lost && written.is_some();
        is_lost.then(|| format!("{} keeps no time zone", self.type_name))
    }

    fn changed_clock(&self, text: &str, digits: i64) -> Option<String> {
        match read_clock(text) {
            None => Some(TIME_FORM.to_string()),
            Some(clock) => self.changed_second(clock.fraction, digits),
        }
    }

    /// fraction: the digits after the dot of the seconds
    fn changed_second(&self, fraction: &str, digits: i64) -> Option<String> {
        let needed = fraction.trim_end_matches('0').len() as i64;
        if needed <= digits {
            return None;
        }
        Some(match digits {
            0 => format!("{} keeps whole seconds", self.type_name),
            _ => format!("{} keeps {digits} digits of a second", self.type_name),
        })
    }

    fn changed_interval(&self, text: &str, digits: i64) -> Option<String> {
        // WHY: "interval hour" leaves out the minutes with no error
        let has_fields = ["year", "month", "day", "hour", "minute"]
            .iter()
            .any(|field| self.type_name.to_lowercase().contains(field));
        if has_fields {
            return Some(format!(
                "{} may leave out a part of it: write it in the SQL tab",
                self.type_name
            ));
        }
        text.split('.').skip(1).find_map(|part| {
            let end = part
                .find(|letter: char| !letter.is_ascii_digit())
                .unwrap_or(part.len());
            self.changed_second(&part[..end], digits)
        })
    }
}

/// What a column of the type keeps of a text (None: every text as it is, or the server refuses it)
fn rule_of(type_name: &str, keeper: Keeper) -> Option<Rule> {
    match keeper {
        Keeper::MySql { is_mariadb } => mysql_rule(type_name, is_mariadb),
        Keeper::Postgres => postgres_rule(type_name),
        Keeper::Sqlite => sqlite_rule(type_name),
    }
}

/// The first word of a type in small letters, the numbers in its brackets and the words after its name
fn parts_of(type_name: &str) -> (String, Vec<i64>, String) {
    let lower = type_name.trim().to_lowercase();
    let end = lower.find(['(', ' ']).unwrap_or(lower.len());
    let numbers = match (lower.find('('), lower.find(')')) {
        (Some(open), Some(close)) if open < close => lower[open + 1..close]
            .split(',')
            .filter_map(|number| number.trim().parse().ok())
            .collect(),
        _ => Vec::new(),
    };
    (lower[..end].to_string(), numbers, lower[end..].to_string())
}

fn mysql_rule(type_name: &str, is_mariadb: bool) -> Option<Rule> {
    let (base, numbers, _) = parts_of(type_name);
    let first = numbers.first().copied();
    let seconds = first.unwrap_or(0);
    Some(match base.as_str() {
        "tinyint" | "smallint" | "mediumint" | "int" | "integer" | "bigint" => {
            Rule::Number { digits: 0 }
        }
        // WHY 0: a DECIMAL with no size is a DECIMAL(10,0)
        "decimal" | "numeric" | "dec" | "fixed" => Rule::Number {
            digits: numbers.get(1).copied().unwrap_or(0),
        },
        "float" | "double" | "real" => Rule::Float {
            // FLOAT(25) to FLOAT(53) is a DOUBLE
            is_single: base == "float" && !(numbers.len() == 1 && seconds > 24),
            size: numbers.first().copied().zip(numbers.get(1).copied()),
        },
        "year" => Rule::Year,
        "date" => Rule::Date,
        "datetime" | "timestamp" => Rule::DateTime {
            digits: seconds,
            zone: Zone::Lost,
        },
        "time" => Rule::Time {
            digits: seconds,
            zone: Zone::Lost,
        },
        "varchar" => Rule::Letters(usize::try_from(first?).ok()?),
        "tinytext" => Rule::TextBytes(255),
        "text" => Rule::TextBytes(65_535),
        "enum" => Rule::Choice(enum_values(type_name)),
        "set" => Rule::Set(enum_values(type_name)),
        "bit" => Rule::Bits,
        "binary" => Rule::PaddedBytes(usize::try_from(first.unwrap_or(1)).ok()?),
        "json" if !is_mariadb => Rule::MySqlJson,
        _ => return None,
    })
}

fn postgres_rule(type_name: &str) -> Option<Rule> {
    let trimmed = type_name.trim();
    if let Some(item) = trimmed.strip_suffix("[]") {
        return Some(Rule::Each(Box::new(postgres_rule(item)?)));
    }
    let (base, numbers, words) = parts_of(trimmed);
    let first = numbers.first().copied();
    let digits = first.unwrap_or(POSTGRES_SECOND_DIGITS);
    let zone = if words.contains("with time zone") || base.ends_with("tz") {
        Zone::Kept
    } else {
        Zone::Lost
    };
    let range_of = |item: &str| Some(Rule::Each(Box::new(postgres_rule(item)?)));
    Some(match base.as_str() {
        "smallint" | "integer" | "bigint" | "int" | "int2" | "int4" | "int8" => {
            Rule::Number { digits: 0 }
        }
        "numeric" | "decimal" => Rule::Number {
            digits: match numbers[..] {
                [_, scale] => scale,
                [_] => 0,
                _ => POSTGRES_NUMERIC_DIGITS,
            },
        },
        "real" | "float4" => Rule::Float {
            is_single: true,
            size: None,
        },
        "double" | "float8" | "float" => Rule::Float {
            is_single: first.is_some_and(|bits| bits <= 24),
            size: None,
        },
        "oid" => Rule::Oid,
        "date" => Rule::Date,
        "timestamp" | "timestamptz" => Rule::DateTime { digits, zone },
        "time" | "timetz" => Rule::Time { digits, zone },
        "interval" => Rule::Interval { digits },
        "money" => Rule::Money,
        "\"char\"" => Rule::Letter,
        "name" => Rule::Name,
        "character" if words.starts_with(" varying") => {
            Rule::Letters(usize::try_from(first?).ok()?)
        }
        "varchar" => Rule::Letters(usize::try_from(first?).ok()?),
        "jsonb" => Rule::Jsonb,
        "int4range" | "int8range" | "int4multirange" | "int8multirange" => range_of("bigint")?,
        "numrange" | "nummultirange" => range_of("numeric")?,
        "daterange" | "datemultirange" => range_of("date")?,
        "tsrange" | "tsmultirange" => range_of("timestamp")?,
        "tstzrange" | "tstzmultirange" => range_of("timestamptz")?,
        _ => return None,
    })
}

fn sqlite_rule(type_name: &str) -> Option<Rule> {
    // WHY ANY: in a table that is not STRICT it is a column of numbers; the driver names its own type (base_type), and
    // the dialog of a column has only the word
    if !is_number_column(type_name) && !is_any(type_name) {
        return None;
    }
    let upper = type_name.to_uppercase();
    let is_real = ["REAL", "FLOA", "DOUB"]
        .iter()
        .any(|word| upper.contains(word));
    if is_real && !upper.contains("INT") {
        return Some(Rule::Float {
            is_single: false,
            size: None,
        });
    }
    Some(Rule::SqliteNumber)
}

/// Refuses the values of a row of a file their columns would not keep. rules: the place of the value in the row
pub(crate) fn check_record(rules: &[(usize, ColumnRule)], record: &CsvRecord) -> DbResult<()> {
    for (place, rule) in rules {
        let Some(Some(text)) = record.values.get(*place) else {
            continue;
        };
        rule.check(text)
            .map_err(|error| format!("Line {}: {error}", record.line))?;
    }
    Ok(())
}

/// Refuses a default its column would not keep: every new row would have another value than the one shown
pub(crate) fn check_default(column: &ColumnDefinition, keeper: Keeper) -> DbResult<()> {
    let ColumnDefault::Text(text) = &column.default else {
        return Ok(());
    };
    match ColumnRule::of_type(&column.name, &column.type_name, keeper) {
        Some(rule) => rule
            .check(text)
            .map_err(|error| format!("The default can not be used. {error}")),
        None => Ok(()),
    }
}

/// A value as an error shows it: its first letters, in quotes when its ends are not seen otherwise
fn shown(text: &str) -> String {
    let start: String = text.chars().take(SHOWN_LETTERS).collect();
    let cut = if start.len() < text.len() { "…" } else { "" };
    if text.is_empty() || text.trim() != text || text.contains(['\n', '\r', '\t']) {
        return format!("{start:?}{cut}");
    }
    format!("{start}{cut}")
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|letter| letter.is_ascii_digit())
}

fn is_digits_or_empty(text: &str) -> bool {
    text.is_empty() || is_digits(text)
}

/// The place of the last digit a plain number needs, as digits after the dot ("12.50": 1, "1.25e1": 1, "1200e-2": 0,
/// "12500": -2: two zeros at the end of its whole part; zero: none at all); None: it is no plain number
fn digits_after_dot(text: &str) -> Option<i64> {
    let (mantissa, exponent) = split_exponent(text)?;
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !is_digits_or_empty(whole)
        || !is_digits_or_empty(fraction)
    {
        return None;
    }
    // WHY the zeros at the end go: "12.50" is 12.5, and "1200e-2" is 12
    let digits = format!("{whole}{fraction}");
    let significant = digits.trim_end_matches('0');
    if significant.is_empty() {
        return Some(i64::MIN);
    }
    let zeros = (digits.len() - significant.len()) as i64;
    let power = exponent
        .saturating_sub(fraction.len() as i64)
        .saturating_add(zeros);
    Some(power.saturating_neg())
}

/// The digits of a number without its sign, and its power of ten (one too long to count is the farthest one)
fn split_exponent(text: &str) -> Option<(&str, i64)> {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let Some(place) = unsigned.find(['e', 'E']) else {
        return Some((unsigned, 0));
    };
    let exponent = &unsigned[place + 1..];
    if !is_digits(exponent.strip_prefix(['-', '+']).unwrap_or(exponent)) {
        return None;
    }
    let farthest = if exponent.starts_with('-') {
        i64::MIN
    } else {
        i64::MAX
    };
    Some((&unsigned[..place], exponent.parse().unwrap_or(farthest)))
}

/// true: a plain number that is zero ("0.00", "0e5")
fn is_zero_text(text: &str) -> bool {
    digits_after_dot(text) == Some(i64::MIN)
}

/// An oid is a number of 32 bits with no sign: PostgreSQL takes -1 for 4294967295
fn changed_oid(text: &str) -> Option<String> {
    if !is_digits(text.strip_prefix(['-', '+']).unwrap_or(text)) {
        return None;
    }
    match text.parse::<u32>() {
        Ok(_) => None,
        Err(_) => Some(format!("an oid goes from 0 to {}", u32::MAX)),
    }
}

/// A number a column of numbers of SQLite would keep with other digits. WHY: past 64 bits or with a dot it is a DOUBLE
fn changed_sqlite_number(text: &str) -> Option<String> {
    digits_after_dot(text)?;
    if text.parse().is_ok_and(f64::is_infinite) {
        let is_kept = is_endless_of_sqlite(text);
        return (!is_kept).then(|| "SQLite has no number as big as it".to_string());
    }
    let unsigned = text.strip_prefix('+').unwrap_or(text);
    if text.parse::<i64>().is_ok() || has_digits_of_double(unsigned) {
        return None;
    }
    let kept: f64 = text.parse().ok()?;
    Some(format!(
        "a number of SQLite keeps about 16 digits, it would be {kept:?} (a TEXT column keeps them all)"
    ))
}

/// The way the app writes the two numbers of SQLite that have no digits
fn is_endless_of_sqlite(text: &str) -> bool {
    text == ENDLESS || text == MINUS_ENDLESS
}

/// "infinity" and "-infinity" of a date of PostgreSQL
fn is_endless(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower == "infinity" || lower == "-infinity"
}

/// A date of PostgreSQL without the " BC" or " AD" at its end
fn without_era(text: &str) -> &str {
    let is_era = |end: &str| end.eq_ignore_ascii_case(" BC") || end.eq_ignore_ascii_case(" AD");
    match text
        .len()
        .checked_sub(3)
        .and_then(|at| text.split_at_checked(at))
    {
        Some((start, end)) if is_era(end) => start.trim_end(),
        _ => text,
    }
}

/// What comes after the day at the start of a text. None: no day, or one that may be read as another: only the year
/// first ("2026-12-31", "2026/12/31", "2026.12.31", "20261231") and, in PostgreSQL, the month by its name are sure
fn after_day(text: &str, is_mysql: bool) -> Option<&str> {
    let digits_end = |text: &str| {
        text.find(|letter: char| !letter.is_ascii_digit())
            .unwrap_or(text.len())
    };
    let year_end = digits_end(text);
    let rest = &text[year_end..];
    if year_end == 8 {
        return Some(rest);
    }
    let most = if is_mysql { 4 } else { POSTGRES_YEAR_PLACES };
    let separator = rest.chars().next().filter(|letter| "-/.".contains(*letter));
    if let (Some(separator), true) = (separator, (4..=most).contains(&year_end)) {
        let month = &rest[1..];
        let month_end = digits_end(month);
        let day = month[month_end..].strip_prefix(separator);
        if let Some(day) = day {
            let day_end = digits_end(day);
            let is_day = (1..=2).contains(&month_end) && (1..=2).contains(&day_end);
            if is_day {
                return Some(&day[day_end..]);
            }
        }
    }
    if is_mysql {
        return None;
    }
    after_named_day(text)
}

/// "Dec 31 2026", "31-Dec-2026", "December 31, 2026", "2026-Dec-31": the month by its name and a year of 4 digits
fn after_named_day(text: &str) -> Option<&str> {
    let is_between = |letter: char| " -,/.".contains(letter);
    let mut rest = text;
    let (mut years, mut months, mut days) = (0, 0, 0);
    for place in 0..3 {
        if place > 0 {
            let start = rest.trim_start_matches(is_between);
            if start.len() == rest.len() {
                return None;
            }
            rest = start;
        }
        let end = rest
            .find(|letter: char| !letter.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let word = rest[..end].to_lowercase();
        if is_digits(&word) && word.len() == 4 {
            years += 1;
        } else if is_digits(&word) && word.len() <= 2 {
            days += 1;
        } else if MONTHS
            .iter()
            .any(|month| word == *month || word == month[..3])
        {
            months += 1;
        }
        rest = &rest[end..];
    }
    ((years, months, days) == (1, 1, 1)).then_some(rest)
}

/// A time as it is written: "14:30:00.5"
struct Clock<'a> {
    is_start: bool,
    /// The digits after the dot of its seconds
    fraction: &'a str,
}

impl Clock<'_> {
    fn is_day_start(&self) -> bool {
        self.is_start && self.fraction.trim_end_matches('0').is_empty()
    }
}

/// None: it is not written as H:MM, H:MM:SS or H:MM:SS.fraction
fn read_clock(text: &str) -> Option<Clock<'_>> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let parts: Vec<&str> = whole.split(':').collect();
    let has_fraction = text.contains('.');
    let is_clock = matches!(parts.len(), 2 | 3)
        && parts.iter().all(|part| is_digits(part))
        && parts[0].len() <= 3
        && parts[1..].iter().all(|part| part.len() == 2)
        && is_digits_or_empty(fraction)
        && !(has_fraction && parts.len() == 2);
    is_clock.then(|| Clock {
        is_start: parts
            .iter()
            .all(|part| part.bytes().all(|letter| letter == b'0')),
        fraction,
    })
}

/// A time and the zone after it: "14:30:00+03", "14:30 Z", "14:30:00 Europe/Istanbul"
fn split_zone(text: &str) -> (&str, Option<&str>) {
    let end = text
        .find(|letter: char| !(letter.is_ascii_digit() || ":.".contains(letter)))
        .unwrap_or(text.len());
    let zone = text[end..].trim_start();
    if zone.is_empty() {
        return (text.trim_end(), None);
    }
    let offset = zone.strip_prefix(['+', '-']);
    let is_offset = offset.is_some_and(|offset| {
        let parts: Vec<&str> = offset.split(':').collect();
        match parts[..] {
            [hours] => is_digits(hours) && matches!(hours.len(), 1 | 2 | 4),
            _ => parts.len() <= 3 && parts.iter().all(|part| is_digits(part) && part.len() <= 2),
        }
    });
    // WHY not every name: an abbreviation is more than one zone (IST is of India, Ireland and Israel)
    let is_name = ["z", "utc", "gmt"].contains(&zone.to_lowercase().as_str())
        || (zone.contains('/')
            && zone
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || "/_+-".contains(letter)));
    match is_offset || is_name {
        true => (&text[..end], Some(zone)),
        // An end that is no zone stays with the time: it is no time
        false => (text, None),
    }
}

/// A plain number with at most 2 digits after the dot, or the money as a server writes it ("-$1,234.56", "1.234,56 €").
/// WHY both: lc_monetary of the server says which letter is the dot, and "1,5" is 15 where it is the comma of thousands
fn changed_money(text: &str) -> Option<String> {
    let is_kept = match digits_after_dot(text) {
        Some(needed) => needed <= 2 && !text.contains(['e', 'E']),
        None => is_written_money(text),
    };
    (!is_kept).then(|| {
        "write money as a number with at most 2 digits after a dot, Ex: 1234.56".to_string()
    })
}

/// true: digits in groups of three, then another letter and two digits, with a sign and the name of the money around
fn is_written_money(text: &str) -> bool {
    let is_digit = |letter: char| letter.is_ascii_digit();
    let (Some(start), Some(end)) = (text.find(is_digit), text.rfind(is_digit)) else {
        return false;
    };
    let is_around = |part: &str| !part.contains(|letter| ".,;'\"".contains(letter));
    let number = &text[start..=end];
    let Some(dot) = number.rfind(|letter: char| !letter.is_ascii_digit()) else {
        return false;
    };
    let dot_letter = number[dot..].chars().next().unwrap_or('.');
    let cents = &number[dot + dot_letter.len_utf8()..];
    let groups: Vec<&str> = number[..dot]
        .split(|letter: char| !is_digit(letter))
        .collect();
    let separators = number[..dot].chars().filter(|letter| !is_digit(*letter));
    let is_grouped = groups.len() == 1
        || (groups[0].len() <= 3 && groups[1..].iter().all(|group| group.len() == 3));
    is_around(&text[..start])
        && is_around(&text[end + 1..])
        && cents.len() == 2
        && groups.iter().all(|group| is_digits(group))
        && is_grouped
        && separators.into_iter().all(|letter| letter != dot_letter)
}

fn changed_set(text: &str, values: &[String]) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let members: Vec<&str> = text.split(',').collect();
    for (place, member) in members.iter().enumerate() {
        if !values.iter().any(|value| value == member) {
            return Some(format!(
                "{} is none of its values ({}), letter by letter",
                shown(member),
                values.join(", ")
            ));
        }
        if members[..place].contains(member) {
            return Some(format!("a SET keeps {member} once"));
        }
    }
    None
}

/// The values of an array, a range or a multirange of PostgreSQL as they are written, without their quotes (not NULL)
fn values_in(text: &str) -> Vec<String> {
    // "[2:3]={5,6}": the bounds of an array are no values
    let text = match text.split_once('=') {
        Some((bounds, values)) if bounds.starts_with('[') && bounds.ends_with(']') => values,
        _ => text,
    };
    let mut values = Vec::new();
    let (mut value, mut is_quoted, mut was_quoted) = (String::new(), false, false);
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => value.extend(letters.next()),
            '"' => {
                is_quoted = !is_quoted;
                was_quoted = true;
            }
            '{' | '}' | '[' | ']' | '(' | ')' | ',' if !is_quoted => {
                let is_value = !value.trim().is_empty() || was_quoted;
                if is_value && (was_quoted || !value.trim().eq_ignore_ascii_case("null")) {
                    values.push(std::mem::take(&mut value));
                }
                value.clear();
                was_quoted = false;
            }
            _ => value.push(letter),
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    const MYSQL: Keeper = Keeper::MySql { is_mariadb: false };
    const MARIADB: Keeper = Keeper::MySql { is_mariadb: true };
    const POSTGRES: Keeper = Keeper::Postgres;
    const SQLITE: Keeper = Keeper::Sqlite;

    fn reason(text: &str, type_name: &str, keeper: Keeper) -> Option<String> {
        let rule = ColumnRule::of_type("c", type_name, keeper)?;
        rule.changed(&rule.rule, text)
    }

    /// (keeper, type, the texts it keeps or the server refuses, the texts the gate refuses)
    type Case = (
        Keeper,
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    );

    const CASES: &[Case] = &[
        (
            MYSQL,
            "decimal(8,2)",
            &[
                "12.340",
                " 12.5 ",
                "abc",
                "1e999999999999999999999",
                "0.000",
                "-0",
            ],
            &["12.345", "1e-400", "1e-999999999999999999999", "-0.005"],
        ),
        (MYSQL, "decimal(8,2) unsigned", &["1.2345e2"], &["1.2345e1"]),
        (MYSQL, "decimal", &["12.0"], &["12.5"]),
        (
            MYSQL,
            "int",
            &["1200e-2", "0.000", "abc"],
            &["12.5", "1e-1"],
        ),
        (MYSQL, "bigint unsigned", &["5"], &["-0.5"]),
        (
            MYSQL,
            "float",
            &["0.1", "16777217", "1e38", "0e-400"],
            &["1e39", "1e-400"],
        ),
        (
            MYSQL,
            "float(7,3)",
            &["1234.567", "-9999.999", "0"],
            &["1.2345", "10000", "-99999999.99"],
        ),
        (
            MYSQL,
            "double",
            &["1e308", "123456789.123456789"],
            &["1E400", "1e-400"],
        ),
        (
            MYSQL,
            "year",
            &["2026", "0000"],
            &["2", "99", "0", "2026.0", ""],
        ),
        (
            MYSQL,
            "date",
            &[
                "2026-12-31",
                "2026/1/5",
                "2026.12.31",
                "20261231",
                "0000-00-00",
                "2026-12-31 00:00:00",
            ],
            &[
                "31.12.2026",
                "12/31/2026",
                "10:11:12",
                "192.168.0.1",
                "261231",
                "2026-12-31 10:00:00",
                "Dec 31 2026",
                "",
                "now",
            ],
        ),
        (
            MYSQL,
            "datetime",
            &[
                "2026-12-31",
                "2026-12-31 10:11:12",
                "2026-12-31T10:11",
                "20261231101112",
                "2026-12-31 10:11:12.000",
            ],
            &[
                "2026-12-31 10:11:12.6",
                "20261231101112.6",
                "261231101112",
                "2026-12-31 10:11:12+03:00",
                "2026-12-31T10:11:12Z",
                "2026-12-31 10",
                "20261231T10",
            ],
        ),
        (
            MYSQL,
            "datetime(1)",
            &["20261231101112.5", "2026-12-31 10:11:12.500"],
            &["2026-12-31 10:11:12.55"],
        ),
        (
            MYSQL,
            "timestamp",
            &["2026-12-31 10:11:12"],
            &["2026-12-31 10:11:12+03:00", "2026-12-31 10:11:12.5"],
        ),
        (
            MARIADB,
            "timestamp",
            &["2026-12-31 10:11:12"],
            &["2026-12-31 10:11:12+03:00"],
        ),
        (
            MYSQL,
            "time(3)",
            &["10:11", "-838:59:59", "1:02:03.123"],
            &[
                "10:11:12.1234",
                "101112",
                "5",
                "",
                "1E400",
                "2026-12-31 10:11:12",
                "10:11.5",
                "1 10:11:12",
            ],
        ),
        (
            MYSQL,
            "varchar(3)",
            &["abc", "a  ", "abcd"],
            &["a   ", "abc "],
        ),
        (MYSQL, "char(3)", &["a      "], &[]),
        (
            MYSQL,
            "enum('new','it''s','a b')",
            &["new", "it's", "a b"],
            &["NEW", "2", "new ", "", "a"],
        ),
        (
            MYSQL,
            "set('a','b')",
            &["", "a", "b,a"],
            &["A", "a,a", "a,c", "a,", "3"],
        ),
        (MYSQL, "bit(8)", &["0x05"], &["5", "", "0x5"]),
        (MYSQL, "binary(2)", &["0x0001", "ab"], &["a", "0x01", ""]),
        (
            MYSQL,
            "json",
            &["{\"a\":1.5}"],
            &["{\"a\":1,\"a\":2}", "[123456789.123456789]"],
        ),
        (MARIADB, "json", &["{\"a\":1,\"a\":2}"], &[]),
        (
            POSTGRES,
            "numeric",
            &["12.345678", "NaN", "1e-30"],
            &["0x41", "1_000", "-0b101", "1e-20000"],
        ),
        (
            POSTGRES,
            "numeric(2,-3)",
            &["12000", "0", "-13e3"],
            &["12500"],
        ),
        (POSTGRES, "numeric(8)", &["12"], &["12.5"]),
        (
            POSTGRES,
            "numeric(8,2)[]",
            &["{1.50,NULL}", "{}"],
            &["{1.5,1.234}", "{\"1.234\"}"],
        ),
        (POSTGRES, "integer", &["12.000", "5"], &["12.5", "1_000"]),
        (
            POSTGRES,
            "double precision",
            &["Infinity", "1e308"],
            &["1e400", "0x41"],
        ),
        (POSTGRES, "real", &["1e38"], &["1e39", "1e-60"]),
        (
            POSTGRES,
            "oid",
            &["0", "4294967295", "abc"],
            &["-1", "4294967296"],
        ),
        (
            POSTGRES,
            "date",
            &[
                "2026-12-31",
                "0044-03-15 BC",
                "12026-01-01",
                "infinity",
                "-Infinity",
                "31-Dec-2026",
                "December 31, 2026",
                "2026-Dec-31",
            ],
            &[
                "31.12.2026",
                "12/31/2026",
                "now",
                "today",
                "2026-12-31 10:00",
                "2026-12-31 00:00:00+03",
                "31-Dec-26",
                "2026.365",
            ],
        ),
        (
            POSTGRES,
            "timestamp without time zone",
            &[
                "2026-12-31 10:11:12.123456",
                "0044-03-15 10:00:00 BC",
                "infinity",
            ],
            &[
                "2026-12-31 10:11:12.1234567",
                "2026-12-31 10:11:12+03",
                "2026-12-31T10:11:12Z",
                "20261231T101112",
                "2026-12-31 10:11 PM",
            ],
        ),
        (
            POSTGRES,
            "timestamp(0) without time zone",
            &["2026-12-31 10:11:12"],
            &["2026-12-31 10:11:12.5"],
        ),
        (
            POSTGRES,
            "timestamp(3) with time zone",
            &[
                "2026-12-31 10:11:12.123+03",
                "2026-12-31 10:11:12-0330",
                "2026-12-31 10:11:12 Z",
                "2026-12-31 10:11:12 Europe/Istanbul",
                "0044-03-15 10:00:00+00 BC",
            ],
            &["2026-12-31 10:11:12.1234+03", "2026-12-31 10:11:12 IST"],
        ),
        (
            POSTGRES,
            "time without time zone",
            &["10:11:12.5", "24:00:00"],
            &["10:11:12+03", "101112", "now"],
        ),
        (
            POSTGRES,
            "time with time zone",
            &["10:11:12.5+03", "00:00:00-11:30"],
            &["10:11:12.1234567+03"],
        ),
        (
            POSTGRES,
            "tstzrange",
            &["[\"2026-12-31 10:00:00+00\",infinity)", "(,)", "empty"],
            &["[31.12.2026,)"],
        ),
        (
            POSTGRES,
            "interval",
            &["1 year 04:05:06.789", "1.5 days"],
            &["04:05:06.1234567"],
        ),
        (POSTGRES, "interval hour", &[], &["1 hour"]),
        (
            POSTGRES,
            "money",
            &[
                "1234.56",
                "-0.01",
                "$1,234.56",
                "-$1,234,567.89",
                "1.234,56 €",
                "($5.00)",
                "5",
            ],
            &["1,5", "12.345", "$1,234.565", "1,234", "1e2", "$1.5", "abc"],
        ),
        (POSTGRES, "\"char\"", &["a", ""], &["ab", "ç"]),
        (
            POSTGRES,
            "character varying(3)",
            &["abcd", "a  "],
            &["a   "],
        ),
        (
            POSTGRES,
            "jsonb",
            &["{\"a\":123456789.123456789}"],
            &["{\"a\":1,\"a\":2}"],
        ),
        (POSTGRES, "json", &["{\"a\":1,\"a\":2}"], &[]),
        (POSTGRES, "text", &["", "now", "1_000"], &[]),
        (
            SQLITE,
            "NUMERIC",
            &[
                "5",
                "12.5",
                "9223372036854775807",
                "abc",
                "0.30000000000000004",
                "1e999",
                "007",
                "+5",
            ],
            &[
                "0.1234567890123456789",
                "12345678901234567890123",
                "1E400",
                "1e-400",
                "-1e400",
            ],
        ),
        (SQLITE, "INTEGER", &["5", "12.5"], &["9223372036854775809"]),
        (
            SQLITE,
            "REAL",
            &["0.1234567890123456789"],
            &["1E400", "1e-400"],
        ),
        (SQLITE, "TEXT", &["1E400", "0.1234567890123456789"], &[]),
        (SQLITE, "", &["1E400"], &[]),
    ];

    #[test]
    fn a_text_is_kept_as_it_is_or_refused() {
        for (keeper, type_name, kept, refused) in CASES {
            for text in *kept {
                let found = reason(text, type_name, *keeper);
                assert_eq!(found, None, "{text:?} in {type_name} of {keeper:?}");
            }
            for text in *refused {
                let found = reason(text, type_name, *keeper);
                assert!(found.is_some(), "{text:?} in {type_name} of {keeper:?}");
            }
        }
    }

    #[test]
    fn a_long_name_is_not_cut() {
        assert_eq!(reason(&"a".repeat(63), "name", POSTGRES), None);
        assert!(reason(&"a".repeat(64), "name", POSTGRES).is_some());
        assert!(reason(&format!("a{}", " ".repeat(255)), "tinytext", MYSQL).is_some());
    }

    #[test]
    fn the_error_names_the_column_the_value_and_the_reason() {
        let rule = ColumnRule::of_type("total", "decimal(8,2)", MYSQL).unwrap();
        assert_eq!(
            rule.check(" 12.345").unwrap_err(),
            "\"total\" would not keep \" 12.345\" as it is: decimal(8,2) keeps 2 digits after the dot."
        );
        assert_eq!(
            reason("12500", "numeric(2,-3)", POSTGRES).unwrap(),
            "numeric(2,-3) keeps multiples of 1000"
        );
        let padded = ColumnRule::of_type("ip", "binary(4)", MYSQL).unwrap();
        assert_eq!(
            padded.check_bytes(&[1, 2]).unwrap_err(),
            "\"ip\" would not keep 2 bytes as it is: binary(4) keeps 4 bytes and fills up the rest with zeros."
        );
        assert!(padded.check_bytes(&[1, 2, 3, 4]).is_ok());
    }
}
