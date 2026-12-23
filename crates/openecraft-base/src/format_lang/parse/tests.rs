use super::*;

fn ok(source: &str) -> Expr {
    parse(source).unwrap_or_else(|e| panic!("{source}: {e}"))
}

fn bad(source: &str) -> FormatError {
    parse(source).unwrap_err()
}

/// The tree with every operator in brackets, to see the binding.
fn shape(e: &Expr) -> String {
    match &e.kind {
        Kind::Num(x) => format!("{x}"),
        Kind::Path(s) => s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join("."),
        Kind::Unary(Un::Neg, x) => format!("(- {})", shape(x)),
        Kind::Unary(Un::Not, x) => format!("(not {})", shape(x)),
        Kind::Binary(op, a, b) => format!("({} {} {})", shape(a), op.text(), shape(b)),
        Kind::Between(a, b, c) => format!("({} between {} {})", shape(a), shape(b), shape(c)),
        Kind::In(a, b) => format!("({} in {})", shape(a), shape(b)),
        other => format!("{other:?}"),
    }
}

#[test]
fn operators_bind_as_documented() {
    assert_eq!(shape(&ok("1 + 2 * 3")), "(1 + (2 * 3))");
    assert_eq!(shape(&ok("1 - 2 - 3")), "((1 - 2) - 3)");
    assert_eq!(shape(&ok("2 ^ 3 ^ 2")), "(2 ^ (3 ^ 2))");
    assert_eq!(shape(&ok("-2 ^ 2")), "(- (2 ^ 2))");
    assert_eq!(shape(&ok("2 * -3")), "(2 * (- 3))");
    assert_eq!(shape(&ok("a & b + c")), "(a & (b + c))");
    assert_eq!(shape(&ok("a = b & c")), "(a = (b & c))");
    assert_eq!(shape(&ok("a or b and c")), "(a or (b and c))");
    assert_eq!(shape(&ok("a xor b or c")), "((a xor b) or c)");
    assert_eq!(shape(&ok("not a = b")), "(not (a = b))");
    assert_eq!(shape(&ok("not a and b")), "((not a) and b)");
    assert_eq!(shape(&ok("a mod b * c div d rem e")), "((((a mod b) * c) div d) rem e)");
    assert_eq!(shape(&ok("x between 1 and 5 and y")), "((x between 1 5) and y)");
    assert_eq!(shape(&ok("x in a & b")), "(x in (a & b))");
    assert_eq!(shape(&ok("a <> b")), "(a <> b)");
    assert_eq!(shape(&ok("a != b")), "(a <> b)");
}

#[test]
fn comparisons_do_not_chain() {
    assert!(bad("1 < 2 < 3").message.contains("at <"));
}

#[test]
fn paths_and_calls() {
    let Kind::Path(segs) = ok("device.part.points[2].name").kind else { panic!() };
    let names: Vec<&str> = segs.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["device", "part", "points", "name"]);
    assert!(segs[2].index.is_some() && segs[1].index.is_none());
    assert_eq!((segs[0].span.start, segs[0].span.end), (0, 6));
    let Kind::Call(name, args) = ok("sep(\" - \", before: 2)").kind else { panic!() };
    assert_eq!((name.as_str(), args.len()), ("sep", 2));
    assert_eq!(args[1].name.as_deref(), Some("before"));
    assert!(matches!(ok("f()").kind, Kind::Call(_, a) if a.is_empty()));
    assert!(matches!(ok("f(1, 2,)").kind, Kind::Call(_, a) if a.len() == 2));
}

#[test]
fn if_is_a_block_or_a_call() {
    assert!(matches!(ok("if a { 1 } else { 2 }").kind, Kind::If(..)));
    assert!(matches!(ok("if (a) { 1 }").kind, Kind::If(_, _, None)));
    assert!(matches!(ok("if(a, 1, 2)").kind, Kind::Call(..)));
    let Kind::If(_, _, Some(o)) = ok("if a { 1 } else if b { 2 } else { 3 }").kind else { panic!() };
    assert!(matches!(o.kind, Kind::If(_, _, Some(_))));
    assert!(matches!(ok("if(a, 1, 2) + 3").kind, Kind::Binary(Bin::Add, ..)));
}

