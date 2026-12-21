use super::*;
use crate::format_lang::parse;
use crate::units::UnitGroup;
use std::collections::BTreeMap;

/// Names with their values; records what a format asked for.
#[derive(Default)]
struct Model {
    values: BTreeMap<String, Value>,
    asked: Vec<String>,
}

impl Model {
    fn with(pairs: &[(&str, Value)]) -> Model {
        Model { values: pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(), asked: Vec::new() }
    }
}

impl Resolve for Model {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let key: Vec<String> = steps
            .iter()
            .map(|s| match &s.index {
                Some(i) => format!("{}[{}]", s.name, i.text()),
                None => s.name.clone(),
            })
            .collect();
        let key = key.join(".");
        self.asked.push(key.clone());
        match self.values.get(&key) {
            Some(v) => Ok(v.clone()),
            None if key == "broken" => Err(ResolveError::Message("the model says no".into())),
            None => Err(ResolveError::Unknown),
        }
    }
}

fn run(source: &str) -> Outcome {
    run_with(source, &mut Model::default(), &Options::default())
}

fn run_with(source: &str, model: &mut Model, options: &Options) -> Outcome {
    evaluate(&parse(source).unwrap_or_else(|e| panic!("{source}: {e}")), model, options)
}

fn text(source: &str) -> String {
    let out = run(source);
    assert!(!matches!(out.value, Value::Error(_)), "{source}: {:?}", out.value);
    out.value.text()
}

fn error(source: &str) -> String {
    match run(source).value {
        Value::Error(e) => e,
        other => panic!("{source}: {other:?}"),
    }
}

#[test]
fn every_node_is_a_step() {
    assert_eq!(run("1 + 2").steps, 3);
    assert_eq!(run("[1, 2, 3]").steps, 1 + 3 + 3, "one for the list, one per element, one per node");
    assert_eq!(run("if(true, 1, 1 + 1 + 1)").steps, 1 + 1 + 1, "the call, the condition, the branch it needs");
    assert_eq!(run("let a = 1\na + a").steps, 1 + 1 + 3);
}

#[test]
fn the_budget_stops_the_evaluation() {
    let options = Options { budget: 5, ..Options::default() };
    let out = run_with("1 + 2 + 3 + 4", &mut Model::default(), &options);
    assert!(matches!(&out.value, Value::Error(e) if e.contains("more than 5 steps")), "{:?}", out.value);
    assert_eq!(out.steps, 5);
    let out = run_with("1 + 2 + 3", &mut Model::default(), &options);
    assert_eq!(out.value, Value::Num(6.0));
    assert_eq!(out.steps, 5);
}

#[test]
fn a_lazy_function_does_not_pay_for_what_it_skips() {
    let options = Options { budget: 4, ..Options::default() };
    let out = run_with("coalesce(1, 1 + 1 + 1 + 1 + 1 + 1)", &mut Model::default(), &options);
    assert_eq!(out.value, Value::Num(1.0));
}

#[test]
fn errors_stop_the_calculation_at_once() {
    assert!(error("1 + (1 / 0) + nothing").contains("Division by zero"));
    assert!(error("[1, 1 / 0]").contains("Division by zero"));
    assert!(error("let a = 1 / 0\n5").contains("Division by zero"));
    assert!(error("join(\",\", 1 / 0)").contains("Division by zero"));
    assert!(error("2 ^ 10000").contains("no finite result"));
}

#[test]
fn names_come_from_the_resolver_in_order_of_use() {
    let mut m = Model::with(&[("a", Value::Num(2.0)), ("b.c[1]", Value::Text("x".into()))]);
    let out = run_with("a * 3 & b.c[1 + 0]", &mut m, &Options::default());
    assert_eq!(out.value, Value::Text("6x".into()));
    assert_eq!(m.asked, ["a", "b.c[1]"]);
}

