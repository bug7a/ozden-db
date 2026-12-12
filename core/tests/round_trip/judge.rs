// Bismillah
//
// judge.rs - Ozden DB v0.4
// THE JUDGE OF round_trip: does a column hold what was written? It reads the two texts by itself and shares no code
// with the app, so a rule the app has wrong is not wrong here in the same way. "The same" is strict: the same number
// (12.50 is 12.5), the same day, the same JSON (its spaces and the order of its keys left out), else letter by letter.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::types::Form;

/// true: a column of form that shows `kept` holds the value written as `written`
pub fn is_same(form: Form, written: &str, kept: &str) -> bool {
    if written == kept {
        return true;
    }
    let (trimmed, kept_trimmed) = (written.trim_matches(' '), kept.trim_matches(' '));
    match form {
        Form::Number => both(number(trimmed), number(kept_trimmed)),
        Form::Single => both(single(trimmed), single(kept_trimmed)),
        Form::Double => both(double(trimmed), double(kept_trimmed)),
        Form::Loose => {
            both(number(trimmed), number(kept_trimmed))
                || both(double(trimmed), double(kept_trimmed))
        }
        Form::Date => both(day(trimmed), day(kept_trimmed)),
        Form::DateTime => both(local_time(trimmed), local_time(kept_trimmed)),
        Form::Moment => is_same_moment(trimmed, kept_trimmed),
        Form::Time => both(clock(trimmed), clock(kept_trimmed)),
        Form::TimeWithZone => match clock(trimmed) {
            // WHY: a time with no zone is the time of the session, and the column shows its zone after it
            Some(time) => clock_with_zone(kept_trimmed).is_some_and(|(kept, _)| kept == time),
            None => both(clock_with_zone(trimmed), clock_with_zone(kept_trimmed)),
        },
        Form::PaddedText => written.trim_end_matches(' ') == kept.trim_end_matches(' '),
        Form::Json => both(json(written), json(kept)),
        Form::Bytes => {
            is_same_bytes(written, kept, &["0x"]) || is_same_exponent(trimmed, kept_trimmed)
        }
        Form::Bytea => is_same_bytes(written, kept, &["0x", "\\x"]),
        Form::Bits => both(bits(trimmed), bits(kept_trimmed)),
        Form::Money => both(money(trimmed), money(kept_trimmed)),
        Form::Interval => is_same_span(trimmed, kept_trimmed),
        Form::Set => both(Some(members(written)), Some(members(kept))),
        Form::Bool => both(yes_or_no(trimmed), yes_or_no(kept_trimmed)),
        Form::Other => is_same_exponent(trimmed, kept_trimmed),
        Form::Text | Form::Choice | Form::Shape => false,
    }
}

/// The same number written with an exponent: SQLite writes 1.5e-7 as 1.5e-07
fn is_same_exponent(written: &str, kept: &str) -> bool {
    written.contains('e') && kept.contains('e') && both(number(written), number(kept))
}

/// true: the two are read, and are the same
fn both<T: PartialEq>(first: Option<T>, second: Option<T>) -> bool {
    first.is_some() && first == second
}