#[test]
fn let_and_match() {
    let Kind::Let(name, _, body) = ok("let a = 1\nlet b = 2\na + b").kind else { panic!() };
    assert_eq!(name, "a");
    assert!(matches!(body.kind, Kind::Let(..)));
    let Kind::Match(_, arms) = ok("match v { < 5 V => 1, 5 V .. 9 V => 2, 10 or 11 => 3, _ => 4, }").kind else { panic!() };
    assert_eq!(arms.len(), 4);
    assert!(matches!(arms[0].patterns[0], Pattern::Cmp(Bin::Lt, _)));
    assert!(matches!(arms[1].patterns[0], Pattern::Range(..)));
    assert_eq!(arms[2].patterns.len(), 2);
    assert!(matches!(arms[3].patterns[0], Pattern::Any));
}

#[test]
fn quantities_and_lists() {
    assert!(matches!(ok("10 A").kind, Kind::Quantity(x, _) if x == 10.0));
    assert!(matches!(ok("[1, 2, 3]").kind, Kind::List(v) if v.len() == 3));
    assert!(matches!(ok("[]").kind, Kind::List(v) if v.is_empty()));
}

#[test]
fn trees_are_equal_whatever_their_places() {
    assert_eq!(ok("1+2"), ok("1  +  2"));
    assert_eq!(ok("(1 + 2)"), ok("1 + 2"));
    assert_ne!(ok("1 + 2"), ok("1 - 2"));
}

#[test]
fn errors_carry_a_position() {
    let source = "let a = 1\nlet b = (a +\n  )";
    let e = bad(source);
    assert!(e.message.contains("at )"), "{e}");
    assert_eq!(e.position(source), (3, 3));
    let e = bad("1 +");
    assert!(e.message.contains("ends too early"));
    assert_eq!(e.span.start, 3);
    assert!(bad("1 2").message.contains("at 2"));
    assert!(bad("").message.contains("ends too early"));
    assert!(bad("if a { 1").message.contains("ends too early"));
    assert!(bad("match a { 1 => 2").message.contains("ends too early"));
    assert!(bad("let = 1\n2").message.contains("at ="));
    assert!(bad("let if = 1\n2").message.contains("at if"));
    assert!(bad("a between 1 or 2").message.contains("at or"));
    assert!(bad(")").message.contains("at )"));
}

#[test]
fn a_bad_block_is_reported_where_it_goes_wrong() {
    // Not the call form `if(...)` tried after the block: the error is the one that got furthest.
    let e = bad("if (a) { 1 +");
    assert!(e.message.contains("ends too early"), "{e}");
    assert!(bad("if(a, 1,").message.contains("ends too early"));
}

#[test]
fn nesting_is_bounded() {
    let deep = format!("{}1{}", "(".repeat(MAX_DEPTH + 10), ")".repeat(MAX_DEPTH + 10));
    assert!(bad(&deep).message.contains("nested too deeply"));
    let chain = vec!["1"; MAX_DEPTH + 10].join(" + ");
    assert!(bad(&chain).message.contains("nested too deeply"));
    let minus = format!("{}1", "- ".repeat(MAX_DEPTH + 10));
    assert!(bad(&minus).message.contains("nested too deeply"));
    let nots = format!("{}1", "not ".repeat(MAX_DEPTH + 10));
    assert!(bad(&nots).message.contains("nested too deeply"));
    let ok_chain = vec!["1"; 60].join(" + ");
    assert!(parse(&ok_chain).is_ok());
    assert!(parse(&format!("{}1{}", "(".repeat(50), ")".repeat(50))).is_ok());
}

#[test]
fn spans_cover_the_text() {
    let e = ok("a + (b * c)");
    assert_eq!((e.span.start, e.span.end), (0, 11));
}

