use super::*;

/// The conversion of 3.22 PR 4a, as it was: the oracle the upgraded expressions are compared with.
fn steps(value: &str, expr: &str) -> Result<String, String> {
    let mut v = value.trim().to_string();
    for step in expr.split('|').map(str::trim).filter(|s| !s.is_empty()) {
        let (name, arg) = step.split_once(':').unwrap_or((step, ""));
        if v.is_empty() {
            continue;
        }
        v = match name.trim() {
            "trim" => v.trim().to_string(),
            "upper" => v.to_uppercase(),
            "lower" => v.to_lowercase(),
            "prefix" if v.starts_with(arg) => v,
            "prefix" => format!("{arg}{v}"),
            "suffix" if v.ends_with(arg) => v,
            "suffix" => format!("{v}{arg}"),
            "strip" => v.strip_prefix(arg).map(str::to_string).unwrap_or(v),
            "replace" => match arg.split_once('=') {
                Some((old, new)) if !old.is_empty() => v.replace(old, new),
                _ => return Err(format!("Unknown conversion: {step}")),
            },
            _ => return Err(format!("Unknown conversion: {step}")),
        };
    }
    Ok(v)
}

fn convert(value: &str, expr: &str) -> Result<String, String> {
    Conversion::parse(expr)?.apply(value)
}

#[test]
fn each_step_gives_the_value_of_its_expression() {
    let conversions = [
        "trim",
        "upper",
        "lower",
        "prefix:-",
        "suffix:.1",
        "strip:=A1",
        "replace:K=Q",
        "replace:.=,",
        "replace:a=$1",
        "replace:(x)=[y]",
        "replace:\\=/",
        "prefix:\"",
        "prefix: X",
        "suffix:é",
        "strip:+",
        "replace:*=",
        "prefix:",
        "trim|upper|prefix:-",
        "strip:=A1|replace:K=Q|suffix:.1",
        "strip:-K|prefix:-",
        "replace:K1=|suffix:x",
        "prefix:-|upper|suffix:.A|lower",
        "upper|strip:-|strip:K|prefix:Q",
        " lower | prefix:+ ",
    ];
    let values = ["", " k1 ", "-K1", "K1.1", "=A1-K1", "a.b.c", "a$b", "(x)", "\\x\\", "\"q\"", "X", " X1", "été", "+1", "*K*", "-K", "K1", "Kk1"];
    for c in conversions {
        let expr = upgrade(c).unwrap_or_else(|| panic!("{c} is upgraded"));
        assert!(format_lang::parse(&expr).is_ok(), "{c}: {expr}");
        for v in values {
            assert_eq!(convert(v, &expr), steps(v, c), "{c:?} on {v:?}: {expr}");
            assert_eq!(convert(v, c), steps(v, c), "{c:?} read as steps on {v:?}");
        }
    }
}

#[test]
fn steps_become_readable_expressions() {
    assert_eq!(upgrade("trim").as_deref(), Some("trim(value)"));
    assert_eq!(upgrade("trim|upper").as_deref(), Some("upper(trim(value))"));
    assert_eq!(upgrade("trim|upper|prefix:-").as_deref(), Some("let value = upper(trim(value)) if starts_with(value, \"-\") { value } else { \"-\" & value }"));
    assert_eq!(upgrade("replace:a.b=c").as_deref(), Some("regex_replace(value, \"a\\\\.b\", \"c\")"));
}

#[test]
fn expressions_and_other_texts_are_not_upgraded() {
    for s in ["", " | ", "upper(trim(value))", "\"-\" & value", "value", "reverse", "trim|reverse", "replace:old", "replace:=x"] {
        assert_eq!(upgrade(s), None, "{s}");
    }
}

#[test]
fn a_wrong_expression_is_refused_with_the_reason() {
    assert!(Conversion::parse("upper(value").is_err());
    assert!(Conversion::parse("reverse").unwrap_err().contains("reverse"));
    assert!(Conversion::parse("upper(name)").unwrap_err().contains("name"));
    assert!(Conversion::parse("trim|reverse").is_err());
    assert!(convert("k1", "error(\"no\")").unwrap_err().contains("no"));
}

