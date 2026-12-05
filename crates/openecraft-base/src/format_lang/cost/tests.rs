use super::*;
use crate::format_lang::{compile, parse, Options};

fn cost(text: &str, sets: &[(&str, u64)]) -> u64 {
    let program = compile(&parse(text).unwrap(), &Options::default());
    estimate(&program, &|name| sets.iter().find(|s| s.0 == name).map_or(1, |s| s.1))
}

/// The steps a run takes, with every name reading a number.
fn steps(text: &str) -> u64 {
    use crate::format_lang::{Resolve, ResolveError, Step, Value};
    struct Any;
    impl Resolve for Any {
        fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
            Ok(Value::Num(1.0))
        }
    }
    compile(&parse(text).unwrap(), &Options::default()).run(&mut Any, 1_000_000).steps
}

#[test]
fn the_estimate_of_a_format_without_sets_is_the_steps_it_takes() {
    for text in ["a + b", "join(\", \", a, b, c)", "[a, b, c]", "let x = a\nx + x", "max(a, b) * 2", "a & \"-\" & b"] {
        assert_eq!(cost(text, &[]), steps(text), "{text}");
    }
}

#[test]
fn a_branch_costs_what_its_dearer_side_costs() {
    let cheap = cost("if a { 1 } else { 2 }", &[]);
    let dear = cost("if a { join(\",\", a, b, c, d) } else { 2 }", &[]);
    assert!(dear > cheap + 4, "{dear} against {cheap}");
    // The upper bound is the way through the dearer arm of a match too.
    let m = cost("match a { 1 => 1, 2 => join(\",\", a, b, c), _ => 0 }", &[]);
    let longest = steps("join(\",\", a, b, c)");
    assert!(m >= longest, "{m} against {longest}");
    // What a short-circuit may skip is counted.
    assert_eq!(cost("a or b", &[]), steps("a and b"));
}

#[test]
fn the_estimate_grows_with_the_size_of_the_sets_a_path_goes_through() {
    let format = "join(\", \", points.target.name, name)";
    let none = cost(format, &[]);
    let small = cost(format, &[("points", 4)]);
    let large = cost(format, &[("points", 400)]);
    assert!(none < small && small < large, "{none} {small} {large}");
    assert_eq!(large - small, 396, "one read per element");
    // Sets in a chain multiply, a name that is no set weighs nothing extra.
    assert_eq!(cost("a.b.c", &[("a", 3), ("b", 5)]), cost("a.b.c", &[]) - 1 + 15);
    assert_eq!(cost("name", &[("points", 400)]), cost("name", &[]));
}

#[test]
fn a_library_function_adds_its_cost_to_the_estimate() {
    for text in ["exp(a)", "upper(a)", "gcd(a, b)", "abs(a)", "format(a, \"0.00\")"] {
        assert_eq!(cost(text, &[]), steps(text), "{text}");
    }
    // An `on_error` is estimated with its fallback, which a run takes only when the value fails.
    assert!(cost("on_error(ln(a), 0)", &[]) >= steps("on_error(ln(a), 0)"));
    assert!(cost("exp(a)", &[]) > cost("abs(a)", &[]));
}

#[test]
fn filters_and_set_functions_are_weighted_by_the_size_of_their_sets() {
    let small = [("connection_points", 2), ("functions", 2), ("target", 2)];
    let large = [("connection_points", 40), ("functions", 30), ("target", 8)];
    for text in [
        "count(connection_points[kind = \"PE\"])",
        "filter(connection_points, kind = \"PE\")",
        "map(functions, sum(connection_points.target.cross_section))",
        "sort(connection_points, name)",
        "any(connection_points, kind = \"PE\")",
        "first(connection_points[kind = \"L\"])",
    ] {
        let (few, many) = (cost(text, &small), cost(text, &large));
        assert!(few > cost(text, &[]) && many > few * 4, "{text}: {few} {many}");
    }
    // What runs at each element is multiplied by the elements.
    let inner = cost("sum(connection_points.target.cross_section)", &large);
    let outer = cost("map(functions, sum(connection_points.target.cross_section))", &large);
    assert!(outer > inner * 30, "{outer} against {inner}");
    // Filters nest in the code of the node.
    assert!(cost("count(connection_points[count(target[kind = \"PE\"]) > 0])", &large) > cost("count(connection_points[kind = \"PE\"])", &large) * 8);
}
