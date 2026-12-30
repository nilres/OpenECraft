use super::*;
use std::collections::BTreeMap;

const SUITE: &str = include_str!("suite.txt");

/// A resolver over a map; the key of a path is its names joined by `.` with `[index]`.
///
/// It also has sets of elements for the cases of the suite (`elem:` lines): an element is
/// a map of fields, a field that reads `@name` leads to the set of that name, and every
/// element visited costs one step, as a model reports it.
#[derive(Default)]
struct Names {
    values: BTreeMap<String, Value>,
    elems: Vec<BTreeMap<String, Value>>,
    sets: BTreeMap<String, Vec<u32>>,
    visited: u64,
    /// The replacement tables of the model (`table:` lines): name, then key and text.
    tables: BTreeMap<String, BTreeMap<String, String>>,
}

/// What following the steps of a path found.
enum Found {
    Value(Value),
    Elems(Vec<u32>),
}

impl Names {
    fn label(&self, e: u32) -> Value {
        self.elems[e as usize].get("name").cloned().unwrap_or_else(|| Value::Text(format!("#{e}")))
    }

    fn walk(&mut self, from: Option<u32>, steps: &[Step]) -> Result<Found, ResolveError> {
        let first = &steps[0];
        let set = match from {
            None => self.sets.get(&first.name).cloned(),
            Some(e) => match self.elems[e as usize].get(&first.name) {
                Some(Value::Text(t)) if t.starts_with('@') => self.sets.get(&t[1..]).cloned(),
                _ => None,
            },
        };
        let Some(mut elems) = set else {
            return match from {
                Some(e) if steps.len() == 1 => self.elems[e as usize].get(&first.name).cloned().map(Found::Value).ok_or(ResolveError::Unknown),
                Some(_) => Err(ResolveError::Unknown),
                None => self.values.get(&key(steps)).cloned().map(Found::Value).ok_or(ResolveError::Unknown),
            };
        };
        self.visited += elems.len() as u64;
        if let Some(Value::Num(n)) = &first.index {
            elems = elems.into_iter().nth(*n as usize - 1).into_iter().collect();
        }
        if steps.len() == 1 {
            return Ok(Found::Elems(elems));
        }
        let (mut values, mut found, mut ends_in_elems) = (Vec::new(), Vec::new(), false);
        for e in elems {
            match self.walk(Some(e), &steps[1..])? {
                Found::Value(Value::List(items)) => values.extend(items),
                Found::Value(v) => values.push(v),
                Found::Elems(more) => {
                    ends_in_elems = true;
                    found.extend(more);
                }
            }
        }
        Ok(if ends_in_elems { Found::Elems(found) } else { Found::Value(Value::List(values)) })
    }
}

fn key(steps: &[Step]) -> String {
    let parts: Vec<String> = steps
        .iter()
        .map(|s| match &s.index {
            Some(i) => format!("{}[{}]", s.name, i.text()),
            None => s.name.clone(),
        })
        .collect();
    parts.join(".")
}

impl Resolve for Names {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        match self.walk(None, steps)? {
            Found::Value(v) => Ok(v),
            Found::Elems(elems) => Ok(Value::List(elems.into_iter().map(|e| self.label(e)).collect())),
        }
    }

    fn spent(&mut self) -> u64 {
        std::mem::take(&mut self.visited)
    }

    fn replacement(&mut self, table: &str, key: &str) -> Result<Option<String>, ResolveError> {
        self.tables.get(table).map(|t| t.get(key).cloned()).ok_or(ResolveError::Unknown)
    }

    /// The dictionary of a language is the table of its code.
    fn translation(&mut self, text: &str, language: &str) -> Option<String> {
        self.tables.get(language)?.get(text).cloned()
    }

    fn members(&mut self, from: Option<Elem>, steps: &[Step]) -> Result<Option<Vec<Elem>>, ResolveError> {
        let paid = self.visited;
        match self.walk(from.map(|e| e.0), steps)? {
            Found::Elems(elems) => Ok(Some(elems.into_iter().map(Elem).collect())),
            Found::Value(_) => {
                self.visited = paid;
                Ok(None)
            }
        }
    }

    fn value_at(&mut self, at: Elem, steps: &[Step]) -> Result<Value, ResolveError> {
        if steps.is_empty() {
            return Ok(self.label(at.0));
        }
        match self.walk(Some(at.0), steps)? {
            Found::Value(v) => Ok(v),
            Found::Elems(elems) => Ok(Value::List(elems.into_iter().map(|e| self.label(e)).collect())),
        }
    }
}

