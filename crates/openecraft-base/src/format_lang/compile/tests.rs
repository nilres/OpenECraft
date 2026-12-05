use super::*;
use crate::format_lang::{evaluate, parse};
use std::collections::BTreeMap;

/// A model that logs what it is asked.
#[derive(Default)]
struct Reads {
    log: Vec<String>,
    values: BTreeMap<&'static str, Value>,
}

impl Reads {
    fn seen(&self) -> Vec<&str> {
        self.log.iter().map(String::as_str).collect()
    }

    fn with(values: &[(&'static str, Value)]) -> Reads {
        Reads { log: Vec::new(), values: values.iter().cloned().collect() }
    }
}

impl Resolve for Reads {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let name = steps.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");
        self.log.push(name.clone());
        self.values.get(name.as_str()).cloned().ok_or(ResolveError::Unknown)
    }
}

fn program(text: &str) -> Program {
    compile(&parse(text).unwrap(), &Options::default())
}

fn unfolded(text: &str) -> Program {
    compile_with(&parse(text).unwrap(), &Options::default(), false)
}

fn run(p: &Program, reads: &mut Reads) -> Outcome {
    p.run(reads, DEFAULT_BUDGET)
}

#[test]
fn folding_removes_constant_work() {
    let p = program("1 + 2 * 3");
    assert_eq!(p.ops, [Op::Const(Value::Num(7.0))]);
    let (folded, plain) = (run(&p, &mut Reads::default()), run(&unfolded("1 + 2 * 3"), &mut Reads::default()));
    assert_eq!((folded.value.clone(), folded.steps, plain.steps), (Value::Num(7.0), 1, 5));
    // Functions, comparisons and units fold too.
    assert_eq!(program("max(2, 3 * 4) > 10").ops, [Op::Const(Value::Bool(true))]);
    assert_eq!(run(&program("5 V * 2"), &mut Reads::default()).value.text(), "10 V");
    assert!(matches!(program("5 V * 2").ops.as_slice(), [Op::Const(Value::Quantity { .. })]));
    // The constant part of a format with a name folds, the rest stays.
    let mixed = program("a + 2 * 3");
    assert!(mixed.ops.contains(&Op::Const(Value::Num(6.0))), "{:?}", mixed.ops);
    let mut reads = Reads::with(&[("a", Value::Num(1.0))]);
    let out = run(&mixed, &mut reads);
    assert_eq!((out.value, reads.seen()), (Value::Num(7.0), vec!["a"]));
}

#[test]
fn folding_leaves_what_fails_texts_and_lists_to_run() {
    // A failing calculation fails when it is reached, with the message of the tree.
    let tree = evaluate(&parse("1 / 0").unwrap(), &mut Reads::default(), &Options::default());
    let out = run(&program("1 / 0"), &mut Reads::default());
    assert_eq!(out, tree);
    assert!(matches!(out.value, Value::Error(_)));
    // The branch that is not taken does not fail.
    assert_eq!(run(&program("if false { 1 / 0 } else { 2 }"), &mut Reads::default()).value, Value::Num(2.0));
    // Texts and lists keep their weight: they are not folded away.
    assert!(program("\"a\" & \"b\"").ops.len() > 1);
    assert!(program("[1, 2, 3]").ops.len() > 3);
    let many = format!("[{}]", vec!["1"; 20_000].join(", "));
    let out = run(&program(&many), &mut Reads::default());
    assert!(matches!(&out.value, Value::Error(m) if m.contains("10000")), "{:?}", out.value);
    let join = format!("join(\",\", {})", vec!["1"; 6000].join(", "));
    assert!(matches!(run(&program(&join), &mut Reads::default()).value, Value::Error(_)));
}

#[test]
fn a_let_value_is_computed_once() {
    let p = program("let x = a\nx + x + x");
    let mut reads = Reads::with(&[("a", Value::Num(2.0))]);
    let out = run(&p, &mut reads);
    assert_eq!((out.value, reads.seen()), (Value::Num(6.0), vec!["a"]));
    // Nested and shadowed lets keep their own slots.
    let mut reads = Reads::with(&[("a", Value::Num(2.0)), ("b", Value::Num(10.0))]);
    let out = run(&program("let x = a\nlet y = x + b\nlet x = y * 2\nx + y"), &mut reads);
    assert_eq!((out.value, reads.seen()), (Value::Num(36.0), vec!["a", "b"]));
    // A constant let is folded into the program, its uses with it.
    let p = program("let k = 2\nk * k + 1");
    assert_eq!(p.ops, [Op::Tick, Op::Const(Value::Num(5.0))]);
    assert_eq!(p.locals, 0);
}

#[test]
fn the_compiled_program_stays_lazy() {
    let values = [("a", Value::Num(1.0)), ("boom", Value::Num(9.0)), ("e", Value::Empty)];
    for (text, expect) in [
        ("if a > 0 { 1 } else { boom }", vec!["a"]),
        ("if(a > 0, 1, boom)", vec!["a"]),
        ("a or boom", vec!["a"]),
        ("not a and boom", vec!["a"]),
        ("coalesce(a, boom)", vec!["a"]),
        ("default(a, boom)", vec!["a"]),
        ("match a { 1 => 5, _ => boom }", vec!["a"]),
        ("default(e, a)", vec!["e", "a"]),
    ] {
        let mut reads = Reads::with(&values);
        let out = run(&program(text), &mut reads);
        assert!(!matches!(out.value, Value::Error(_)), "{text}: {:?}", out.value);
        assert_eq!(reads.seen(), expect, "{text}");
    }
}

#[test]
fn a_condition_known_beforehand_leaves_one_branch() {
    let p = program("if 1 < 2 { 10 } else { a }");
    assert_eq!(p.ops, [Op::Const(Value::Num(10.0))]);
    let mut reads = Reads::default();
    assert!(matches!(run(&program("if(1 > 2, a, 5)"), &mut reads).value, Value::Num(x) if x == 5.0));
    assert!(reads.log.is_empty());
}

#[test]
fn the_budget_of_a_run_is_the_one_it_is_given() {
    let p = program("[a, a, a, a]");
    let mut reads = Reads::with(&[("a", Value::Num(1.0))]);
    let out = p.run(&mut reads, 5);
    assert!(matches!(&out.value, Value::Error(m) if m.contains("5 steps")), "{:?}", out.value);
    assert_eq!(out.steps, 5);
    assert_eq!(p.depth(), 2);
}

#[test]
fn a_template_dialect_program_computes_all_values_of_an_if() {
    let options = Options { numeric_bool: true, constants: false, lazy_if: false, ..Options::default() };
    let p = compile(&parse("if(a, 1, b)").unwrap(), &options);
    let mut reads = Reads::with(&[("a", Value::Num(1.0)), ("b", Value::Num(2.0))]);
    assert_eq!(p.run(&mut reads, DEFAULT_BUDGET).value, Value::Num(1.0));
    assert_eq!(reads.seen(), ["a", "b"]);
    let out = compile(&parse("1 < 2").unwrap(), &options).run(&mut Reads::default(), DEFAULT_BUDGET);
    assert_eq!(out.value, Value::Num(1.0));
}

#[test]
fn a_call_of_a_library_function_with_constant_values_is_folded() {
    for (source, want) in [
        ("exp(0)", Value::Num(1.0)),
        ("gcd(12, 18)", Value::Num(6.0)),
        ("sin(90 deg)", Value::Num(1.0)),
        ("year(date(2026, 12, 2))", Value::Num(2026.0)),
        ("nand(1, 1)", Value::Bool(false)),
        ("add_days(date(2026, 12, 2), 1)", Value::Date(20_790)),
    ] {
        assert_eq!(program(source).ops, [Op::Const(want)], "{source}");
    }
}

#[test]
fn a_call_that_fails_stays_code_and_a_call_with_a_name_is_not_folded() {
    assert!(program("ln(0)").len() > 1);
    assert!(program("exp(a)").len() > 1);
    assert!(program("on_error(1 / 0, 5)").len() > 1);
    // A value that cannot fail leaves the value.
    assert_eq!(program("on_error(2, 1 / 0)").ops, [Op::Const(Value::Num(2.0))]);
}

#[test]
fn on_error_runs_the_fallback_only_when_the_value_fails() {
    let p = program("on_error(b / a, b)");
    let mut reads = Reads::with(&[("a", Value::Num(0.0)), ("b", Value::Num(4.0))]);
    assert_eq!(run(&p, &mut reads).value, Value::Num(4.0));
    let mut reads = Reads::with(&[("a", Value::Num(2.0)), ("b", Value::Num(4.0))]);
    assert_eq!(run(&p, &mut reads).value, Value::Num(2.0));
}
