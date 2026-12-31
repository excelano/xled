// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

//! Compute-library completeness (post-0.3.0 Tier 1): the case, trim, pad, and numeric
//! functions added to `= expr`. Library-level like `slice3_compute.rs` — read an inline CSV,
//! run the program, read the computed column back. New columns append at the original width,
//! so a single `[out] = …` assign lands at column index 2 in these two-column fixtures.

use xled::{exec, io, parser, Buffer};

// A quoted field pins the leading/trailing/interior spaces regardless of CSV trim settings.
const NAMES: &str = "id,name\n1,\"  john  MCDONALD \"\n2,café\n3,o'brien\n";
const ZIPS: &str = "id,zip\n1,501\n2,12345\n3,123456\n";
// row 0: a=-3 b=5 · row 1: a=7 b=0 (the mod-by-zero row) · row 2: a=2.5 b=2
const NUMS: &str = "a,b\n-3,5\n7,0\n2.5,2\n";

fn run(csv: &str, prog: &str) -> Buffer {
    let mut buf = io::read_str(csv, b',', true).unwrap();
    let p = parser::parse_program(prog).unwrap();
    exec::run(&mut buf, &p).unwrap();
    buf
}

fn err(csv: &str, prog: &str) -> String {
    let mut buf = io::read_str(csv, b',', true).unwrap();
    let p = match parser::parse_program(prog) {
        Ok(p) => p,
        Err(e) => return e.to_string(),
    };
    exec::run(&mut buf, &p).unwrap_err().to_string()
}

fn notices(csv: &str, prog: &str) -> Vec<String> {
    let mut buf = io::read_str(csv, b',', true).unwrap();
    let p = parser::parse_program(prog).unwrap();
    exec::run(&mut buf, &p).unwrap().notices
}

// --- case folding --------------------------------------------------------

#[test]
fn upper_and_lower_are_unicode() {
    let b = run(NAMES, r"[out] = upper([name])");
    assert_eq!(b.cell(1, 2), "CAFÉ"); // the É proves it is not ASCII-only
    let b = run(NAMES, r"[out] = lower([name])");
    assert_eq!(b.cell(0, 2), "  john  mcdonald "); // spaces preserved, all lowered
}

#[test]
fn upper_matches_the_s_substitution_case_fold() {
    // The consistency guarantee behind adding these: upper() and `\U&` fold identically,
    // non-ASCII included, so a script can reach for either and never see them disagree.
    let via_fn = run(NAMES, r"[out] = upper([name])");
    let via_sub = run(NAMES, r"[name] s/.*/\U&/");
    assert_eq!(via_fn.cell(1, 2), "CAFÉ");
    assert_eq!(via_fn.cell(1, 2), via_sub.cell(1, 1));
}

#[test]
fn proper_title_cases_and_keeps_the_excel_quirk() {
    let b = run(NAMES, r"[out] = proper([name])");
    // McDonald -> Mcdonald (a non-letter resets the run; interior double space kept)
    assert_eq!(b.cell(0, 2), "  John  Mcdonald ");
    assert_eq!(b.cell(2, 2), "O'Brien"); // the apostrophe resets the run, as in Excel
}

// --- whitespace stripping ------------------------------------------------

#[test]
fn trim_strips_edges_but_not_interior() {
    let b = run(NAMES, r"[out] = trim([name])");
    assert_eq!(b.cell(0, 2), "john  MCDONALD"); // the inner double space survives
}

#[test]
fn ltrim_and_rtrim_are_one_sided() {
    let b = run(NAMES, r"[out] = ltrim([name])");
    assert_eq!(b.cell(0, 2), "john  MCDONALD "); // trailing space kept
    let b = run(NAMES, r"[out] = rtrim([name])");
    assert_eq!(b.cell(0, 2), "  john  MCDONALD"); // leading space kept
}

// --- fixed-width padding -------------------------------------------------