/// A number as its sign, its digits and the power of ten of its first one: "12.50" and "1.25e1" are the same
fn number(text: &str) -> Option<(bool, String, i64)> {
    let lower = text.to_lowercase();
    match lower.as_str() {
        "nan" => return Some((false, lower, 0)),
        "inf" | "+inf" | "infinity" | "+infinity" => return Some((false, "infinity".into(), 0)),
        "-inf" | "-infinity" => return Some((true, "infinity".into(), 0)),
        _ => {}
    }
    let (is_negative, unsigned) = match lower.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, lower.strip_prefix('+').unwrap_or(&lower)),
    };
    let (mantissa, power) = match unsigned.split_once('e') {
        Some((mantissa, power)) => (mantissa, power.parse::<i64>().ok()?),
        None => (unsigned, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let start = digits.len() - digits.trim_start_matches('0').len();
    let significant = digits.trim_matches('0').to_string();
    if significant.is_empty() {
        return Some((false, significant, 0));
    }
    Some((
        is_negative,
        significant,
        power + (whole.len() as i64) - (start as i64),
    ))
}

fn double(text: &str) -> Option<u64> {
    number(text)?;
    let value: f64 = text.parse().ok()?;
    // WHY: a number too big for the type is not "infinity", and a tiny one is not zero
    let is_lost = (value.is_infinite() && !text.to_lowercase().contains("inf"))
        || (value == 0.0 && !number(text)?.1.is_empty());
    (!is_lost).then_some(if value == 0.0 { 0 } else { value.to_bits() })
}

fn single(text: &str) -> Option<u32> {
    number(text)?;
    let value: f32 = text.parse().ok()?;
    let is_lost = (value.is_infinite() && !text.to_lowercase().contains("inf"))
        || (value == 0.0 && !number(text)?.1.is_empty());
    (!is_lost).then_some(if value == 0.0 { 0 } else { value.to_bits() })
}

/// A day as its year (BC: 0 and below), its month and its day
type Day = (i64, i64, i64);

const MONTHS: &[&str] = &[
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The day a text begins with, the year first or the month by its name, and what comes after it
fn split_day(text: &str) -> Option<(Day, &str)> {
    let digit_count = text.bytes().take_while(u8::is_ascii_digit).count();
    let number = |part: &str| part.parse::<i64>().ok();
    if digit_count == 8 || digit_count == 14 {
        let day = (
            number(&text[..4])?,
            number(&text[4..6])?,
            number(&text[6..8])?,
        );
        return Some((day, &text[8..]));
    }
    let is_end = |letter: char| !letter.is_ascii_alphanumeric();
    let mut parts = Vec::new();
    let mut rest = text;
    while parts.len() < 3 {
        let end = rest.find(is_end).unwrap_or(rest.len());
        let word = &rest[..end];
        // The clock may stand right after the day: 2026-12-11T10:11
        let word = match word.split_once('T') {
            Some((start, _)) if parts.len() == 2 => start,
            _ => word,
        };
        if word.is_empty() {
            return None;
        }
        parts.push(word);
        rest = &rest[word.len()..];
        if parts.len() < 3 {
            let start = rest.trim_start_matches(['-', '/', '.', ' ', ',']);
            if start.len() == rest.len()
                || rest.contains(':') && rest.starts_with(' ') && !has_month(text)
            {
                return None;
            }
            rest = start;
        }
    }
    let month_of = |word: &str| {
        let lower = word.to_lowercase();
        let place = MONTHS.iter().position(|month| lower.starts_with(month))?;
        Some(place as i64 + 1)
    };
    if let Some(place) = parts.iter().position(|part| month_of(part).is_some()) {
        let month = month_of(parts[place])?;
        parts.remove(place);
        let year = parts.iter().position(|part| part.len() == 4)?;
        return Some((
            (number(parts[year])?, month, number(parts[1 - year])?),
            rest,
        ));
    }
    let is_year_first = parts[0].len() >= 4 && parts[1].len() <= 2 && parts[2].len() <= 2;
    let day = (number(parts[0])?, number(parts[1])?, number(parts[2])?);
    is_year_first.then_some((day, rest))
}

fn has_month(text: &str) -> bool {
    let lower = text.to_lowercase();
    MONTHS.iter().any(|month| lower.contains(month))
}

/// A text without the " BC" at its end: the year 1 BC is the year 0
fn split_era(text: &str) -> (&str, bool) {
    match text.strip_suffix(" BC") {
        Some(start) => (start, true),
        None => (text, false),
    }
}

fn in_era(day: Day, is_bc: bool) -> Day {
    match is_bc {
        true => (1 - day.0, day.1, day.2),
        false => day,
    }
}

fn endless(text: &str) -> Option<bool> {
    match text.to_lowercase().as_str() {
        "infinity" => Some(true),
        "-infinity" => Some(false),
        _ => None,
    }
}

fn day(text: &str) -> Option<String> {
    if let Some(end) = endless(text) {
        return Some(format!("endless {end}"));
    }
    let (text, is_bc) = split_era(text);
    let (day, rest) = split_day(text)?;
    let is_start = rest.is_empty() || clock(rest.strip_prefix([' ', 'T'])?)? == (false, 0, 0);
    is_start.then(|| format!("{:?}", in_era(day, is_bc)))
}

/// A time as: is it negative, its whole seconds, its part of a second in units of 10^-12
fn clock(text: &str) -> Option<(bool, u64, u64)> {
    let (is_negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let parts: Vec<&str> = whole.split(':').collect();
    let is_digits =
        |part: &&str| !part.is_empty() && part.bytes().all(|digit| digit.is_ascii_digit());
    if !(2..=3).contains(&parts.len())
        || !parts.iter().all(is_digits)
        || fraction.len() > 12
        || !fraction.bytes().all(|digit| digit.is_ascii_digit())
        || (unsigned.contains('.') && parts.len() < 3)
    {
        return None;
    }
    let numbers: Vec<u64> = parts.iter().map(|part| part.parse().unwrap_or(0)).collect();
    let seconds = numbers[0] * 3600 + numbers[1] * 60 + numbers.get(2).copied().unwrap_or(0);
    let part: u64 = format!("{fraction:0<12}").parse().ok()?;
    Some((is_negative, seconds, part))
}

/// A day and a time as seconds and the part of one (24:00:00 is the next day)
fn local_time(text: &str) -> Option<(i64, u64)> {
    if let Some(end) = endless(text) {
        return Some((if end { i64::MAX } else { i64::MIN }, 0));
    }
    let (text, is_bc) = split_era(text);
    let (day, rest) = split_day(text)?;
    let start = day_number(in_era(day, is_bc)) * 86400;
    if rest.is_empty() {
        return Some((start, 0));
    }
    let (_, seconds, part) = match rest.strip_prefix([' ', 'T']) {
        Some(time) => clock(time)?,
        None => digit_clock(rest)?,
    };
    Some((start + seconds as i64, part))
}

/// "101112.5"
fn digit_clock(text: &str) -> Option<(bool, u64, u64)> {
    let whole = text
        .get(..6)
        .filter(|whole| whole.bytes().all(|digit| digit.is_ascii_digit()))?;
    clock(&format!(
        "{}:{}:{}{}",
        &whole[..2],
        &whole[2..4],
        &whole[4..],
        &text[6..]
    ))
}

/// The text before its zone, and the zone in seconds east of UTC ("+03", "-11:30", "Z")
fn split_zone(text: &str) -> Option<(&str, i64)> {
    if let Some(start) = text.strip_suffix(['Z', 'z']) {
        return Some((start.trim_end(), 0));
    }
    let place = text.rfind(['+', '-']).filter(|place| *place > 5)?;
    text[..place].contains(':').then_some(())?;
    let sign = if text[place..].starts_with('-') {
        -1
    } else {
        1
    };
    let parts: Vec<i64> = text[place + 1..]
        .split(':')
        .map(|part| part.parse::<i64>().ok())
        .collect::<Option<_>>()?;
    let seconds = parts
        .iter()
        .zip([3600, 60, 1])
        .map(|(part, unit)| part * unit)
        .sum::<i64>();
    Some((text[..place].trim_end(), sign * seconds))
}

/// The days from the first of March of the year 0 (the calendar of today, as both servers count)
fn day_number((mut year, month, day): Day) -> i64 {
    if month < 3 {
        year -= 1;
    }
    let from_march = (month + 9) % 12;
    365 * year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (from_march * 306 + 5) / 10
        + day
}

fn is_same_moment(written: &str, kept: &str) -> bool {
    let moment = |text: &str| -> Option<(i64, u64, bool)> {
        let (text, is_bc) = split_era(text);
        let (start, zone, has_zone) = match split_zone(text) {
            Some((start, zone)) if split_day(start).is_some() => (start, zone, true),
            _ => (text, 0, false),
        };
        let era = if is_bc { " BC" } else { "" };
        let (seconds, part) = local_time(&format!("{start}{era}"))?;
        Some((seconds.saturating_sub(zone), part, has_zone))
    };
    let (Some(first), Some(second)) = (moment(written), moment(kept)) else {
        return false;
    };
    if first.2 && second.2 {
        return (first.0, first.1) == (second.0, second.1);
    }
    // WHY: a text with no zone is the time of the session, and the column shows that time with its zone after it
    is_same_clock_of_session(written, kept)
}

/// The same day and time when the zone of one of the two is left out
fn is_same_clock_of_session(first: &str, second: &str) -> bool {
    let shown = |text: &str| {
        let (text, is_bc) = split_era(text);
        let start = split_zone(text).map_or(text, |(start, _)| start);
        local_time(&format!("{start}{}", if is_bc { " BC" } else { "" }))
    };
    both(shown(first), shown(second))
}

fn clock_with_zone(text: &str) -> Option<((bool, u64, u64), i64)> {
    let (start, zone) = match text.strip_suffix(['Z', 'z']) {
        Some(start) => (start, 0),
        None => {
            let place = text.rfind(['+', '-']).filter(|place| *place > 0)?;
            split_zone(&format!("2000-01-01 {text}")).map(|(_, zone)| (&text[..place], zone))?
        }
    };
    Some((clock(start.trim_end())?, zone))
}

fn yes_or_no(text: &str) -> Option<bool> {
    match text.to_lowercase().as_str() {
        "true" | "t" | "yes" | "y" | "on" | "1" => Some(true),
        "false" | "f" | "no" | "n" | "off" | "0" => Some(false),
        _ => None,
    }
}

fn members(text: &str) -> Vec<&str> {
    let mut members: Vec<&str> = text
        .split(',')
        .filter(|member| !member.is_empty())
        .collect();
    members.sort_unstable();
    members
}

/// kept: "0x" and the hex of every byte. The text written is hex after one of the starts, or the bytes of its letters
fn is_same_bytes(written: &str, kept: &str, hex_starts: &[&str]) -> bool {
    let Some(kept) = kept.strip_prefix("0x").map(str::to_lowercase) else {
        return false;
    };
    let is_hex = |text: &&str| {
        text.len().is_multiple_of(2) && text.bytes().all(|digit| digit.is_ascii_hexdigit())
    };
    let as_hex = hex_starts
        .iter()
        .find_map(|start| written.strip_prefix(start))
        .filter(is_hex);
    match as_hex {
        Some(hex) => hex.to_lowercase() == kept,
        None => hex_of(written.as_bytes()) == kept,
    }
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A bit field as a number: "0x0a" or "10"
fn bits(text: &str) -> Option<u64> {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// "-$1,234.50" as a number: a comma only before three digits
fn money(text: &str) -> Option<(bool, String, i64)> {
    let plain = text.replacen('$', "", 1);
    let (whole, _) = plain.split_once('.').unwrap_or((&plain, ""));
    let groups: Vec<&str> = whole.trim_start_matches('-').split(',').collect();
    groups[1..]
        .iter()
        .all(|group| group.len() == 3)
        .then_some(())?;
    number(&plain.replace(',', ""))
}

/// Two spans of time: a clock by its seconds; every digit of a second is kept
// WHY not more: "P1D", "1 day" and "24 hours" are read by the server alone
fn is_same_span(written: &str, kept: &str) -> bool {
    if let Some(time) = clock(written) {
        return clock(kept) == Some(time);
    }
    let part = |text: &str| {
        let (_, part) = text.rsplit_once('.')?;
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        Some(digits.trim_end_matches('0').to_string())
    };
    part(written)
        .is_none_or(|part| part.is_empty() || kept.contains(&part) || written.contains("day"))
}

/// true: a value of a column that got another type is still the same value. text: in its old type; kept: in its new one
pub fn is_same_in(old: Form, new: Form, text: &str, kept: &str) -> bool {
    if is_same(new, text, kept) || is_same(old, kept, text) {
        return true;
    }
    let is_bytes = |form: Form| matches!(form, Form::Bytes | Form::Bytea);
    let is_day = |form: Form| matches!(form, Form::Date | Form::DateTime | Form::Time);
    match (old, new) {
        (Form::Bits, new) if is_bytes(new) => number_bytes(text) == significant(kept),
        (old, Form::Bits) if is_bytes(old) => number_bytes(kept) == significant(text),
        (Form::Number, new) if is_bytes(new) => is_whole_in_bytes(text, kept),
        (old, new) if is_bytes(new) => {
            letters_of(kept).is_some_and(|letters| has_value(&letters, old, text))
        }
        (old, new) if is_bytes(old) => {
            letters_of(text).is_some_and(|letters| has_value(&letters, new, kept))
        }
        (old, new) if is_day(old) && is_same(new, &digits_of(text), kept) => true,
        (Form::Bits, new) if is_day(new) => both(number(text), number(&digits_of(kept))),
        (old, new) if is_day(new) && is_same(old, text, &digits_of(kept)) => true,
        (Form::Money, _) | (_, Form::Money) => both(money(text), money(kept)),
        (Form::Bool, _) | (_, Form::Bool) => both(yes_or_no(text), yes_or_no(kept)),
        // WHY: a time with no zone is the time of the session, with its zone or without
        (Form::Moment, Form::DateTime) | (Form::DateTime, Form::Moment) => {
            is_same_clock_of_session(text, kept)
        }
        (Form::Time, Form::TimeWithZone) => {
            both(clock(text), clock_with_zone(kept).map(|(clock, _)| clock))
        }
        _ => both(number(text), number(kept)),
    }
}

/// true: one of the letters is the value (a FLOAT is written with fewer digits than it has)
fn has_value(letters: &[String], form: Form, value: &str) -> bool {
    letters.iter().any(|letters| {
        letters == value || (form == Form::Single && both(single(letters), single(value)))
    })
}

/// The same text, the same number, or the same bytes (a blob that is a text: 0x616263 and abc)
pub fn is_same_loosely(first: &str, second: &str) -> bool {
    let texts = |text: &str| {
        let mut texts = letters_of(text).unwrap_or_default();
        texts.push(text.to_string());
        texts
    };
    let seconds = texts(second);
    texts(first).iter().any(|first| {
        seconds
            .iter()
            .any(|second| is_same(Form::Loose, first, second))
    })
}

/// "2026-12-11 10:11:12.5" as MySQL makes a number of it: 20261211101112.5
fn digits_of(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    format!("{sign}{}", rest.replace(['-', ':', ' '], ""))
}

/// The letters of "0x6162", in UTF-8 and in latin1
fn letters_of(hex: &str) -> Option<Vec<String>> {
    let hex = hex.strip_prefix("0x")?;
    let bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|place| u8::from_str_radix(&hex[place * 2..place * 2 + 2], 16).ok())
        .collect::<Option<_>>()?;
    let latin1 = bytes.iter().map(|byte| char::from(*byte)).collect();
    Some(vec![String::from_utf8_lossy(&bytes).to_string(), latin1])
}

/// A number of bits as the hex of its bytes without the zeros at its start
fn number_bytes(text: &str) -> String {
    significant(&format!("0x{:x}", bits(text).unwrap_or(u64::MAX)))
}

fn significant(hex: &str) -> String {
    hex.trim_start_matches("0x")
        .trim_start_matches('0')
        .to_lowercase()
}

/// PostgreSQL makes the bytes of a whole number of it, the highest first
fn is_whole_in_bytes(text: &str, kept: &str) -> bool {
    let Ok(number) = text.parse::<i64>() else {
        return false;
    };
    let hex = hex_of(&number.to_be_bytes());
    kept.strip_prefix("0x")
        .is_some_and(|kept| !kept.is_empty() && hex.ends_with(kept))
}

/// A JSON with no spaces, its keys in order, its numbers by their value and its texts by their letters
fn json(text: &str) -> Option<String> {
    let letters: Vec<char> = text.chars().collect();
    let mut place = 0;
    let value = json_value(&letters, &mut place)?;
    skip_spaces(&letters, &mut place);
    (place == letters.len()).then_some(value)
}

fn skip_spaces(letters: &[char], place: &mut usize) {
    while letters
        .get(*place)
        .is_some_and(|letter| " \t\r\n".contains(*letter))
    {
        *place += 1;
    }
}

fn json_value(letters: &[char], place: &mut usize) -> Option<String> {
    skip_spaces(letters, place);
    match letters.get(*place)? {
        '{' => json_list(letters, place, '}', true),
        '[' => json_list(letters, place, ']', false),
        '"' => json_text(letters, place),
        _ => {
            let start = *place;
            while letters
                .get(*place)
                .is_some_and(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(*letter))
            {
                *place += 1;
            }
            let word: String = letters[start..*place].iter().collect();
            match word.as_str() {
                "null" | "true" | "false" => Some(word),
                _ => number(&word).map(|number| format!("{number:?}")),
            }
        }
    }
}

fn json_list(letters: &[char], place: &mut usize, end: char, has_keys: bool) -> Option<String> {
    *place += 1;
    let mut parts = Vec::new();
    skip_spaces(letters, place);
    while letters.get(*place) != Some(&end) {
        skip_spaces(letters, place);
        let mut part = String::new();
        if has_keys {
            part = json_text(letters, place)? + ":";
            skip_spaces(letters, place);
            (letters.get(*place) == Some(&':')).then_some(())?;
            *place += 1;
        }
        part.push_str(&json_value(letters, place)?);
        parts.push(part);
        skip_spaces(letters, place);
        match letters.get(*place)? {
            ',' => *place += 1,
            letter if *letter == end => {}
            _ => return None,
        }
    }
    *place += 1;
    if has_keys {
        parts.sort_unstable();
    }
    Some(format!("{}{}", parts.join(","), end))
}

fn json_text(letters: &[char], place: &mut usize) -> Option<String> {
    (letters.get(*place) == Some(&'"')).then_some(())?;
    *place += 1;
    let mut units: Vec<u16> = Vec::new();
    loop {
        let letter = *letters.get(*place)?;
        *place += 1;
        let read = match letter {
            '"' => return Some(format!("{:?}", String::from_utf16_lossy(&units))),
            '\\' => {
                let escape = *letters.get(*place)?;
                *place += 1;
                match escape {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'u' => {
                        let hex: String = letters.get(*place..*place + 4)?.iter().collect();
                        *place += 4;
                        units.push(u16::from_str_radix(&hex, 16).ok()?);
                        continue;
                    }
                    other => other,
                }
            }
            other => other,
        };
        units.extend_from_slice(read.encode_utf16(&mut [0; 2]));
    }
}

#[test]
fn the_judge_knows_the_same_from_another() {
    for (form, written, kept) in [
        (Form::Number, "12.50", "12.5"),
        (Form::Number, "1.25e1", "12.500"),
        (Form::Number, "-0", "0"),
        (Form::Number, "007", "7"),
        (Form::Single, "0.1", "0.10000000149011612"),
        (Form::Double, "1e22", "10000000000000000000000"),
        (Form::Date, "2026-12-11 00:00:00", "2026-12-11"),
        (
            Form::DateTime,
            "2026-12-11T10:11",
            "2026-12-11 10:11:00.000",
        ),
        (
            Form::Moment,
            "2026-12-11 10:11:12+03",
            "2026-12-11 07:11:12+00",
        ),
        (
            Form::Moment,
            "2026-03-01 01:00:00+03",
            "2026-02-28 22:00:00+00",
        ),
        (
            Form::Moment,
            "2026-12-11 10:11:12",
            "2026-12-11 10:11:12+03",
        ),
        (Form::TimeWithZone, "10:11:12.50+03", "10:11:12.5+03:00"),
        (
            Form::Json,
            "{\"b\": 1, \"a\": \"\\u0041\\/\"}",
            "{\"a\":\"A/\",\"b\":1.0}",
        ),
        (Form::Bytes, "abc", "0x616263"),
        (Form::Bytea, "\\x41", "0x41"),
        (Form::Bytes, "\\x41", "0x5c783431"),
        (Form::Date, "Dec 11 2026", "2026-12-11"),
        (Form::Date, "2026/1/5", "2026-01-05"),
        (Form::DateTime, "20261211101112.5", "2026-12-11 10:11:12.5"),
        (Form::DateTime, "2026-12-11 24:00:00", "2026-12-12 00:00:00"),
        (
            Form::DateTime,
            "0044-03-15 10:00 BC",
            "0044-03-15 10:00:00 BC",
        ),
        (Form::Money, "1234.5", "$1,234.50"),
        (Form::Bits, "0x0a", "10"),
        (Form::Set, "b,a", "a,b"),
        (Form::PaddedText, "a", "a    "),
    ] {
        assert!(
            is_same(form, written, kept),
            "{form:?}: {written} and {kept}"
        );
    }
    for (form, written, kept) in [
        (Form::Number, "12.345", "12.35"),
        (Form::Number, "a", "0"),
        (Form::Number, "9007199254740993", "9007199254740992"),
        (Form::Double, "1E400", "Infinity"),
        (Form::Double, "1e-400", "0"),
        (Form::Date, "2026-12-11 10:11:12", "2026-12-11"),
        (Form::Date, "10:11:12", "2010-11-12"),
        (
            Form::DateTime,
            "2026-12-11 10:11:12+03",
            "2026-12-11 10:11:12",
        ),
        (
            Form::DateTime,
            "2026-12-11 10:11:12.6",
            "2026-12-11 10:11:13",
        ),
        (
            Form::Moment,
            "2026-12-11 10:11:12+03",
            "2026-12-11 10:11:12+00",
        ),
        (Form::Time, "10:11", "00:10:11"),
        (Form::Json, "{\"a\":1,\"a\":2}", "{\"a\":2}"),
        (Form::Json, "[123456789.123456789]", "[123456789.12345679]"),
        (Form::Bytes, "0x41", "0x30783431"),
        (Form::Text, "a ", "a"),
        (Form::Choice, "NEW", "new"),
        (Form::Date, "11.12.2026", "2026-11-12"),
        (Form::Date, "2026-12-11 10:11", "2026-12-11"),
        (Form::Money, "1,5", "$15.00"),
        (Form::Money, "12.345", "$12.35"),
        (Form::Interval, "00:00:01.1234567", "00:00:01.123457"),
    ] {
        assert!(
            !is_same(form, written, kept),
            "{form:?}: {written} is not {kept}"
        );
    }
}
