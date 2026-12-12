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

/// What joins otherwise than AND and OR, or has an AND of its own: CASE WHEN a AND b
const NOT_A_LIST: [&str; 2] = ["XOR", "CASE"];
/// Read otherwise by one of the servers: $$ texts of PostgreSQL, [names] of SQLite, the OR and the := of MySQL, a
/// comment (in a text or a name they are letters)
const NOT_READ: [&str; 8] = ["\\", "$", "[", "||", "&&", ":=", "/*", "--"];

/// A number with a joining word at its end (word in capitals). WHY: MySQL reads 1.5OR as 1.5 OR
fn is_glued_number(word: &str) -> bool {
    let starts_as_number = word.starts_with(|first: char| first.is_ascii_digit());
    starts_as_number && (word.ends_with("OR") || word.ends_with("AND") || word.ends_with("BETWEEN"))
}

/// The conditions a filter joins with AND ("a = 1 AND (b = 2 OR c = 3)": two), or None when it is not such a list
fn and_parts(filter: &str) -> Option<Vec<&str>> {
    let mut groups = split_filter(filter)?;
    let parts = groups.pop()?;
    groups.is_empty().then_some(parts)
}

/// The conditions of a filter outside its parentheses: the groups an OR joins, in each the parts an AND joins ("a AND
/// b OR c": [[a, b], [c]]). None when it is not plainly that
pub(crate) fn split_filter(filter: &str) -> Option<Vec<Vec<&str>>> {
    let mut groups = Vec::new();
    let mut parts = Vec::new();
    let mut part_start = 0;
    let mut word_start = None;
    let mut depth = 0;
    let mut quote = None;
    let mut is_between = false;
    let mut letters = filter.char_indices().chain([(filter.len(), ' ')]);
    // WHY the space at the end: it ends the last word
    while let Some((at, letter)) = letters.next() {
        if let Some(open) = quote {
            // WHY: a backslash is an escape to one server and a letter to another, so where a text with \' ends is not
            // known; with another letter after it both end the text at the same place
            if letter == '\\' && matches!(letters.next(), None | Some((_, '\'' | '"' | '`'))) {
                return None;
            }
            // (a quote written twice ends the text and starts it again: the same)
            if letter == open {
                quote = None;
            }
            continue;
        }
        if NOT_READ.iter().any(|text| filter[at..].starts_with(text)) {
            return None;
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
            match word.as_str() {
                "BETWEEN" => is_between = true,
                // (the AND of a BETWEEN)
                "AND" if is_between => is_between = false,
                "AND" | "OR" => {
                    parts.push(filter[part_start..start].trim());
                    part_start = at;
                    if word == "OR" {
                        groups.push(std::mem::take(&mut parts));
                    }
                }
                _ => {}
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
    groups.push(parts);
    let is_whole = quote.is_none() && depth == 0 && !is_between;
    let has_empty = groups.iter().flatten().any(|part| part.is_empty());
    (is_whole && !has_empty).then_some(groups)
}

/// "a = 1 OR b = 2" for "(a = 1 OR b = 2)"; None when the parentheses are not around the whole ("(a) = (b)").
/// part: one of split_filter
pub(crate) fn strip_parentheses(part: &str) -> Option<&str> {
    let inner = part.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0;
    let mut quote = None;
    for letter in inner.chars() {
        match (quote, letter) {
            (Some(open), _) if letter == open => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"' | '`') => quote = Some(letter),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    Some(inner.trim())
}

#[cfg(test)]
mod tests {
    use super::{add_condition, and_parts, split_filter, strip_parentheses};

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
            "a BETWEEN 1",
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
    #[test]
    fn a_filter_is_split_at_its_or_and_its_and() {
        assert_eq!(
            split_filter("a = 1 AND b BETWEEN 1 AND 2 or (c = 3 AND d = 4) OR e = 'x -- $ [ || y'"),
            Some(vec![
                vec!["a = 1", "b BETWEEN 1 AND 2"],
                vec!["(c = 3 AND d = 4)"],
                vec!["e = 'x -- $ [ || y'"]
            ])
        );
        assert_eq!(split_filter("a = 1 OR"), None);
        // a backslash in a text: the text ends at the same place for every server, or the filter is not read
        assert_eq!(
            split_filter(r"a = E'x\\' AND b = 'y\z'"),
            Some(vec![vec![r"a = E'x\\'", r"b = 'y\z'"]])
        );
        assert_eq!(split_filter(r"a = 'x\\\' AND b = 'y'"), None);
        assert_eq!(split_filter(r"a = 1 \ 2"), None);
        // the AND of a BETWEEN joins nothing, so a new condition goes beside it
        assert_eq!(
            add_condition("a BETWEEN 1 AND 2", "c = 3"),
            "a BETWEEN 1 AND 2 AND c = 3"
        );
    }

    #[test]
    fn only_parentheses_around_the_whole_go() {
        assert_eq!(strip_parentheses("( a = ')' )"), Some("a = ')'"));
        assert_eq!(strip_parentheses("(a = 1) = (b)"), None);
        assert_eq!(strip_parentheses("a = (1)"), None);
    }
}