#[test]
fn an_empty_value_stays_empty_and_none_keeps_the_value() {
    assert_eq!(convert("", "\"-\" & value").unwrap(), "");
    assert_eq!(convert("   ", "\"-\" & value").unwrap(), "");
    assert_eq!(convert(" k1 ", "").unwrap(), "k1");
    assert_eq!(convert("k1", "\"-\" & upper(value)").unwrap(), "-K1");
    assert_eq!(convert("0042", "value").unwrap(), "0042", "a number stays as it is written");
}

/// The value by the evaluator alone, without the string code.
fn evaluated(value: &str, expr: &str) -> Result<String, String> {
    let c = Conversion::parse(expr)?;
    let value = value.trim();
    match &c.0 {
        None => Ok(value.to_string()),
        Some(_) if value.is_empty() => Ok(String::new()),
        Some((program, _)) => c.evaluate(program, value),
    }
}

#[test]
fn the_string_code_gives_what_the_evaluator_gives() {
    let fast = [
        "value",
        "trim(value)",
        "upper(trim(value))",
        "lower(value)",
        "if starts_with(value, \"-\") { value } else { \"-\" & value }",
        "if is_empty(value) or ends_with(value, \".1\") { value } else { value & \".1\" }",
        "if starts_with(value, \"=A1\") { part(value, 4) } else { value }",
        "if starts_with(value, \"=A1\") { part(value, 2) } else { value }",
        "regex_replace(value, \"a\\\\.b\", \"$$1\")",
        "regex_replace(upper(value), \"K\", \"Q\")",
        "let value = upper(value) let value = if starts_with(value, \"X\") { value } else { \"X\" & value } lower(value)",
    ];
    let slow = [
        "regex_replace(value, \"\\\\d\", \"x\")",
        "regex_replace(value, \"a\", \"$1\")",
        "regex_replace(value, \"a.b\", \"c\")",
        "if starts_with(value, \"-\") { value } else { value & \"-\" }",
        "\"-\" & value",
        "let x = upper(value) x",
        "if(starts_with(value, \"-\"), value, \"-\" & value)",
        "replace(value, [[\"a\", \"b\"]])",
    ];
    let values = ["k1", " k1 ", "-K1", "K1.1", "=A1-K1", "=A1", "a.b.c", "a$b", "(x)", "\\x\\", "\"q\"", "X", "été", "+1", "*K*", "Kk1", "x".repeat(30_000).as_str()].map(str::to_string);
    for (exprs, is_fast) in [(&fast[..], true), (&slow[..], false)] {
        for e in exprs {
            assert_eq!(Conversion::parse(e).unwrap().is_fast(), is_fast, "{e}");
            for v in &values {
                assert_eq!(convert(v, e), evaluated(v, e), "{e} on {v:.20}");
            }
        }
    }
    for c in ["trim", "upper", "lower", "prefix:-", "suffix:.1", "strip:=A1", "replace:K=Q", "replace:.=,", "replace:a=$1", "replace:(x)=[y]", "replace:\\=/", "prefix:\"", "trim|upper|prefix:-", "strip:=A1|replace:K=Q|suffix:.1", "strip:-K|prefix:-", "replace:K1=|suffix:x", "prefix:-|upper|suffix:.A|lower"] {
        let expr = upgrade(c).unwrap();
        assert!(Conversion::parse(&expr).unwrap().is_fast(), "{c}: {expr}");
        for v in &values {
            assert_eq!(convert(v, &expr), evaluated(v, &expr), "{c} on {v:.20}");
        }
    }
}

#[test]
fn a_text_near_the_size_limit_goes_to_the_evaluator() {
    let big = "a".repeat(20_000);
    let e = "regex_replace(value, \"a\", \"aaaaaaaaaa\")";
    assert!(Conversion::parse(e).unwrap().is_fast());
    assert_eq!(convert(&big, e), evaluated(&big, e), "both give the error of a text too long");
    assert!(convert(&big, e).is_err());
}