pub(super) struct Case {
    pub(super) title: String,
    inputs: Vec<(String, String)>,
    /// `elem: set field = value ; field = value`: an element of a set.
    elems: Vec<(String, String)>,
    /// `table: name = key -> text ; key -> text`: a replacement table of the model.
    tables: Vec<(String, String)>,
    budget: Option<u64>,
    kind: Option<String>,
    pub(super) format: String,
    expected: String,
}

pub(super) fn cases() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let mut open: Option<Case> = None;
    for line in SUITE.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            assert!(open.is_none(), "case without an expected result before {title}");
            open = Some(Case {
                title: title.to_string(),
                inputs: Vec::new(),
                elems: Vec::new(),
                tables: Vec::new(),
                budget: None,
                kind: None,
                format: String::new(),
                expected: String::new(),
            });
            continue;
        }
        let Some(case) = open.as_mut() else { continue };
        if let Some(rest) = line.strip_prefix("=>") {
            case.expected = rest.strip_prefix(' ').unwrap_or(rest).to_string();
            out.push(open.take().unwrap());
        } else if let Some(rest) = line.strip_prefix("in: ") {
            let (name, expr) = rest.split_once(" = ").expect("in: name = expression");
            case.inputs.push((name.to_string(), expr.to_string()));
        } else if let Some(rest) = line.strip_prefix("elem: ") {
            let (set, fields) = rest.split_once(" ").expect("elem: set field = value");
            case.elems.push((set.to_string(), fields.to_string()));
        } else if let Some(rest) = line.strip_prefix("table: ") {
            let (name, entries) = rest.split_once(" = ").expect("table: name = key -> text");
            case.tables.push((name.to_string(), entries.to_string()));
        } else if let Some(rest) = line.strip_prefix("budget: ") {
            case.budget = Some(rest.parse().unwrap());
        } else if let Some(rest) = line.strip_prefix("type: ") {
            case.kind = Some(rest.to_string());
        } else {
            case.format.push_str(line);
            case.format.push('\n');
        }
    }
    assert!(open.is_none(), "the last case has no expected result");
    out
}

fn run(case: &Case, source: &str) -> Outcome {
    let mut names = names_for(case);
    let expr = parse(source).unwrap_or_else(|e| panic!("{}: {e}", case.title));
    let options = Options { budget: case.budget.unwrap_or(DEFAULT_BUDGET), ..Options::default() };
    evaluate(&expr, &mut names, &options)
}

fn check(case: &Case, outcome: &Outcome, what: &str) {
    let text = outcome.value.text();
    let want = case.expected.replace("\\n", "\n");
    match want.strip_prefix("error: ") {
        Some(part) => {
            assert!(matches!(outcome.value, Value::Error(_)), "{} {what}: expected an error, got {text:?}", case.title);
            assert!(text.contains(part), "{} {what}: {text:?} lacks {part:?}", case.title);
        }
        None => {
            assert!(!matches!(outcome.value, Value::Error(_)), "{} {what}: {text}", case.title);
            assert_eq!(text, want, "{} {what}", case.title);
        }
    }
    if let Some(kind) = &case.kind {
        assert_eq!(outcome.value.kind(), kind, "{} {what}", case.title);
    }
}

/// A case that does not parse: its text is an error from `parse` (the suite checks the message).
fn parse_error(case: &Case) -> Option<FormatError> {
    parse(&case.format).err()
}

