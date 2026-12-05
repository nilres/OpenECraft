use super::*;
use crate::format_lang::parse;

fn printed(source: &str) -> String {
    print(&parse(source).unwrap_or_else(|e| panic!("{source}: {e}")))
}

/// Printing reads back as the same tree and printing again changes nothing.
fn round_trip(source: &str) {
    let tree = parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    let text = print(&tree);
    let again = parse(&text).unwrap_or_else(|e| panic!("{source} printed as {text}: {e}"));
    assert_eq!(tree, again, "{source} printed as {text}");
    assert_eq!(print(&again), text, "{source}: stable");
}

#[test]
fn only_the_brackets_that_are_needed() {
    assert_eq!(printed("(1 + 2) * 3"), "(1 + 2) * 3");
    assert_eq!(printed("1 + (2 * 3)"), "1 + 2 * 3");
    assert_eq!(printed("1 - (2 - 3)"), "1 - (2 - 3)");
    assert_eq!(printed("(1 - 2) - 3"), "1 - 2 - 3");
    assert_eq!(printed("(a or b) and c"), "(a or b) and c");
    assert_eq!(printed("(2 ^ 3) ^ 2"), "(2 ^ 3) ^ 2");
    assert_eq!(printed("2 ^ (3 ^ 2)"), "2 ^ 3 ^ 2");
    assert_eq!(printed("-2 ^ 2"), "-2 ^ 2");
    assert_eq!(printed("(-2) ^ 2"), "(-2) ^ 2");
    assert_eq!(printed("2 ^ -1"), "2 ^ -1");
    assert_eq!(printed("not (a and b)"), "not (a and b)");
    assert_eq!(printed("(a = b) = c"), "(a = b) = c");
    assert_eq!(printed("a & (b = c)"), "a & (b = c)");
    assert_eq!(printed("x != 1"), "x <> 1");
}

#[test]
fn a_minus_never_makes_a_comment() {
    assert_eq!(printed("- -x"), "- -x");
    assert_eq!(printed("1 - -2"), "1 - -2");
    round_trip("- - -x");
}

#[test]
fn texts_numbers_and_units() {
    assert_eq!(printed("\"a\\\"b\\\\c\\nd\""), "\"a\\\"b\\\\c\\nd\"");
    assert_eq!(printed("1.50"), "1.5");
    assert_eq!(printed("1e3"), "1000");
    assert_eq!(printed("0.0000001"), "0.0000001");
    assert_eq!(printed("10 A"), "10 A");
    assert_eq!(printed("2.5 mm²"), "2.5 mm2");
    assert_eq!(printed("20 °C"), "20 degC");
    assert_eq!(printed("true and empty"), "true and empty");
}

#[test]
fn blocks_and_matches_are_laid_out() {
    assert_eq!(printed("let a = 1 let b = a + 1 b"), "let a = 1\nlet b = a + 1\nb");
    assert_eq!(printed("if a {1} else if b {2} else {3}"), "if a { 1 } else if b { 2 } else { 3 }");
    assert_eq!(printed("if a { let x = 1 x }"), "if a {\n  let x = 1\n  x\n}");
    assert_eq!(
        printed("match v { < 5 V => \"a\", 5 V .. 9 V => \"b\", 1 or 2 => \"c\", _ => \"d\" }"),
        "match v {\n  < 5 V => \"a\",\n  5 V .. 9 V => \"b\",\n  1 or 2 => \"c\",\n  _ => \"d\",\n}"
    );
    assert_eq!(printed("if(a, 1, 2)"), "if(a, 1, 2)");
    assert_eq!(printed("sep(\" - \", before: 2)"), "sep(\" - \", before: 2)");
    assert_eq!(printed("x in [1, 2] and y between 1 and 2"), "x in [1, 2] and y between 1 and 2");
    assert_eq!(printed("a.b[1 + 1].c"), "a.b[1 + 1].c");
}

#[test]
fn comments_are_dropped() {
    assert_eq!(printed("1 + -- one\n2"), "1 + 2");
}

#[test]
fn round_trips() {
    for source in [
        "1 + 2 * 3 - 4 / 5",
        "a & b & c",
        "a = b and not c or d xor e",
        "x between 1 A and 2 A",
        "x in [1, 2, 3] or y in z",
        "(a + b) mod c rem d div e",
        "- (a + b) ^ - c",
        "f(g(h(1)), [2, 3], \"x\")",
        "let a = if x { 1 } else { 2 }\nlet b = {\n  let c = 3\n  c\n}\na + b",
        "match v { 1 => { let q = 2 q }, _ => if a { 1 } }",
        "if { let q = true q } { 1 } else { 2 }",
        "1 + { let q = 2 q }",
        "if a { 1 } else if b { 2 } else if c { 3 }",
        "join(\" \", a, sep(\"-\", before: 2, after: 1), b)",
        "a.b[c.d[1]].e",
        "3 in [3]",
        "10 l/min / 2 + 5 min",
        "if(a < 1, \"x\", \"y\") & if(b, 1, 2)",
        "- 1 ^ 2 ^ - 3",
        "not not a",
        "a - (b - c) - (d + e)",
        "-(a & b)",
    ] {
        round_trip(source);
    }
}

#[test]
fn a_match_arm_with_a_block_and_an_operator_round_trips() {
    round_trip("match 1 { _ => ({ let a = 1 a }) + 1 }");
    round_trip("match 1 { _ => { let a = 1 a }, 2 => { let b = 2 b } & \"x\" }");
    round_trip("({ let a = 1 a }) * 2");
}

#[test]
fn big_numbers_print_as_numbers() {
    round_trip("1e300");
    round_trip("12345678901234567890 A");
}