/// The depth of a tree, counted without recursion.
fn tree_depth(e: &Expr) -> usize {
    fn children(e: &Expr) -> Vec<&Expr> {
        match &e.kind {
            Kind::Num(_) | Kind::Quantity(..) | Kind::Text(_) | Kind::Bool(_) | Kind::Empty => Vec::new(),
            Kind::Path(segs) => segs.iter().filter_map(|s| s.index.as_deref()).collect(),
            Kind::List(items) => items.iter().collect(),
            Kind::Unary(_, x) => vec![x],
            Kind::Binary(_, a, b) | Kind::In(a, b) | Kind::Let(_, a, b) => vec![a, b],
            Kind::Between(a, b, c) => vec![a, b, c],
            Kind::Call(_, args) => args.iter().map(|a| &a.value).collect(),
            Kind::If(c, t, o) => [Some(&**c), Some(&**t), o.as_deref()].into_iter().flatten().collect(),
            Kind::Match(v, arms) => {
                let mut out = vec![&**v];
                for arm in arms {
                    out.push(&arm.body);
                    for p in &arm.patterns {
                        match p {
                            Pattern::Any => {}
                            Pattern::Value(x) | Pattern::Cmp(_, x) => out.push(x),
                            Pattern::Range(a, b) => out.extend([a, b]),
                        }
                    }
                }
                out
            }
        }
    }
    let (mut deepest, mut stack) = (0, vec![(e, 1)]);
    while let Some((e, d)) = stack.pop() {
        deepest = deepest.max(d);
        stack.extend(children(e).into_iter().map(|c| (c, d + 1)));
    }
    deepest
}

#[test]
fn many_let_lines_are_bounded() {
    let lets = |n: usize| (0..n).map(|i| format!("let a{i} = 1\n")).collect::<String>() + "a0";
    assert!(parse(&lets(MAX_DEPTH - 4)).is_ok());
    assert!(bad(&lets(MAX_DEPTH + 10)).message.contains("nested too deeply"));
    // Nothing of the text can make the parser or the drop of the tree go deep.
    assert!(bad(&lets(100_000)).message.contains("nested too deeply"));
}

#[test]
fn else_if_chains_are_bounded() {
    let chain = |n: usize| format!("if a {{ 1 }}{} else {{ 2 }}", " else if a { 1 }".repeat(n));
    assert!(parse(&chain(10)).is_ok());
    assert!(bad(&chain(100_000)).message.contains("nested too deeply"));
}

#[test]
fn calls_of_if_nested_in_the_condition_parse_at_once() {
    let start = std::time::Instant::now();
    let mut source = String::from("a");
    for _ in 0..(MAX_DEPTH - 6) {
        source = format!("if({source}, b, c)");
    }
    assert!(parse(&source).is_ok());
    let mut blocks = String::from("a");
    for _ in 0..((MAX_DEPTH - 6) / 2 - 2) {
        blocks = format!("if ({blocks}) {{ b }} else {{ c }}");
    }
    assert!(parse(&blocks).is_ok());
    let mut deeper = String::from("a");
    for _ in 0..200 {
        deeper = format!("if({deeper}, b, c)");
    }
    assert!(bad(&deeper).message.contains("nested too deeply"));
    assert!(start.elapsed() < crate::timing::limit(std::time::Duration::from_secs(2)), "{:?}", start.elapsed());
}

#[test]
fn if_with_commas_in_its_parentheses_is_the_call() {
    assert!(matches!(ok("if(f(a, b), 1, 2)").kind, Kind::Call(..)));
    assert!(matches!(ok("if (f(a, b)) { 1 }").kind, Kind::If(..)));
    assert!(matches!(ok("if ([1, 2] = x) { 1 }").kind, Kind::If(..)));
}

#[test]
fn chains_inside_parentheses_keep_the_tree_shallow() {
    // Every level is a short chain at a small parser depth, but the trees add up.
    let nest = |levels: usize| {
        let mut source = String::from("1");
        for _ in 0..levels {
            source = format!("({source} + {})", vec!["1"; 20].join(" + "));
        }
        source
    };
    assert!(bad(&nest(40)).message.contains("nested too deeply"));
    assert!(tree_depth(&ok(&nest(2))) <= MAX_DEPTH);
}