#[test]
fn the_suite_runs() {
    let cases = cases();
    assert!(cases.len() >= 100, "{} cases", cases.len());
    for case in &cases {
        match parse_error(case) {
            Some(e) => {
                let want = case.expected.strip_prefix("error: ").unwrap_or_else(|| panic!("{}: {e}", case.title));
                assert!(e.message.contains(want), "{}: {:?} lacks {want:?}", case.title, e.message);
            }
            None => check(case, &run(case, &case.format), "tree"),
        }
    }
}

#[test]
fn printing_a_suite_format_reads_back_as_the_same_tree_and_value() {
    for case in cases() {
        let Ok(tree) = parse(&case.format) else { continue };
        let printed = print(&tree);
        let again = parse(&printed).unwrap_or_else(|e| panic!("{}: {printed}: {e}", case.title));
        assert_eq!(tree, again, "{}: {printed}", case.title);
        assert_eq!(print(&again), printed, "{}: the printer is stable", case.title);
        let (a, b) = (run(&case, &case.format), run(&case, &printed));
        assert_eq!(a, b, "{}: the printed text computes the same", case.title);
    }
}

#[test]
fn a_format_over_the_budget_gives_an_error_and_stops() {
    let mut items = String::from("[");
    for _ in 0..20_000 {
        items.push_str("1, ");
    }
    items.push(']');
    let tree = parse(&items).unwrap();
    let out = evaluate(&tree, &mut Names::default(), &Options::default());
    let Value::Error(message) = &out.value else { panic!("{:?}", out.value) };
    assert!(message.contains("10000 steps"), "{message}");
    assert_eq!(out.steps, DEFAULT_BUDGET, "it stops at the budget");
    // The next evaluation is not affected.
    let ok = evaluate(&parse("1 + 1").unwrap(), &mut Names::default(), &Options::default());
    assert_eq!((ok.value, ok.steps), (Value::Num(2.0), 3));
}

#[test]
fn golden_bits_of_power_and_square_root() {
    let bits = |source: &str| match evaluate(&parse(source).unwrap(), &mut Names::default(), &Options::default()).value {
        Value::Num(x) => x.to_bits(),
        other => panic!("{source}: {other:?}"),
    };
    // sqrt is correctly rounded; these are the bits of the IEEE results.
    assert_eq!(bits("sqrt(2)"), 0x3FF6_A09E_667F_3BCD);
    assert_eq!(bits("sqrt(3)"), 0x3FFB_B67A_E858_4CAA);
    assert_eq!(bits("sqrt(0.5)"), 0x3FE6_A09E_667F_3BCD);
    // libm's pow, the same on every platform.
    assert_eq!(bits("2 ^ 10"), 1024f64.to_bits());
    assert_eq!(bits("2 ^ 0.5"), 0x3FF6_A09E_667F_3BCD);
    assert_eq!(bits("10 ^ -2"), 0x3F84_7AE1_47AE_147B);
    assert_eq!(bits("3 ^ 0.5"), 0x3FFB_B67A_E858_4CAA);
    assert_eq!(bits("1.1 ^ 10"), 0x4004_BFFC_0C03_023E);
    assert_eq!(bits("7.5 ^ 2.5"), 0x4063_4180_C5C2_0783);
    assert_eq!(bits("1.0000001 ^ 1000000"), 0x3FF1_AEC7_B1E2_B426);
    assert_eq!(bits("2 ^ 3 ^ 2"), 512f64.to_bits());
}