#[test]
fn a_let_variable_is_not_asked_of_the_model() {
    let mut m = Model::with(&[("a", Value::Num(2.0))]);
    let out = run_with("let a = 5\na", &mut m, &Options::default());
    assert_eq!(out.value, Value::Num(5.0));
    assert!(m.asked.is_empty());
    // After the block the name is the model's again.
    assert_eq!(run_with("(let_free)", &mut Model::with(&[("let_free", Value::Num(1.0))]), &Options::default()).value, Value::Num(1.0));
}

#[test]
fn the_model_can_refuse_a_name() {
    let out = run("broken + 1");
    assert_eq!(out.value, Value::Error("the model says no".into()));
    let mut m = Model::with(&[("bad", Value::Error("cycle".into()))]);
    assert_eq!(run_with("bad & 1", &mut m, &Options::default()).value, Value::Error("cycle".into()));
}

#[test]
fn constants_give_way_to_the_model() {
    assert_eq!(run("pi").value, Value::Num(std::f64::consts::PI));
    let mut m = Model::with(&[("e", Value::Num(1.0))]);
    assert_eq!(run_with("e", &mut m, &Options::default()).value, Value::Num(1.0));
}

#[test]
fn numeric_booleans_for_templates() {
    let options = Options { numeric_bool: true, ..Options::default() };
    let out = run_with("(1 < 2) + (2 < 1) + (not 0)", &mut Model::default(), &options);
    assert_eq!(out.value, Value::Num(2.0));
    assert_eq!(run("1 < 2").value, Value::Bool(true));
}

#[test]
fn quantities_keep_their_unit() {
    let Value::Quantity { si, group, unit } = run("2 * 500 mA").value else { panic!() };
    assert_eq!((si, group, unit.symbol), (1.0, UnitGroup::Current, "mA"));
    assert_eq!(text("1 kW + 500 W"), "1.5 kW");
    assert_eq!(text("10 A / 4"), "2.5 A");
    assert_eq!(text("7 A mod 4 A"), "3 A");
    assert!(error("10 / 5 A").contains("Cannot calculate with 10 and 5 A"));
    assert!(error("10 A ^ 2").contains("Cannot calculate with"));
    assert!(error("10 A / 0").contains("Division by zero"));
    assert_eq!(text("min(1 A, 2 A) & max(1 A, 500 mA)"), "1 A1 A");
    assert!(error("min(1 A, 2 V)").contains("Cannot calculate with"));
}

#[test]
fn the_functions_of_the_core() {
    assert_eq!(text("text(1.50)"), "1.5");
    assert_eq!(text("hide_if(\"x\", 1 = 1) & \"|\""), "|");
    assert_eq!(text("round(0.5) & round(1.5) & round(-0.4)"), "120");
    assert_eq!(text("ceil(-0.5)"), "0");
    assert!(error("text()").contains("Wrong number of values for text"));
    assert!(error("round(1, 2, 3)").contains("Wrong number of values for round"));
    assert!(error("min()").contains("Wrong number of values for min"));
    assert!(error("step(1, 2)").contains("Wrong number of values for step"));
    assert!(error("if(1, 2)").contains("Wrong number of values for if"));
    assert!(error("join()").contains("Wrong number of values for join"));
    assert!(error("join(\",\", sep())").contains("Wrong number of values for sep"));
    assert!(error("join(\",\", sep(\"a\", wrong: 1))").contains("Wrong number of values for sep"));
}

