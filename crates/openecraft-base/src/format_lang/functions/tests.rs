use super::*;
use crate::format_lang::compile::compile_with;
use crate::format_lang::{evaluate, parse, Options, Outcome, Resolve, ResolveError, Step, DEFAULT_BUDGET, KEYWORDS, LAZY_FUNCTIONS};

struct Nothing;

impl Resolve for Nothing {
    fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
        Err(ResolveError::Unknown)
    }
}

fn run(source: &str) -> Outcome {
    evaluate(&parse(source).unwrap(), &mut Nothing, &Options::default())
}

/// The compiled program without folding: it takes the steps of the tree.
fn unfolded(source: &str) -> Outcome {
    let options = Options::default();
    compile_with(&parse(source).unwrap(), &options, false).run(&mut Nothing, options.budget)
}

#[test]
fn the_names_are_unique_snake_case_and_never_a_keyword() {
    let mut names: Vec<&str> = functions().map(|f| f.name).chain(LAZY_FUNCTIONS.iter().copied()).collect();
    for n in &names {
        assert!(n.starts_with(|c: char| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{n}");
    }
    // A keyword is read as a keyword, never as the name of a call (`if` is both).
    for f in functions() {
        assert!(!KEYWORDS.contains(&f.name) || f.name == "if", "{} is a keyword", f.name);
    }
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count, "a name is taken twice");
}

#[test]
fn every_function_takes_a_sensible_number_of_values_and_costs_little_by_itself() {
    for f in functions() {
        assert!(f.least >= 1, "{}", f.name);
        assert!(f.most.is_none_or(|m| m >= f.least), "{}", f.name);
        assert!(find(f.name).is_some_and(|g| std::ptr::eq(g, f)), "{}", f.name);
        // The fixed part of a cost is known without values; a call must not outweigh its node.
        assert!((f.cost)(&[]) <= 3, "{} costs too much for its own call", f.name);
    }
}

#[test]
fn a_call_pays_its_cost_the_same_on_the_tree_and_in_the_program() {
    let base = run("abs(6)").steps;
    for (call, extra) in [("exp(6)", 2), ("gcd(6, 6)", 1), ("upper(6)", 1), ("sin(6)", 2), ("nand(6, 6)", 0)] {
        let (tree, program) = (run(call), unfolded(call));
        assert_eq!(tree, program, "{call}");
        // `abs` is free; the calls with two values have one more node.
        let nodes = if call.contains(',') { 1 } else { 0 };
        assert_eq!(tree.steps, base + extra + nodes, "{call}");
    }
}

#[test]
fn a_text_function_pays_for_the_size_of_its_values() {
    let short = run("length(\"abc\")");
    let long = run(&format!("length(\"{}\")", "x".repeat(10_000)));
    assert!(long.steps >= short.steps + 100, "{} against {}", long.steps, short.steps);
}

#[test]
fn a_wildcard_pays_for_the_product_of_the_sizes_and_stops_at_the_budget() {
    let options = Options { budget: DEFAULT_BUDGET, ..Options::default() };
    // Two texts of 40,000 characters: far more than the budget.
    let big = "a".repeat(40_000);
    let source = format!("let t = \"{big}\"\nlike(t, t & \"b\")");
    let out = evaluate(&parse(&source).unwrap(), &mut Nothing, &options);
    assert!(matches!(&out.value, Value::Error(m) if m.contains("steps")), "{}", out.value.text());
}

#[test]
fn no_function_makes_a_text_longer_than_a_value_may_be() {
    for source in ["repeat(\"abcdefghij\", 20000)", "pad(\"x\", 100001)", "pad_left(\"x\", 100000, \"ä\")", "pad_right(\"x\", 99999, \"ä\")", "left(\"abc\", 100001)"] {
        match run(source).value {
            Value::Error(m) => assert!(m.contains("longer than"), "{source}: {m}"),
            other => panic!("{source}: {other:?}"),
        }
    }
    // The longest one is fine.
    let Value::Text(t) = run("repeat(\"a\", 100000)").value else { panic!() };
    assert_eq!(t.len(), 100_000);
}

#[test]
fn the_template_dialect_keeps_the_functions_it_had() {
    let template = |f: &str| crate::formula::eval(f, &Default::default()).map(|v| v.text());
    assert_eq!(template("max(1, 2)").unwrap(), "2");
    for gone in ["upper(\"a\")", "exp(1)", "on_error(1, 2)", "date(2026, 1, 1)", "nand(1, 1)"] {
        let e = template(gone).unwrap_err();
        assert!(e.contains("Unknown function"), "{gone}: {e}");
    }
}