#[test]
fn lpad_restores_leading_zeros_and_never_truncates() {
    let b = run(ZIPS, r#"[out] = lpad([zip], 5, "0")"#);
    assert_eq!(b.cell(0, 2), "00501"); // padded up to width
    assert_eq!(b.cell(1, 2), "12345"); // already exact — unchanged
    assert_eq!(b.cell(2, 2), "123456"); // already wider — NOT truncated
}

#[test]
fn rpad_left_aligns_and_default_fill_is_space() {
    let b = run(ZIPS, r"[out] = rpad([zip], 5)");
    assert_eq!(b.cell(0, 2), "501  "); // space-padded on the right
}

#[test]
fn pad_fill_repeats_and_empty_fill_passes_through() {
    let b = run(ZIPS, r#"[out] = lpad([zip], 6, "ab")"#);
    assert_eq!(b.cell(0, 2), "aba501"); // fill repeats, cut to the 3-char deficit
    let b = run(ZIPS, r#"[out] = lpad([zip], 6, "")"#);
    assert_eq!(b.cell(0, 2), "501"); // empty fill can't pad — value unchanged
}

#[test]
fn pad_rejects_wrong_arity() {
    let e = err(ZIPS, r"[out] = lpad([zip])");
    assert!(
        e.contains("2 or 3 arguments"),
        "arity error names the shape: {e}"
    );
}

// --- numeric helpers -----------------------------------------------------

#[test]
fn abs_floor_ceil_operate_on_num_cast_values() {
    assert_eq!(run(NUMS, r"[out] = abs([a])").cell(0, 2), "3"); // |-3|
    assert_eq!(run(NUMS, r"[out] = floor([a])").cell(2, 2), "2"); // floor 2.5
    assert_eq!(run(NUMS, r"[out] = ceil([a])").cell(2, 2), "3"); // ceil 2.5
}

#[test]
fn mod_takes_the_dividend_sign_and_skips_divide_by_zero() {
    let b = run(NUMS, r"[out] = mod([a], [b])");
    assert_eq!(b.cell(0, 2), "-3"); // mod(-3, 5) follows the dividend, not Excel's +2
    assert_eq!(b.cell(2, 2), "0.5"); // mod(2.5, 2)
    assert_eq!(b.cell(1, 2), ""); // mod(7, 0): the row is skipped, the new cell stays empty
    let n = notices(NUMS, r"[out] = mod([a], [b])");
    assert_eq!(n.len(), 1);
    assert!(
        n[0].contains("skipped"),
        "the divide-by-zero row is tallied: {n:?}"
    );
}

#[test]
fn min_and_max_are_numeric_and_variadic() {
    assert_eq!(run(NUMS, r"[out] = min([a], [b])").cell(0, 2), "-3"); // min(-3, 5)
    assert_eq!(run(NUMS, r"[out] = max([a], [b])").cell(0, 2), "5"); // max(-3, 5)
                                                                     // A third (literal) arg proves variadic: max(-3, 5, 100) = 100
    assert_eq!(run(NUMS, r"[out] = max([a], [b], 100)").cell(0, 2), "100");
}

#[test]
fn min_rejects_zero_args() {
    let e = err(NUMS, r"[out] = min()");
    assert!(
        e.contains("at least one argument"),
        "arity error is explicit: {e}"
    );
}

// --- regex as a value ----------------------------------------------------
//
// `s///` can only write back into the column it reads, so a pattern that derives one column
// from another had no expression to say it in. These two close that (#18).

// A stacked org prefix, a single one, and a row with none — the shape that motivated this.
const REQ: &str =
    "src,out\nT&D/CE/SO&AT - DeAnna Ervin/Chris Bell,\nAPP - Jane Doe,\nNoPrefix Person,\n";

#[test]
fn regexreplace_writes_into_a_different_column() {
    let b = run(
        REQ,
        r#"[out] = regexreplace([src], "^(?:(?:APP|CE|SO&AT|T&D)\s*[-/\\ ]\s*)+", "")"#,
    );
    // A `+` on the alternation collapses the stacked prefixes in one pass — no loop needed.
    assert_eq!(b.cell(0, 1), "DeAnna Ervin/Chris Bell");
    assert_eq!(b.cell(1, 1), "Jane Doe");
    // No match leaves the value whole rather than emptying it.
    assert_eq!(b.cell(2, 1), "NoPrefix Person");
    // The source column is untouched — this reads, it does not rewrite.
    assert_eq!(b.cell(0, 0), "T&D/CE/SO&AT - DeAnna Ervin/Chris Bell");
}

/// The replacement is xled's own sed dialect, not the regex crate's `$1`, because it is the
/// same `Replacement` parser `s///` uses. One dialect, so the two cannot drift.
#[test]
fn regexreplace_uses_the_sed_replacement_dialect() {
    let csv = "a,b\n\"Doe, Jane\",\n";
    let b = run(
        csv,
        r#"[b] = regexreplace([a], "^(\w+), (\w+)$", "\U\1\E, \u\2")"#,
    );
    assert_eq!(b.cell(0, 1), "DOE, Jane");
    let b = run(csv, r#"[b] = regexreplace([a], "\w+", "<&>")"#);
    assert_eq!(b.cell(0, 1), "<Doe>, <Jane>");
}

/// Every match, unlike `s///` without `g`. This is the spreadsheet family's REGEXREPLACE and
/// keeps their contract, where `s///` keeps sed's.
#[test]
fn regexreplace_replaces_every_match() {
    let b = run("a,b\na-b-c,\n", r#"[b] = regexreplace([a], "-", "+")"#);
    assert_eq!(b.cell(0, 1), "a+b+c");
}

#[test]
fn regexmatch_branches_inside_if() {
    let b = run(
        REQ,
        r#"[out] = if(regexmatch([src], "/"), "multi", "single")"#,
    );
    assert_eq!(b.cell(0, 1), "multi");
    assert_eq!(b.cell(1, 1), "single");
    assert_eq!(b.cell(2, 1), "single");
}

/// The pattern is an ordinary argument, so it may be a column and vary row to row. The
/// compile cache is keyed on the pattern text for exactly this reason.
#[test]
fn the_pattern_may_come_from_a_column() {
    let b = run(
        "txt,pat,out\nfoobar,o+,\nbazzz,z+,\n",
        r#"[out] = regexreplace([txt], [pat], "-")"#,
    );
    assert_eq!(b.cell(0, 2), "f-bar");
    assert_eq!(b.cell(1, 2), "ba-");
}

/// A bad pattern is wrong on every row, so it halts rather than tallying one skip per row —
/// the same line rule 6 draws for a cast failure, on the other side of it.
#[test]
fn a_bad_pattern_halts_and_shows_the_engine_message() {
    let e = err("a,b\nx,\n", r#"[b] = regexreplace([a], "(", "y")"#);
    assert!(e.contains("bad regex"), "got: {e}");
    assert!(e.contains("regex parse error"), "got: {e}");
}

#[test]
fn regex_functions_state_their_arity() {
    let e = err("a,b\nx,\n", r#"[b] = regexreplace([a], "x")"#);
    assert!(e.contains("takes 3 argument(s), got 2"), "got: {e}");
    let e = err("a,b\nx,\n", r#"[b] = regexmatch([a])"#);
    assert!(e.contains("takes 2 argument(s), got 1"), "got: {e}");
}

// --- set membership ------------------------------------------------------

/// The two ways an alternation is silently wrong, which are why `in` exists rather than
/// being sugar. Unanchored, `APP|CAM` matches inside `APPLE` and `SCAM`; anchored, a member
/// carrying a metacharacter is compiled instead of compared, so `R+D` — the one value being
/// tested for — does not match and `RRD` does. `in` compares literals, so neither can arise.
const ORGS: &str = "org\nAPP\nAPPLE\nSCAM\nR+D\nRRD\n";

#[test]
fn membership_is_literal_not_a_pattern() {
    let b = run(ORGS, r#"[k] = in([org], "APP", "CAM", "R+D")"#);
    let got: Vec<&str> = (0..5).map(|r| b.cell(r, 1)).collect();
    assert_eq!(got, ["true", "false", "false", "true", "false"]);
}

#[test]
fn the_alternation_it_replaces_gets_both_rows_wrong() {
    // Pinned as the motivation, not as behavior to keep: regexmatch is doing what it was
    // asked. Should this ever start agreeing with `in`, the reason for `in` has changed.
    let b = run(ORGS, r#"[k] = regexmatch([org], "^(?:APP|CAM|R+D)$")"#);
    assert_eq!(b.cell(3, 1), "false", "R+D compiled as a pattern");
    assert_eq!(b.cell(4, 1), "true", "RRD matched a member nobody listed");
}

/// Comparison is `eval_cmp`'s, so `in` inherits the value model rather than inventing one:
/// numeric only when both sides are already numbers.
#[test]
fn membership_is_numeric_only_when_both_sides_are() {
    let b = run("qty\n007\n7\n", r#"[k] = in([qty], "7")"#);
    assert_eq!(b.cell(0, 1), "false", "a leading zero is not dropped");
    assert_eq!(b.cell(1, 1), "true");

    let b = run("qty\n007\n7\n", r#"[k] = in(num([qty]), 7)"#);
    assert_eq!(b.cell(0, 1), "true", "cast, both sides are numbers");
}

#[test]
fn membership_compares_dates_chronologically() {
    let b = run(
        "hired\n04/03/2024\n05/03/2024\n",
        r#"[k] = in(date([hired], "DD/MM/YYYY"), date("2024-03-04"))"#,
    );
    assert_eq!(b.cell(0, 1), "true", "same day, different layout");
    assert_eq!(b.cell(1, 1), "false");
}

/// Exact, like `[name]` addressing and for the same reason. The folded form is one visible
/// call rather than a hidden policy.
#[test]
fn membership_is_case_exact() {
    let b = run("org\napp\n", r#"[k] = in([org], "APP")"#);
    assert_eq!(b.cell(0, 1), "false");
    let b = run("org\napp\n", r#"[k] = in(upper([org]), "APP")"#);
    assert_eq!(b.cell(0, 1), "true");
}

/// An empty member is an ordinary test, not a special case — blank-handling vocabulary stays
/// with `default`/`coalesce`.
#[test]
fn an_empty_member_tests_for_a_blank_cell() {
    // A quoted empty field is a real record; a bare blank line is not a row at all.
    let b = run("org\nAPP\n\"\"\n", r#"[k] = in([org], "")"#);
    assert_eq!(b.cell(0, 1), "false");
    assert_eq!(b.cell(1, 1), "true");
}

#[test]
fn membership_against_nothing_is_a_correction() {
    let e = err(ORGS, r#"[k] = in([org])"#);
    assert!(e.contains("at least one member"), "got: {e}");
    let e = err(ORGS, r#"[k] = in()"#);
    assert!(e.contains("at least one member"), "got: {e}");
}

/// The headline use: a set as an address. Reads as a set, not as a pipe-delimited pattern.
#[test]
fn a_set_addresses_rows() {
    let mut buf = io::read_str(ORGS, b',', true).unwrap();
    let p = parser::parse_program(r#"in([org], "APP", "R+D") del"#).unwrap();
    exec::run(&mut buf, &p).unwrap();
    assert_eq!(io::serialize(&buf), "org\nAPPLE\nSCAM\nRRD\n");
}

// --- fixed: Excel's FIXED --------------------------------------------------

fn column(b: &Buffer, name: &str) -> Vec<String> {
    let c = b.name_to_col(name).unwrap();
    (0..b.nrows()).map(|r| b.cell(r, c).to_string()).collect()
}

const AMOUNTS: &str = "a\n1234.5\n3\n-1234567.891\n2.675\n-0.001\n";

#[test]
fn fixed_defaults_to_two_decimals_with_thousands_separators() {
    let b = run(AMOUNTS, "[f] = fixed([a])");
    assert_eq!(
        column(&b, "f"),
        ["1,234.50", "3.00", "-1,234,567.89", "2.68", "0.00"]
    );
}

#[test]
fn fixed_without_commas_is_plain_fixed_decimals() {
    let b = run(AMOUNTS, "[f] = fixed([a], 2, true)");
    assert_eq!(
        column(&b, "f"),
        ["1234.50", "3.00", "-1234567.89", "2.68", "0.00"]
    );
}

#[test]
fn fixed_with_negative_decimals_rounds_left_of_the_point() {
    let b = run(AMOUNTS, "[f] = fixed([a], -2)");
    assert_eq!(column(&b, "f"), ["1,200", "0", "-1,234,600", "0", "0"]);
}

#[test]
fn fixed_skips_a_value_that_is_not_a_number() {
    let n = notices("a\nx\n", "[f] = fixed([a])");
    assert_eq!(n.len(), 1, "{n:?}");
}

#[test]
fn round_never_gives_negative_zero_or_float_noise_on_large_values() {
    let b = run("a\n-0.001\n1e21\n", "[r] = round(num([a]), 2)");
    assert_eq!(column(&b, "r"), ["0", "1000000000000000000000"]);
}

// --- arithmetic ----------------------------------------------------------

#[test]
fn addition_and_subtraction_associate_left() {
    let b = run(NUMS, "[out] = num([a]) - num([b]) + 1");
    assert_eq!(b.cell(0, 2), "-7");
    assert_eq!(b.cell(1, 2), "8");
    assert_eq!(b.cell(2, 2), "1.5");
}

#[test]
fn division_by_zero_skips_the_row_and_says_so() {
    let b = run(NUMS, "[out] = num([a]) / num([b])");
    assert_eq!(b.cell(0, 2), "-0.6");
    assert_eq!(b.cell(1, 2), "");
    assert_eq!(b.cell(2, 2), "1.25");
    let n = notices(NUMS, "[out] = num([a]) / num([b])");
    assert_eq!(n.len(), 1, "{n:?}");
    assert!(n[0].contains("1 cell(s) skipped"), "{n:?}");
}

// --- slicing -------------------------------------------------------------

#[test]
fn right_counts_characters_not_bytes() {
    let b = run(NAMES, "[out] = right([name], 2)");
    assert_eq!(b.cell(1, 2), "fé");
}

#[test]
fn right_longer_than_the_text_returns_all_of_it() {
    let b = run(NAMES, "[out] = right([name], 99)");
    assert_eq!(b.cell(1, 2), "café");
}

#[test]
fn mid_starts_at_one_and_stops_at_the_end() {
    assert_eq!(run(NAMES, "[out] = mid([name], 1, 2)").cell(1, 2), "ca");
    assert_eq!(run(NAMES, "[out] = mid([name], 3, 99)").cell(1, 2), "fé");
    assert_eq!(run(NAMES, "[out] = mid([name], 9, 2)").cell(1, 2), "");
}

#[test]
fn substr_without_a_length_runs_to_the_end() {
    assert_eq!(run(NAMES, "[out] = substr([name], 2)").cell(1, 2), "afé");
    assert_eq!(run(NAMES, "[out] = substr([name], 2, 2)").cell(1, 2), "af");
}

#[test]
fn substr_refuses_a_wrong_argument_count() {
    let e = err(NAMES, "[out] = substr([name])");
    assert!(e.contains("substr() takes 2 or 3 arguments"), "{e}");
}

// --- fallbacks -----------------------------------------------------------

#[test]
fn coalesce_takes_the_first_non_empty_value() {
    let csv = "a,b\nx,y\n\"\",y\n\"\",\"\"\n";
    let b = run(csv, r#"[out] = coalesce([a], [b], "none")"#);
    assert_eq!(b.cell(0, 2), "x");
    assert_eq!(b.cell(1, 2), "y");
    assert_eq!(b.cell(2, 2), "none");
}

#[test]
fn coalesce_of_nothing_but_blanks_is_blank() {
    let b = run("a,b\n\"\",\"\"\n", "[out] = coalesce([a], [b])");
    assert_eq!(b.cell(0, 2), "");
}

// --- bool() --------------------------------------------------------------

#[test]
fn bool_reads_true_false_and_numbers_and_skips_other_text() {
    let csv = "v\n TRUE \nfalse\nyes\n";
    let b = run(csv, "[out] = bool([v])");
    assert_eq!(b.cell(0, 1), "true");
    assert_eq!(b.cell(1, 1), "false");
    assert_eq!(b.cell(2, 1), "");
    let b = run(NUMS, "[out] = bool(num([b]))");
    assert_eq!(b.cell(0, 2), "true");
    assert_eq!(b.cell(1, 2), "false");
}