#[test]
fn the_function_names_are_unique_snake_case() {
    let mut names: Vec<&str> = crate::format_lang::functions().map(|f| f.name).chain(LAZY_FUNCTIONS.iter().copied()).collect();
    assert!(names.iter().all(|n| n.starts_with(|c: char| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')));
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count, "a name is taken twice");
}

#[test]
fn a_match_without_a_case_is_empty_and_patterns_cost_steps() {
    let out = run("match 3 { 1 => 1, 2 => 2 }");
    assert_eq!(out.value, Value::Empty);
    assert!(out.steps > 3);
}

#[test]
fn equality_of_values() {
    assert!(equals(&Value::Empty, &Value::Text(String::new())));
    assert!(!equals(&Value::Empty, &Value::Num(0.0)));
    assert!(equals(&Value::Bool(true), &Value::Num(1.0)));
    assert!(equals(&Value::List(vec![Value::Num(1.0)]), &Value::List(vec![Value::Num(1.0)])));
    assert!(!equals(&Value::List(vec![Value::Num(1.0)]), &Value::List(vec![])));
    assert!(equals(&Value::Date(5), &Value::Date(5)));
    assert_eq!(order(&Value::Date(5), &Value::Date(6)), Ok(Ordering::Less));
}

#[test]
fn math_comes_from_libm() {
    // The results are the same bits on every platform because they come from libm.
    let bits = |s: &str| match run(s).value {
        Value::Num(x) => x.to_bits(),
        other => panic!("{other:?}"),
    };
    assert_eq!(bits("7 rem 3 + 0.5"), 1.5f64.to_bits());
    assert_eq!(bits("2 ^ 0.5"), libm::pow(2.0, 0.5).to_bits());
    assert_eq!(bits("sqrt(2)"), libm::sqrt(2.0).to_bits());
    assert_eq!(bits("round(2.675, 2)"), (libm::round(2.675 * 100.0) / 100.0).to_bits());
}

#[test]
fn a_text_cannot_grow_past_the_limit() {
    // 22 doublings of ten characters would be 40 million characters.
    let mut source = String::from("let a0 = \"xxxxxxxxxx\"\n");
    for i in 1..=22 {
        source.push_str(&format!("let a{i} = a{} & a{}\n", i - 1, i - 1));
    }
    source.push_str("a22");
    let out = run(&source);
    assert!(matches!(&out.value, Value::Error(e) if e.contains("longer than")), "{:?}", out.value.kind());
    // Reading and making long texts is paid for by their length, but the limit comes first.
    assert!(out.steps < DEFAULT_BUDGET, "{}", out.steps);
}

#[test]
fn a_list_cannot_grow_past_the_limit() {
    let mut source = String::from("let a0 = [1, 2, 3]\n");
    for i in 1..=17 {
        source.push_str(&format!("let a{i} = [a{}, a{}]\n", i - 1, i - 1));
    }
    source.push_str("a17");
    let out = run(&source);
    assert!(matches!(&out.value, Value::Error(e) if e.contains("longer than")), "{:?}", out.value.kind());
}

#[test]
fn join_and_text_are_bounded_too() {
    let big = format!("\"{}\"", "x".repeat(60_000));
    for source in [format!("join(\"-\", {big}, {big})"), format!("{big} & {big}"), format!("text({big}) & {big}")] {
        let out = run(&source);
        assert!(matches!(&out.value, Value::Error(e) if e.contains("longer than")), "{:?}", out.value.kind());
    }
    assert_eq!(run(&format!("{big} & \"y\"")).value.text().len(), 60_001);
}

/// `let a0 = 1` and `doublings` lines `let aN = [aN-1, aN-1]`: a value of 2^doublings elements.
fn doubled(doublings: usize) -> String {
    let mut source = String::from("let a0 = 1\n");
    for i in 1..=doublings {
        source.push_str(&format!("let a{i} = [a{}, a{}]\n", i - 1, i - 1));
    }
    source
}

#[test]
fn values_held_at_once_are_bounded_too() {
    let big = doubled(14);
    let many = vec!["a14"; 300].join(", ");
    for tail in [format!("max({many})"), format!("[{many}]"), format!("join(\"\", {many})")] {
        let out = run(&format!("{big}{tail}"));
        assert!(
            matches!(&out.value, Value::Error(e) if e.contains("longer than") || e.contains("steps")),
            "{tail:.20}: {:?}",
            out.value.kind()
        );
        assert!(out.steps <= DEFAULT_BUDGET);
    }
    let out = run(&format!("{big}coalesce({many})"));
    assert!(!matches!(out.value, Value::Error(_)), "coalesce stops at the first value");
}

#[test]
fn copying_and_comparing_big_values_costs_steps() {
    let big = doubled(14);
    let one = run(&format!("{big}a14"));
    assert!(one.steps > 100, "reading a big value costs more than one step: {}", one.steps);
    let start = std::time::Instant::now();
    let comparisons = vec!["a14 = \"x\""; 100].join(", ");
    let out = run(&format!("{big}[{comparisons}]"));
    assert!(
        matches!(&out.value, Value::Error(e) if e.contains("steps") || e.contains("longer")),
        "{:?}",
        out.value.kind()
    );
    assert!(start.elapsed() < crate::timing::limit(std::time::Duration::from_secs(10)), "{:?}", start.elapsed());
    // A small value stays one step per node.
    assert_eq!(run("1 + 1").steps, 3);
}

#[test]
fn negative_temperatures_keep_their_unit() {
    assert_eq!(text("-5 degC"), "-5 degC");
    assert_eq!(text("abs(-5 degC)"), "5 degC");
    assert_eq!(text("-(-5 degC)"), "5 degC");
    assert_eq!(text("-40 degF"), "-40 degF");
    assert_eq!(text("-5 degC < 40 degC"), "true");
}

#[test]
fn arithmetic_on_temperatures_with_an_offset_is_in_their_own_unit() {
    assert_eq!(text("20 degC + 5 degC"), "25 degC");
    assert_eq!(text("20 degC - 5 degC"), "15 degC");
    assert_eq!(text("10 degC * 2"), "20 degC");
    assert_eq!(text("2 * 10 degC"), "20 degC");
    assert_eq!(text("20 degC / 2"), "10 degC");
    assert_eq!(text("20 degC / 5 degC"), "4");
    assert_eq!(text("20 degF + 9 degF"), "29 degF");
    assert_eq!(text("300 K + 5 degC"), "305 K");
    assert!(error("20 degC mod 3 degC").contains("Cannot calculate with"));
    assert_eq!(text("1 kW + 500 W"), "1.5 kW");
}

#[test]
fn quantities_of_one_value_in_other_units_are_equal() {
    for source in [
        "700 mA = 0.7 A",
        "2300 mA = 2.3 A",
        "690 mA = 0.69 A",
        "1150 mA = 1.15 A",
        "700 mA <= 0.7 A",
        "0.7 A between 700 mA and 700 mA",
        "700 mA in [0.7 A]",
        "match 700 mA { 0.7 A => true, _ => false }",
        "match 0.7 A { 0.7 A .. 700 mA => true, _ => false }",
        "0 degC = 273.15 K",
    ] {
        assert_eq!(text(source), "true", "{source}");
    }
    assert_eq!(text("700 mA < 0.7 A"), "false");
    assert_eq!(text("700 mA = 0.71 A"), "false");
    assert_eq!(text("1 A <> 1000 mA"), "false");
}

#[test]
fn constants_can_be_turned_off() {
    let options = Options { constants: false, ..Options::default() };
    let out = run_with("e + 1", &mut Model::default(), &options);
    assert!(matches!(&out.value, Value::Error(e) if e.contains("Unknown name e")), "{:?}", out.value);
    let out = run_with("pi", &mut Model::default(), &options);
    assert!(matches!(&out.value, Value::Error(e) if e.contains("Unknown name pi")), "{:?}", out.value);
    let mut m = Model::with(&[("e", Value::Num(2.0))]);
    assert_eq!(run_with("e", &mut m, &options).value, Value::Num(2.0));
}

#[test]
fn an_eager_if_evaluates_both_branches() {
    let eager = Options { lazy_if: false, ..Options::default() };
    let out = run_with("if(1, 2, unknown)", &mut Model::default(), &eager);
    assert!(matches!(&out.value, Value::Error(e) if e.contains("Unknown name unknown")), "{:?}", out.value);
    assert_eq!(run("if(1, 2, unknown)").value, Value::Num(2.0));
}