#[test]
fn golden_bits_of_sine_exponential_and_logarithm() {
    let bits = |source: &str| match evaluate(&parse(source).unwrap(), &mut Names::default(), &Options::default()).value {
        Value::Num(x) => x.to_bits(),
        other => panic!("{source}: {other:?}"),
    };
    // The bits of libm, the same natively and on wasm. (The C library of a platform differs
    // in the last bit for some of them: `exp(1)` is ...5769 there and ...576A here.)
    for (source, want) in [
        ("sin(1)", 0x3FEA_ED54_8F09_0CEE),
        ("sin(0.5)", 0x3FDE_AEE8_744B_05F0),
        ("sin(100)", 0xBFE0_3425_B78C_4DB8),
        ("cos(1)", 0x3FE1_4A28_0FB5_068C),
        ("tan(1)", 0x3FF8_EB24_5CBE_E3A6),
        ("exp(1)", 0x4005_BF0A_8B14_576A),
        ("exp(0.5)", 0x3FFA_6129_8E1E_069C),
        ("exp(-10)", 0x3F07_CD79_B564_7C9A),
        ("exp(20.5)", 0x41C7_D6C4_F0BC_DD5C),
        ("ln(2)", 0x3FE6_2E42_FEFA_39EF),
        ("ln(10)", 0x4002_6BB1_BBB5_5516),
        ("ln(0.001)", 0xC01B_A18A_998F_FFA0),
        ("log(7)", 0x3FEB_0B0B_0B78_CC3F),
        ("log(5, 3)", 0x3FF7_7088_130F_D4E5),
        ("atan(2)", 0x3FF1_B6E1_92EB_BE44),
        ("asin(0.3)", 0x3FD3_8015_9E14_F6FF),
        ("atan2(1, 3)", 0x3FD4_978F_A326_9EE1),
    ] {
        assert_eq!(bits(source), want, "{source}");
        // The compiled program gives the same bits.
        let options = Options::default();
        let out = compile(&parse(source).unwrap(), &options).run(&mut Names::default(), options.budget);
        assert_eq!(out.value, Value::Num(f64::from_bits(want)), "{source} compiled");
    }
}

/// The functions of the list of block properties (properties.md) that this item builds:
/// without the functions that read the model. `function_text(page_column)` reads the model
/// and has no PR of plan 2-7 yet: it is left out here and named in the PR body.
const LISTED: &[&str] = &[
    "join", "lang", "pad", "round", "digits", "text", "hide_if", "upper", "lower", "title", "part", "left", "right", "trim", "pad_left", "pad_right", "pad_digits", "repeat",
    "length", "starts_with", "ends_with", "contains", "index_of", "split", "count_of", "format", "round_even", "round_to", "floor", "ceil", "trunc", "clamp",
    "abs", "sqrt", "exp", "ln", "log", "min", "max", "gcd", "lcm", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "deg", "rad", "nand", "nor", "xnor",
    "implies", "near", "near_percent", "like", "ilike", "is_empty", "coalesce", "default", "if", "on_error", "lookup", "step", "convert", "unit_of", "value_of",
    "date", "year", "month", "day", "weekday", "day_of_year", "days_between", "add_days", "add_months", "add_years", "sep", "filter", "map", "sort", "distinct",
    "first", "last", "nth", "any", "all", "none", "count", "sum", "avg", "median", "mode", "stddev", "distinct_count", "regex_match", "regex_find",
    "regex_find_all", "regex_replace", "regex_split", "regex_captures", "replace", "error", "address_byte", "address_bit", "address_add", "address_byte_add",
    "address_word_add", "address_next_even_byte",
];

#[test]
fn every_function_of_the_list_has_a_case_in_the_suite() {
    let known: Vec<&str> = functions().map(|f| f.name).chain(LAZY_FUNCTIONS.iter().copied()).collect();
    for name in LISTED {
        assert!(known.contains(name), "{name} is listed but not a function");
    }
    // Every function there is, listed or not, is in the suite.
    for name in &known {
        assert!(SUITE.contains(&format!("{name}(")), "the suite has no case for {name}");
    }
    // The operators and constants of the list.
    for word in ["mod", "rem", "div", " in [", "between", " xor ", "not "] {
        assert!(cases().iter().any(|c| c.format.contains(word)), "the suite has no case for {word}");
    }
    // `pi` and `e` are names: they count as a whole word only.
    for word in ["pi", "e"] {
        let used = |c: &Case| c.format.split(|ch: char| !(ch.is_alphanumeric() || ch == '_')).any(|w| w == word);
        assert!(cases().iter().any(used), "the suite has no case for {word}");
    }
}

#[test]
fn the_names_a_format_reads() {
    let tree = parse("let a = x + 1\nmatch y.z[w] { < a => q, _ => 0 } & a").unwrap();
    assert_eq!(names(&tree), ["x", "y", "w", "q"]);
}

