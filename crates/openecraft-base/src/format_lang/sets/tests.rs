use super::*;
use crate::format_lang::{compile, evaluate, parse, Options, Outcome, Resolve, ResolveError, DEFAULT_BUDGET};
use std::collections::BTreeMap;

/// A model of connection points with a few properties; it counts what it is asked.
#[derive(Default)]
struct Points {
    /// name, kind, size in mm² (negative: none)
    points: Vec<(&'static str, &'static str, f64)>,
    visited: u64,
    asked: Vec<String>,
}

impl Points {
    fn sample() -> Points {
        Points { points: vec![("L1", "L", 2.5), ("L2", "L", 2.5), ("PE", "PE", 4.0)], ..Default::default() }
    }

    fn field(&self, e: u32, name: &str) -> Option<Value> {
        let (n, kind, size) = self.points[e as usize];
        match name {
            "name" => Some(Value::Text(n.into())),
            "kind" => Some(Value::Text(kind.into())),
            "size" if size >= 0.0 => Some(Value::quantity(size, crate::format_lang::find_unit("mm²").unwrap())),
            "size" => Some(Value::Empty),
            _ => None,
        }
    }
}

impl Resolve for Points {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        self.asked.push(format!("path {}", steps.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".")));
        match steps {
            [s] if s.name == "points" => {
                self.visited += self.points.len() as u64;
                Ok(Value::List((0..self.points.len() as u32).map(|e| self.field(e, "name").unwrap()).collect()))
            }
            [s, f] if s.name == "points" => {
                self.visited += self.points.len() as u64;
                (0..self.points.len() as u32).map(|e| self.field(e, &f.name)).collect::<Option<Vec<_>>>().map(Value::List).ok_or(ResolveError::Unknown)
            }
            _ => Err(ResolveError::Unknown),
        }
    }

    fn spent(&mut self) -> u64 {
        std::mem::take(&mut self.visited)
    }

    fn members(&mut self, from: Option<Elem>, steps: &[Step]) -> Result<Option<Vec<Elem>>, ResolveError> {
        self.asked.push(format!("members {}", steps.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".")));
        match (from, steps) {
            (None, [s]) if s.name == "points" => {
                self.visited += self.points.len() as u64;
                Ok(Some((0..self.points.len() as u32).map(Elem).collect()))
            }
            _ => Ok(None),
        }
    }

    fn value_at(&mut self, at: Elem, steps: &[Step]) -> Result<Value, ResolveError> {
        match steps {
            [] => Ok(self.field(at.0, "name").unwrap()),
            [s] => self.field(at.0, &s.name).ok_or(ResolveError::Unknown),
            _ => Err(ResolveError::Unknown),
        }
    }
}

fn tree(source: &str, model: &mut Points) -> Outcome {
    evaluate(&parse(source).unwrap(), model, &Options::default())
}

fn compiled(source: &str, model: &mut Points) -> Outcome {
    compile(&parse(source).unwrap(), &Options::default()).run(model, DEFAULT_BUDGET)
}

fn both(source: &str) -> Outcome {
    let (a, b) = (tree(source, &mut Points::sample()), compiled(source, &mut Points::sample()));
    assert_eq!(a, b, "{source}: the compiled program takes the steps of the tree");
    a
}

#[test]
fn a_set_in_a_path_costs_a_step_for_each_element() {
    // The call, the path, one step for each of the three points.
    let out = both("count(points)");
    assert_eq!((out.value, out.steps), (Value::Num(3.0), 5));
    // A point more costs a step more.
    let mut four = Points::sample();
    four.points.push(("N", "N", -1.0));
    let more = tree("count(points)", &mut four);
    assert_eq!((more.value, more.steps), (Value::Num(4.0), 6));
}

#[test]
fn a_filter_costs_what_it_runs_at_each_element() {
    // call and path (2), 3 visits, then 3 nodes of `kind = "PE"` (comparison, name, text) at each element.
    let out = both("count(points[kind = \"PE\"])");
    assert_eq!(out.value, Value::Num(1.0));
    assert_eq!(out.steps, 2 + 3 + 3 * 3, "{out:?}");
}

#[test]
fn an_empty_set_gives_empty_aggregates_and_no_error() {
    for (source, want) in [
        ("count(points[kind = \"N\"])", Value::Num(0.0)),
        ("sum(points[kind = \"N\"].size)", Value::Num(0.0)),
        ("distinct_count(points[kind = \"N\"].size)", Value::Num(0.0)),
        ("avg(points[kind = \"N\"].size)", Value::Empty),
        ("min(points[kind = \"N\"].size)", Value::Empty),
        ("max(points[kind = \"N\"].size)", Value::Empty),
        ("median(points[kind = \"N\"].size)", Value::Empty),
        ("mode(points[kind = \"N\"].size)", Value::Empty),
        ("stddev(points[kind = \"N\"].size)", Value::Empty),
        ("first(points[kind = \"N\"])", Value::Empty),
        ("last(points[kind = \"N\"])", Value::Empty),
        ("count([])", Value::Num(0.0)),
        ("avg([])", Value::Empty),
    ] {
        assert_eq!(both(source).value, want, "{source}");
    }
}

