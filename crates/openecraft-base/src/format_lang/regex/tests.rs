use super::*;
use crate::format_lang::{compile, evaluate, parse, Options, Outcome, Resolve, ResolveError, Step, DEFAULT_BUDGET};

struct Nothing;

impl Resolve for Nothing {
    fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
        Err(ResolveError::Unknown)
    }
}

fn run(source: &str, budget: u64) -> Outcome {
    let tree = parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    evaluate(&tree, &mut Nothing, &Options { budget, ..Options::default() })
}

fn value(source: &str) -> Value {
    run(source, DEFAULT_BUDGET).value
}

#[test]
fn the_first_limit_is_the_backtracks_of_the_steps_paid_rounded_up_to_a_power_of_two() {
    assert_eq!(start_limit(0), MIN_LIMIT);
    assert_eq!(start_limit(3), MIN_LIMIT);
    assert_eq!(start_limit(100), 8_192);
    for paid in [1u64, 2, 17, 99, 4_321, u64::MAX] {
        let limit = start_limit(paid);
        assert!(limit.is_power_of_two() && limit >= MIN_LIMIT);
    }
    assert!(start_limit(100) < start_limit(1_000));
}

#[test]
fn a_pattern_is_compiled_once_and_kept() {
    let a = compiled("^K\\d+$", "", 1024).unwrap();
    let b = compiled("^K\\d+$", "", 1024).unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    // Another flag or another limit is another pattern.
    let c = compiled("^K\\d+$", "i", 1024).unwrap();
    assert!(!Arc::ptr_eq(&a, &c));
}

#[test]
fn the_cache_is_small() {
    for i in 0..(CACHE_SIZE * 3) {
        compiled(&format!("a{i}"), "", 64).unwrap();
        assert!(cached() <= CACHE_SIZE);
    }
}

#[test]
fn a_literal_pattern_is_in_the_cache_when_the_format_is_parsed() {
    parse("regex_match(x, \"^unique-literal-\\d{3}$\")").unwrap();
    let key = Key { pattern: "^unique-literal-\\d{3}$".into(), flags: String::new(), limit: MIN_LIMIT };
    assert!(CACHE.with(|c| c.borrow().contains_key(&key)));
}

