// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

//! What xled refuses, and the words it uses. The catalog in `errors.md` is read from the file
//! and compared with the real messages, so an entry and its message cannot drift apart.

use xled::{exec, io, parser};

const ERRORS_MD: &str = include_str!("../errors.md");
const CSV: &str = "price,cost,status\n1,2,open\n3,4,closed\n";

/// The one message a script produces: its refusal, or its notice if it runs.
fn message(csv: &str, script: &str) -> String {
    let mut buf = io::read_str(csv, b',', true).unwrap();
    match parser::parse_program(script).and_then(|p| exec::run(&mut buf, &p)) {
        Ok(out) => out.notices.join("\n"),
        Err(e) => e.to_string(),
    }
}

/// `errors.md` wraps its examples, so only the words are compared.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn every_catalog_entry_is_what_xled_prints() {
    let (_, catalog) = ERRORS_MD.split_once("## Catalog").unwrap();
    let entries: Vec<String> = catalog.split("```").skip(1).step_by(2).map(words).collect();

    let skipped_casts: String = (1..=415)
        .map(|row| {
            if [12, 88, 415].contains(&row) {
                "x\n"
            } else {
                "1\n"
            }
        })
        .collect();
    let skipped_casts = format!("n\n{skipped_casts}");
    let cases = [
        (CSV, "sort"),
        (CSV, "and"),
        (CSV, "sum"),
        (CSV, "join"),
        (CSV, "append"),
        (CSV, "split"),
        (CSV, "unpivot"),
        ("a,status\n1,x\n2,x\n3,x\n4,x\n5,x\n", "2:4 [status] del"),
        (CSV, r#"[price],[cost] = "x""#),
        (CSV, "pivot"),
        (CSV, "upper([status]) show"),
        (&skipped_casts, "[n] = num([n])"),
        ("col\n03/04/2024\n", "[col] = date([col])"),
        ("col\n15/07/2023\n", "[col] = date([col])"),
        ("col\n2024-01-01\n", "[col] = year([col])"),
        ("col\n2024-01-01\n", "[col] = num(date([col]))"),
    ];
    for (entry, (csv, script)) in entries.iter().zip(cases) {
        assert_eq!(&words(&message(csv, script)), entry, "from `{script}`");
    }
    assert_eq!(entries.len(), cases.len(), "each entry needs a case");
}

#[track_caller]
fn refused(script: &str, expected: &str) {
    let msg = message(CSV, script);
    assert!(msg.contains(expected), "`{script}` gave: {msg:?}");
}

#[test]
fn a_command_given_the_wrong_scope_names_the_right_one() {
    refused("99 crop", "crop needs a region");
    refused("1:2 header", "header promotes exactly one row");
    refused("A1 header", "header promotes exactly one row");
    refused("A:B rename x", "rename takes exactly one column");
    refused("A1 rename x", "rename takes exactly one column");
    refused(r#"= "x""#, "assignment needs a target column");
}

#[test]
fn a_malformed_command_says_what_was_expected() {
    refused("A rename", "rename needs a new name");
    refused("A fill up", r#"fill takes an optional 'down', not "up""#);
    refused("drop rows", "drop expects 'blanks'");
    refused(
        "drop blanks all",
        r#"drop blanks takes 'rows' or 'cols', not "all""#,
    );
    refused("A1 frobnicate", "unknown command 'frobnicate'");
    refused("A del now", r#"unexpected trailing input: "now""#);
}

#[test]
fn a_malformed_pattern_says_what_is_missing() {
    refused("A s/x/y", "missing closing delimiter");
    refused("A s/x/y/q", "unknown s/// flag 'q'");
    refused("A s/x/y/99999999999999999999999", "bad s/// count flag");
    refused("A s/(/y/", "bad regex /(/");
    refused("/open", "unterminated /regex/");
    refused("[status]~open", "expected /regex/");
    refused("(A", "expected ')'");
}

#[test]
fn a_malformed_expression_says_what_was_expected() {
    refused("[x] = (1 + 2", "expected ')' in expr");
    refused("[x] = upper", "expected '(' after function upper");
    refused("[x] = left([status] 2)", "expected ',' or ')' in left()");
    refused("[x] = ", "expected a value in expr");
    refused(r#"[x] = "open"#, "unterminated string literal");
    refused("[x] = len([status)", "unterminated [name]");
    refused("[x] = nosuch(1)", "unknown function nosuch()");
}