#[test]
fn values_that_are_not_there_are_not_counted_or_summed() {
    let mut model = Points::sample();
    model.points.push(("N", "N", -1.0));
    for compiled in [false, true] {
        let run = |s: &str, m: &mut Points| if compiled { self::compiled(s, m) } else { tree(s, m) };
        assert_eq!(run("count(points.size)", &mut model).value, Value::Num(3.0));
        assert_eq!(run("sum(points.size)", &mut model).value.text(), "9 mm2");
        assert_eq!(run("avg(points.size)", &mut model).value.text(), "3 mm2");
    }
}

#[test]
fn a_model_without_sets_says_so_and_a_path_is_read_as_before() {
    struct Plain;
    impl Resolve for Plain {
        fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
            match steps {
                [s] if s.name == "a" => Ok(Value::List(vec![Value::Num(1.0), Value::Num(2.0)])),
                _ => Err(ResolveError::Unknown),
            }
        }
    }
    let options = Options::default();
    let expr = parse("sum(a) & \"/\" & count(a) & \"/\" & first(a)").unwrap();
    let tree = evaluate(&expr, &mut Plain, &options);
    assert_eq!(tree.value.text(), "3/2/1");
    assert_eq!(compile(&expr, &options).run(&mut Plain, DEFAULT_BUDGET), tree);
    // A path that is no set cannot be filtered or mapped.
    let bad = parse("count(a[x = 1])").unwrap();
    assert!(matches!(evaluate(&bad, &mut Plain, &options).value, Value::Error(m) if m.contains("does not lead to a set of objects")));
}

#[test]
fn a_set_read_asks_the_model_once_for_its_elements() {
    let mut model = Points::sample();
    tree("count(points[kind = \"L\"].name)", &mut model);
    assert_eq!(model.asked.iter().filter(|a| a.starts_with("members")).count(), 2, "{:?}", model.asked);
    assert_eq!(model.asked.iter().filter(|a| a.starts_with("path")).count(), 0, "{:?}", model.asked);
}

#[test]
fn the_budget_stops_a_set() {
    let mut big = Points { points: vec![("A", "L", 1.0); 20_000], ..Default::default() };
    for source in ["count(points)", "count(points[kind = \"L\"])", "sum(map(points, size))", "count(points.size)"] {
        for out in [tree(source, &mut big), compiled(source, &mut big)] {
            let Value::Error(m) = &out.value else { panic!("{source}: {:?}", out.value) };
            assert!(m.contains("10000 steps"), "{source}: {m}");
            assert_eq!(out.steps, DEFAULT_BUDGET, "{source}");
        }
    }
}

#[test]
fn an_element_function_stops_where_it_decides() {
    // `any` leaves at the first match: the second and third point are not looked at.
    let first = both("any(points, kind = \"L\")");
    let last = both("any(points, kind = \"PE\")");
    assert_eq!((first.value, last.value), (Value::Bool(true), Value::Bool(true)));
    assert!(first.steps < last.steps, "{} {}", first.steps, last.steps);
}

#[test]
fn which_expressions_are_filters() {
    let kind = |text: &str| match parse(text).unwrap().kind {
        Kind::Path(segs) => segs[0].index.as_deref().map(is_filter),
        other => panic!("{other:?}"),
    };
    assert_eq!(kind("a[kind = 1]"), Some(true));
    assert_eq!(kind("a[kind = 1 and size > 2]"), Some(true));
    assert_eq!(kind("a[not x]"), Some(true));
    assert_eq!(kind("a[x in [1, 2]]"), Some(true));
    assert_eq!(kind("a[x between 1 and 2]"), Some(true));
    assert_eq!(kind("a[2]"), Some(false));
    assert_eq!(kind("a[n + 1]"), Some(false));
    assert_eq!(kind("a"), None);
}

#[test]
fn the_names_of_a_filter_are_the_elements_not_the_format_s() {
    let names = |text: &str| crate::format_lang::names(&parse(text).unwrap());
    assert_eq!(names("count(points[kind = \"PE\"])"), ["points"]);
    assert_eq!(names("sum(map(filter(points, kind = k), size * factor))"), ["points"]);
    assert_eq!(names("nth(points, n)"), ["points", "n"]);
    assert_eq!(names("sort(points, size, order)"), ["points", "order"]);
    assert_eq!(names("let k = \"L\"\ncount(points[kind = k])"), ["points"]);
    let _: BTreeMap<u8, u8> = BTreeMap::new();
}

#[test]
fn the_aggregates_of_mixed_values_are_errors() {
    let mut model = Points::sample();
    let out = tree("sum([1, 2 mm²])", &mut model);
    assert!(matches!(out.value, Value::Error(_)), "{:?}", out.value);
    let out = tree("median([1 mm², 1 A])", &mut model);
    assert!(matches!(out.value, Value::Error(_)), "{:?}", out.value);
}

#[test]
fn the_template_dialect_has_no_sets() {
    // `filter` is not a function of a template formula.
    let mut model = Points::sample();
    let options = Options { numeric_bool: true, lazy_if: false, constants: false, ..Options::default() };
    let out = evaluate(&parse("filter(points, 1)").unwrap(), &mut model, &options);
    assert!(matches!(out.value, Value::Error(m) if m.contains("Unknown function")));
}