#[test]
fn a_bad_literal_pattern_is_an_error_of_the_format_at_the_pattern() {
    let source = "join(\"-\", regex_match(a, \"(b\"))";
    let e = parse(source).unwrap_err();
    assert!(e.message.contains("Invalid regular expression"), "{}", e.message);
    assert_eq!(&source[e.span.start..e.span.end], "\"(b\"");
    // Also in every other place of the tree.
    for bad in ["if(true, regex_find(a, \"[\"), 1)", "let p = regex_split(a, \"*\")\np", "match 1 { 1 => regex_replace(a, \"(?<\", \"x\") }"] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_flags_of_a_literal_are_checked_with_the_pattern() {
    assert!(parse("regex_match(a, \"a b\", \"x\")").is_ok());
    assert!(parse("regex_match(a, \"a b(\", \"x\")").is_err());
    assert!(parse("regex_match(a, \"a\", \"z\")").unwrap_err().message.contains("Unknown flag z"));
    // Flags that are computed leave the pattern alone: only the run knows them.
    assert!(parse("regex_match(a, \"a\", f)").is_ok());
    // A pattern that is computed is looked at when it runs.
    assert!(parse("regex_match(a, p)").is_ok());
}

#[test]
fn an_empty_literal_pattern_is_a_blank_not_an_error() {
    assert!(parse("regex_match(\"a\", \"\")").is_ok());
    assert_eq!(value("regex_match(\"a\", \"\")"), Value::Empty);
}

#[test]
fn a_pattern_that_backtracks_stops_at_the_steps_left() {
    let source = "regex_match(repeat(\"a\", 40) & \"c\", \"^(a|aa)+\\1$\")";
    let out = run(source, DEFAULT_BUDGET);
    assert!(matches!(&out.value, Value::Error(m) if m.contains("needs more than 10000 steps")), "{:?}", out.value);
    // The same again: the limit counts backtracks, not time.
    assert_eq!(out, run(source, DEFAULT_BUDGET));
    // The compiled program gives the same error.
    let options = Options::default();
    let program = compile(&parse(source).unwrap(), &options).run(&mut Nothing, options.budget);
    assert_eq!(program.value, out.value);
}

#[test]
fn many_calls_that_stay_under_the_limit_are_paid_for_their_backtracking() {
    // One call is cheap, a thousand of them are not: the budget error, not a slow format.
    let one = "regex_match(repeat(\"a\", 22) & \"c\", \"^(a|aa)+\\1$\")";
    assert!(matches!(run(one, DEFAULT_BUDGET).value, Value::Bool(false)), "{:?}", run(one, DEFAULT_BUDGET).value);
    let many = format!("join(\",\", {})", vec![one; 200].join(", "));
    let out = run(&many, DEFAULT_BUDGET);
    assert!(matches!(&out.value, Value::Error(m) if m.contains("needs more than 10000 steps")), "{:?}", out.value);
    assert!(out.steps <= DEFAULT_BUDGET + 1_000_000);
}

#[test]
fn a_pattern_without_backtracking_is_not_limited_by_it() {
    // Without a backreference or a look-around the linear engine runs it.
    let text = "a".repeat(5_000);
    let source = format!("regex_match(\"{text}c\", \"^(a+)+$\")");
    assert_eq!(run(&source, 1_000_000).value, Value::Bool(false));
}

#[test]
fn a_call_pays_for_its_text_pattern_and_matches() {
    let steps = |source: &str| run(source, DEFAULT_BUDGET).steps;
    let small = steps("regex_find_all(\"a a\", \"a\")");
    let more = steps("regex_find_all(\"a a a a a a\", \"a\")");
    assert!(more >= small + 4, "{small} {more}");
    let long = format!("regex_match(\"{}\", \"a\")", "a".repeat(5_000));
    assert!(steps(&long) >= 50, "{}", steps(&long));
    assert!(cost(&[Value::Text("x".repeat(10_000)), Value::Text("a".repeat(100))]) > cost(&[Value::Text("x".into()), Value::Text("a".into())]));
}

#[test]
fn the_tree_and_the_program_take_the_same_steps() {
    for source in [
        "regex_find_all(\"a1 b22 c333\", \"\\d+\")",
        "regex_replace(\"K12\", \"^(\\D+)(\\d+)$\", \"$1-$2\")",
        "regex_captures(\"abab\", \"^(ab)\\1$\")",
        "regex_split(\"a,b\", \",\")",
    ] {
        let tree = run(source, DEFAULT_BUDGET);
        let options = Options::default();
        let program = compile(&parse(source).unwrap(), &options).run(&mut Nothing, options.budget);
        assert_eq!(tree, program, "{source}");
    }
}

#[test]
fn a_replacement_never_grows_past_the_largest_value() {
    let source = "regex_replace(repeat(\"a\", 90000), \"a\", \"bbbbbbbbbb\")";
    let out = run(source, 1_000_000);
    assert!(matches!(&out.value, Value::Error(m) if m.contains("longer than")), "{:?}", out.value);
}

#[test]
fn the_names_of_the_functions_are_those_of_the_table() {
    let names: Vec<&str> = FUNCTIONS.iter().map(|f| f.name).collect();
    assert_eq!(names, ["regex_match", "regex_find", "regex_find_all", "regex_replace", "regex_split", "regex_captures"]);
    for f in FUNCTIONS {
        assert!(is_regex(f.name));
        assert!(crate::format_lang::find_function(f.name).is_some());
    }
    assert!(!is_regex("replace"));
}

#[test]
fn the_functions_have_their_arity() {
    for source in ["regex_match(\"a\")", "regex_replace(\"a\", \"a\")", "regex_find(\"a\", \"a\", \"i\", 1)"] {
        assert!(matches!(value(source), Value::Error(m) if m.contains("Wrong number")), "{source}");
    }
}