#[test]
fn the_version_of_the_language_is_set() {
    assert_eq!(LANGUAGE_VERSION, 1);
}

/// The deepest accepted nesting parses, prints and evaluates on a one megabyte stack (the main
/// thread of Windows has one megabyte, and a debug build uses most of it).
#[cfg(not(target_family = "wasm"))]
#[test]
fn the_deepest_format_fits_a_small_stack() {
    let deep = format!("{}1{}", "(".repeat(MAX_DEPTH - 2), ")".repeat(MAX_DEPTH - 2));
    let minus = format!("{}1", "- ".repeat(MAX_DEPTH - 4));
    let chain = vec!["1"; MAX_DEPTH - 4].join(" + ");
    let handle = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            for source in [deep, minus, chain] {
                let tree = parse(&source).unwrap();
                let printed = print(&tree);
                assert_eq!(parse(&printed).unwrap(), tree);
                let out = evaluate(&tree, &mut Names::default(), &Options::default());
                assert!(!matches!(out.value, Value::Error(_)), "{:?}", out.value);
                let options = Options::default();
                let compiled = compile(&tree, &options).run(&mut Names::default(), options.budget);
                assert_eq!(compiled.value, out.value);
            }
        })
        .unwrap();
    handle.join().unwrap();
}

/// The template dialect (`formula`) reads what the old template parser read: no comments, no
/// escapes in texts, no keywords, no units.
fn template(formula: &str, pairs: &[(&str, &str)]) -> Result<String, String> {
    let values: BTreeMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    crate::formula::eval(formula, &values).map(|v| v.text())
}

#[test]
fn templates_read_two_minuses_as_two_minuses() {
    assert_eq!(template("5--3", &[]).unwrap(), "8");
    assert_eq!(template("5 -- 3", &[]).unwrap(), "8");
    assert_eq!(template("--3", &[]).unwrap(), "3");
    assert_eq!(template("1 -- 2 + 4", &[]).unwrap(), "7");
    // A format still starts a comment with them.
    assert_eq!(evaluate(&parse("5 -- 3").unwrap(), &mut Names::default(), &Options::default()).value, Value::Num(5.0));
}

#[test]
fn templates_keep_a_backslash_in_a_text() {
    assert_eq!(template("\"a\\nb\"", &[]).unwrap(), "a\\nb");
    assert_eq!(template("\"a\\nb\"", &[]).unwrap().chars().count(), 4);
    assert_eq!(template("\"a\\\" & \"b\"", &[]).unwrap(), "a\\b");
    assert_eq!(template("\"a\\\\b\"", &[]).unwrap(), "a\\\\b");
    assert_eq!(template("\"a\\tb\"", &[]).unwrap(), "a\\tb");
    let out = evaluate(&parse("\"a\\nb\"").unwrap(), &mut Names::default(), &Options::default());
    assert_eq!(out.value.text(), "a\nb", "a format reads the escape");
}

#[test]
fn templates_take_keywords_as_names() {
    for word in KEYWORDS.iter().filter(|w| **w != "_") {
        let formula = format!("{word} + 1");
        assert_eq!(template(&formula, &[(word, "41")]).unwrap(), "42", "{word}");
        assert_eq!(names_of(&formula), [word.to_string()], "{word}");
    }
    assert_eq!(template("in + div * mod - rem", &[("in", "1"), ("div", "2"), ("mod", "3"), ("rem", "4")]).unwrap(), "3");
    assert_eq!(template("empty & true & false", &[("empty", "a"), ("true", "b"), ("false", "c")]).unwrap(), "abc");
    assert_eq!(template("if(not, match, let)", &[("not", "1"), ("match", "x"), ("let", "y")]).unwrap(), "x");
    assert_eq!(template("_ & else", &[("_", "a"), ("else", "b")]).unwrap(), "ab");
    // No operator of a format: the words stay names, so two of them in a row are a mistake.
    assert!(template("a and b", &[("a", "1"), ("b", "1"), ("and", "1")]).is_err());
    assert!(template("a in b", &[("a", "1"), ("b", "1"), ("in", "1")]).is_err());
}

