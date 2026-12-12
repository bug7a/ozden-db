// Bismillah
//
// conditions.rs - Ozden DB v0.4
// THE CONDITIONS OF A FILTER (the text after WHERE) that are joined with AND, read so that "Filter by this value" does
// not add one a second time, and adds a new one with no parentheses around the others. A filter is the text of the
// person, in the SQL of three servers: what is not plainly a list joined with AND stays one condition, in parentheses,
// as it was written.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

/// filter with one more condition (AND); filter as it is when it has the condition already
pub(crate) fn add_condition(filter: &str, condition: &str) -> String {
    let filter = filter.trim();
    if filter.is_empty() {
        return condition.to_string();
    }
    let Some(parts) = and_parts(filter) else {
        if filter == condition {
            return filter.to_string();
        }
        return format!("({filter}) AND {condition}");
    };
    if parts.contains(&condition) {
        return filter.to_string();
    }
    format!("{filter} AND {condition}")
}

/// What binds weaker than AND, or has an AND of its own: BETWEEN 1 AND 2, CASE WHEN a AND b
const NOT_A_LIST: [&str; 4] = ["OR", "XOR", "BETWEEN", "CASE"];
/// Read otherwise by one of the servers: a backslash in a text, $$ texts of PostgreSQL, [names] of SQLite, the OR and
/// the := of MySQL, a comment
const NOT_READ: [&str; 8] = ["\\", "$", "[", "||", "&&", ":=", "/*", "--"];

/// A number with a joining word at its end (word in capitals). WHY: MySQL reads 1.5OR as 1.5 OR
fn is_glued_number(word: &str) -> bool {
    let starts_as_number = word.starts_with(|first: char| first.is_ascii_digit());
    starts_as_number && (word.ends_with("OR") || word.ends_with("AND") || word.ends_with("BETWEEN"))
}

/// The conditions a filter joins with AND ("a = 1 AND (b = 2 OR c = 3)": two), or None when it is not such a list
fn and_parts(filter: &str) -> Option<Vec<&str>> {
    if NOT_READ.iter().any(|text| filter.contains(text)) {
        return None;
    }
    let mut parts = Vec::new();
    let mut part_start = 0;
    let mut word_start = None;
    let mut depth = 0;
    let mut quote = None;
    // WHY the space at the end: it ends the last word
    for (at, letter) in filter.char_indices().chain([(filter.len(), ' ')]) {
        if let Some(open) = quote {
            // (a quote written twice ends the text and starts it again: the same)
            if letter == open {
                quote = None;
            }
            continue;
        }
        if letter.is_alphanumeric() || letter == '_' {
            word_start = word_start.or(Some(at));
            continue;
        }
        if let Some(start) = word_start.take().filter(|_| depth == 0) {
            let word = filter[start..at].to_uppercase();
            if NOT_A_LIST.contains(&word.as_str()) || is_glued_number(&word) {
                return None;
            }
            if word == "AND" {
                parts.push(filter[part_start..start].trim());
                part_start = at;
            }
        }
        match letter {
            '\'' | '"' | '`' => quote = Some(letter),
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    parts.push(filter[part_start..].trim());
    let is_whole = quote.is_none() && depth == 0 && parts.iter().all(|part| !part.is_empty());
    is_whole.then_some(parts)
}

#[cfg(test)]
mod tests {
    use super::{add_condition, and_parts};

    #[test]
    fn a_condition_is_added_once() {
        let city = "`city` = 'Ankara'";
        let year = "`year` = 2026";
        assert_eq!(add_condition("", city), city);
        assert_eq!(add_condition("  ", city), city);
        let one = add_condition(city, city);
        assert_eq!(one, city);
        let two = add_condition(&one, year);
        assert_eq!(two, "`city` = 'Ankara' AND `year` = 2026");
        assert_eq!(add_condition(&two, city), two);
        assert_eq!(add_condition(&two, year), two);
    }

    #[test]
    fn what_is_not_a_list_stays_in_parentheses() {
        for filter in [
            "a = 1 OR b = 2",
            "a = 1 xor b = 2",
            "a = 1.5OR b = 2",
            "a BETWEEN 1 AND 2",
            "CASE WHEN a AND b THEN 1 END = 1",
            "a = 1 || b = 2",
            "a = 1 && b = 2",
            "a = 'x\\' OR b = 'y'",
            "a = $$ it's $$ OR b = 2",
            "[a or b] = 1",
            "a = 1 /* OR */",
            "a = 'not closed",
            "(a = 1",
            "a = 1) AND (b = 2",
            "a = 1 AND",
        ] {
            assert_eq!(and_parts(filter), None, "{filter}");
            let added = add_condition(filter, "c = 3");
            assert_eq!(added, format!("({filter}) AND c = 3"));
        }
        // in its parentheses it is one condition of the list
        let added = add_condition("(a = 1 OR b = 2) AND c = 3", "c = 3");
        assert_eq!(added, "(a = 1 OR b = 2) AND c = 3");
        // the same condition alone is not added, though it can not be read as a list
        assert_eq!(add_condition("a = 'x\\\\'", "a = 'x\\\\'"), "a = 'x\\\\'");
    }

    #[test]
    fn the_words_in_a_text_and_in_a_name_are_not_read() {
        let filter =
            "\"salt and pepper\" = 'this OR that''s AND it' AND band = 1 and fn(a, 'b AND c') = 2";
        let parts = and_parts(filter).expect("a list");
        assert_eq!(
            parts,
            vec![
                "\"salt and pepper\" = 'this OR that''s AND it'",
                "band = 1",
                "fn(a, 'b AND c') = 2"
            ]
        );
        assert_eq!(
            and_parts("şehir = 'İzmir' AND NOT vip"),
            Some(vec!["şehir = 'İzmir'", "NOT vip"])
        );
    }
}