#[test]
fn every_tree_the_parser_returns_is_at_most_max_depth_deep() {
    for source in [
        vec!["1"; MAX_DEPTH - 2].join(" + "),
        format!("{}1", "- ".repeat(MAX_DEPTH - 2)),
        format!("{}1{}", "(".repeat(MAX_DEPTH - 2), ")".repeat(MAX_DEPTH - 2)),
        "a ^ ".repeat(MAX_DEPTH - 3) + "a",
    ] {
        assert!(tree_depth(&ok(&source)) <= MAX_DEPTH, "{source}");
    }
}

/// Runs `f` on a thread with a stack of `kib` KiB; a stack overflow aborts the test process.
#[cfg(not(target_family = "wasm"))]
fn on_small_stack<T: Send + 'static>(kib: usize, f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(kib * 1024).spawn(f).unwrap().join().unwrap()
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn matches_nested_in_patterns_are_bounded() {
    let message = on_small_stack(1024, || parse(&"match 1 { ".repeat(100_000)).unwrap_err().message);
    assert!(message.contains("nested too deeply"), "{message}");
    let message = on_small_stack(1024, || parse(&format!("{}1", "match 1 { < ".repeat(100_000))).unwrap_err().message);
    assert!(message.contains("nested too deeply"), "{message}");
}

#[test]
fn a_match_arm_may_continue_after_a_block() {
    let e = ok("match 1 { _ => ({ let a = 1 a }) + 1 }");
    let Kind::Match(_, arms) = &e.kind else { panic!() };
    assert!(matches!(arms[0].body.kind, Kind::Binary(Bin::Add, ..)));
    assert!(matches!(ok("match 1 { _ => { let a = 1 a } + 1 }").kind, Kind::Match(..)));
    assert!(matches!(ok("match 1 { _ => { 2 } }").kind, Kind::Match(..)));
}

#[test]
fn a_number_without_a_finite_value_is_a_syntax_error() {
    assert!(bad("1e999").message.contains("at 1e999"));
    assert!(bad("1e400 A").message.contains("at 1e400"));
    assert!(parse("1e300").is_ok());
}

#[test]
fn templates_allow_a_deeper_nesting_than_formats() {
    let chain = vec!["1"; 70].join(" + ");
    assert!(parse(&chain).is_err());
    assert!(parse_dialect(&chain, Dialect::Template).is_ok());
    let ifs = (0..70).fold(String::from("0"), |inner, _| format!("if(1, {inner}, 0)"));
    assert!(parse(&ifs).is_err());
    assert!(parse_dialect(&ifs, Dialect::Template).is_ok());
    let too_deep = vec!["1"; TEMPLATE_MAX_DEPTH + 10].join(" + ");
    assert!(parse_dialect(&too_deep, Dialect::Template).unwrap_err().message.contains("nested too deeply"));
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn the_deepest_template_fits_a_small_stack() {
    use crate::format_lang::{evaluate, print, Options, Resolve, ResolveError, Step, Value};
    struct Nothing;
    impl Resolve for Nothing {
        fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
            Err(ResolveError::Unknown)
        }
    }
    let n = TEMPLATE_MAX_DEPTH - 4;
    let sources = vec![
        vec!["1"; n].join(" + "),
        format!("{}1{}", "(".repeat(n - 2), ")".repeat(n - 2)),
        format!("{}1", "- ".repeat(n - 2)),
        (0..n - 4).fold(String::from("0"), |inner, _| format!("if(1, {inner}, 0)")),
        "1 ^ ".repeat(n - 3) + "1",
    ];
    on_small_stack(1024, move || {
        for source in sources {
            let tree = parse_dialect(&source, Dialect::Template).unwrap_or_else(|e| panic!("{source:.30}: {e}"));
            let _ = print(&tree);
            let options = Options { numeric_bool: true, constants: false, lazy_if: false, ..Options::default() };
            let out = evaluate(&tree, &mut Nothing, &options);
            assert!(matches!(out.value, Value::Num(_)), "{source:.30}: {:?}", out.value);
        }
    });
}

#[test]
fn a_trailing_comma_is_no_template_call() {
    assert!(parse_dialect("max(1,)", Dialect::Template).is_err());
    assert!(parse_dialect("max(1, 2)", Dialect::Template).is_ok());
    assert!(parse("max(1,)").is_ok());
}