fn names_of(formula: &str) -> Vec<String> {
    crate::formula::names(formula)
}

#[test]
fn templates_have_no_units_blocks_or_paths() {
    for bad in ["3 A", "10A", "2.5 mm", "5 min", "1e", "2x", "a.b", "a[1]", "{1}", "[1]", "1 .. 2", "a <> b", "f(x: 1)", "let a = 1\na"] {
        let e = template(bad, &[("a", "1"), ("b", "1"), ("A", "1"), ("x", "1"), ("min", "1"), ("mm", "1")]).unwrap_err();
        assert!(e.contains("Syntax error") || e.contains("ends too early"), "{bad}: {e}");
    }
}

#[test]
fn templates_read_numbers_as_before() {
    assert_eq!(template("1. + 2", &[]).unwrap(), "3");
    assert_eq!(template(".5 + 1", &[]).unwrap(), "1.5");
    assert_eq!(template("1e3 + 1E-1", &[]).unwrap(), "1000.1");
    assert!(template("1.2.3", &[]).unwrap_err().contains("at 1.2.3"));
    assert!(template("1 2", &[]).unwrap_err().contains("at 2"));
    assert!(template("1e", &[("e", "5")]).unwrap_err().contains("at e"));
}

#[test]
fn templates_keep_their_functions_and_laziness_of_if() {
    assert_eq!(template("max(1, 2) + min(3, 4)", &[]).unwrap(), "5");
    assert_eq!(template("if(1, \"a\", \"b\")", &[]).unwrap(), "a");
    assert_eq!(template("(1 < 2) + (2 < 1)", &[]).unwrap(), "1");
    assert!(template("1 +", &[]).unwrap_err().contains("ends too early"));
}

#[test]
fn the_names_follow_the_let_variables_the_way_the_evaluator_does() {
    // `d.name` is a path of the model, whatever `d` is in a `let`.
    assert_eq!(names(&parse("let d = x\nd.name").unwrap()), ["x", "d"]);
    assert_eq!(names(&parse("let d = x\nd[1]").unwrap()), ["x", "d"]);
    assert_eq!(names(&parse("let d = x\nd & d").unwrap()), ["x"]);
}

#[test]
fn templates_read_no_constants_and_no_trailing_comma() {
    assert!(template("e + 1", &[]).unwrap_err().contains("Unknown name e"));
    assert!(template("pi", &[]).unwrap_err().contains("Unknown name pi"));
    assert_eq!(template("e + 1", &[("e", "1")]).unwrap(), "2");
    assert!(template("max(1,)", &[]).is_err());
    assert!(template("if(1, 2, nothing)", &[]).unwrap_err().contains("Unknown name nothing"));
    assert!(template("1 / 0", &[]).unwrap_err().contains("Division by zero"));
}

#[test]
fn old_template_formulas_of_any_usual_length_still_work() {
    let sum = vec!["1"; 70].join(" + ");
    assert_eq!(template(&sum, &[]).unwrap(), "70");
    let ifs = (0..70).fold(String::from("0"), |inner, _| format!("if(1, {inner}, 0)"));
    assert_eq!(template(&ifs, &[]).unwrap(), "0");
    let joined = vec!["\"a\""; 70].join(" & ");
    assert_eq!(template(&joined, &[]).unwrap().len(), 70);
}

// ------------------------------------------------------------------- the compiled form

/// What a case reads, as the case's resolver.
fn names_for(case: &Case) -> Names {
    let mut names = Names::default();
    for (name, expr) in &case.inputs {
        let v = evaluate(&parse(expr).unwrap(), &mut Names::default(), &Options::default()).value;
        names.values.insert(name.clone(), v);
    }
    for (name, entries) in &case.tables {
        let table = names.tables.entry(name.clone()).or_default();
        for entry in entries.split(" ; ").filter(|e| !e.is_empty()) {
            let (key, text) = entry.split_once(" -> ").expect("key -> text");
            table.insert(key.to_string(), text.to_string());
        }
    }
    for (set, fields) in &case.elems {
        let mut elem = BTreeMap::new();
        for field in fields.split(" ; ") {
            let (name, expr) = field.split_once(" = ").expect("field = value");
            let v = match expr.strip_prefix('@') {
                Some(_) => Value::Text(expr.to_string()),
                None => evaluate(&parse(expr).unwrap(), &mut Names::default(), &Options::default()).value,
            };
            elem.insert(name.to_string(), v);
        }
        names.sets.entry(set.clone()).or_default().push(names.elems.len() as u32);
        names.elems.push(elem);
    }
    names
}

/// Runs a case on the compiled program, with or without folding.
fn run_compiled(case: &Case, source: &str, fold: bool) -> Outcome {
    let expr = parse(source).unwrap_or_else(|e| panic!("{}: {e}", case.title));
    let options = Options { budget: case.budget.unwrap_or(DEFAULT_BUDGET), ..Options::default() };
    compile::compile_with(&expr, &options, fold).run(&mut names_for(case), options.budget)
}

/// The most the steps of the tree may be above those of the folded program on the suite
/// (the tree walks every constant node, the program holds the folded value), as
/// `tree <= folded * FOLD_RATIO + 8`. Pinned: a compiler that folds less shows here.
const FOLD_RATIO: u64 = 4;

#[test]
fn the_suite_gives_the_same_on_the_tree_and_on_the_compiled_program() {
    let (mut tree_total, mut folded_total) = (0u64, 0u64);
    for case in cases() {
        if parse_error(&case).is_some() {
            continue;
        }
        let tree = run(&case, &case.format);
        let unfolded = run_compiled(&case, &case.format, false);
        let folded = run_compiled(&case, &case.format, true);
        // Without folding the program is the tree, step for step, also where it fails.
        assert_eq!(unfolded, tree, "{}: unfolded", case.title);
        check(&case, &unfolded, "compiled");
        check(&case, &folded, "compiled, folded");
        assert_eq!((&folded.value, folded.value.kind()), (&tree.value, tree.value.kind()), "{}: folded", case.title);
        assert!(folded.steps <= tree.steps, "{}: folded {} steps, tree {}", case.title, folded.steps, tree.steps);
        assert!(tree.steps <= folded.steps * FOLD_RATIO + 8, "{}: folded {} steps, tree {}", case.title, folded.steps, tree.steps);
        tree_total += tree.steps;
        folded_total += folded.steps;
    }
    assert!(folded_total < tree_total, "folding takes work away: {folded_total} against {tree_total}");
}

#[test]
fn the_printed_suite_runs_compiled_the_same() {
    for case in cases() {
        let Ok(tree) = parse(&case.format) else { continue };
        let printed = print(&tree);
        assert_eq!(run_compiled(&case, &case.format, true).value, run_compiled(&case, &printed, true).value, "{}", case.title);
    }
}

#[test]
fn the_budget_stops_a_compiled_program_as_it_stops_the_tree() {
    let items = format!("[{}]", vec!["1"; 20_000].join(", "));
    let expr = parse(&items).unwrap();
    let options = Options::default();
    let tree = evaluate(&expr, &mut Names::default(), &options);
    let program = compile(&expr, &options).run(&mut Names::default(), DEFAULT_BUDGET);
    assert_eq!(program, tree);
    let Value::Error(message) = &program.value else { panic!("{:?}", program.value) };
    assert!(message.contains("10000 steps"), "{message}");
    assert_eq!(program.steps, DEFAULT_BUDGET);
}

#[test]
fn the_templates_run_compiled_with_the_results_they_had() {
    assert_eq!(template("1 + 2 * x", &[("x", "3")]).unwrap(), "7");
    assert!(template("if(x, 1, 1 / 0)", &[("x", "0")]).unwrap_err().contains("Division by zero"));
    assert!(template("if(x, 1, 1 / 0)", &[("x", "1")]).unwrap_err().contains("Division by zero"), "an `if` of a template computes all its values");
}
