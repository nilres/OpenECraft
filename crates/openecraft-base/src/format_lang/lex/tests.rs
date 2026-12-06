use super::*;

fn toks(source: &str) -> Vec<Tok> {
    lex(source).unwrap_or_else(|e| panic!("{source}: {e}")).into_iter().map(|t| t.tok).collect()
}

fn unit(symbol: &str) -> &'static Unit {
    find_unit(symbol).unwrap()
}

fn name(n: &str) -> Tok {
    Tok::Name(n.to_string())
}

#[test]
fn a_unit_after_a_number_is_a_quantity() {
    assert_eq!(toks("10 A"), [Tok::Quantity(10.0, unit("A"))]);
    assert_eq!(toks("10A"), [Tok::Quantity(10.0, unit("A"))]);
    assert_eq!(toks("2.5 mm²"), [Tok::Quantity(2.5, unit("mm2"))]);
    assert_eq!(toks("5 min"), [Tok::Quantity(5.0, unit("min"))]);
    assert_eq!(toks("90 deg"), [Tok::Quantity(90.0, unit("deg"))]);
    assert_eq!(toks("90 °"), [Tok::Quantity(90.0, unit("deg"))]);
    assert_eq!(toks("20 °C"), [Tok::Quantity(20.0, unit("degC"))]);
    assert_eq!(toks("1e3 A"), [Tok::Quantity(1000.0, unit("A"))]);
    assert_eq!(toks("10 l/min"), [Tok::Quantity(10.0, unit("l/min"))]);
    assert_eq!(toks("3 m3/h"), [Tok::Quantity(3.0, unit("m3/h"))]);
}

#[test]
fn a_name_is_read_when_no_unit_is_meant() {
    assert_eq!(toks("min(1, 2)")[0], name("min"));
    assert_eq!(toks("5 min(1, 2)")[..2], [Tok::Num(5.0), name("min")]);
    assert_eq!(toks("deg(x)")[0], name("deg"));
    assert_eq!(toks("5 * min"), [Tok::Num(5.0), Tok::Op("*"), name("min")]);
    assert_eq!(toks("10 Amp"), [Tok::Num(10.0), name("Amp")]);
    assert_eq!(toks("e"), [name("e")]);
    assert_eq!(toks("1e3"), [Tok::Num(1000.0)]);
    assert_eq!(toks("2e"), [Tok::Num(2.0), name("e")]);
    assert_eq!(toks("1e-3"), [Tok::Num(0.001)]);
}

#[test]
fn keywords_win_over_units() {
    assert_eq!(toks("3 in x"), [Tok::Num(3.0), name("in"), name("x")]);
    assert_eq!(toks("4 mod 3"), [Tok::Num(4.0), name("mod"), Tok::Num(3.0)]);
    assert_eq!(toks("3 and 4"), [Tok::Num(3.0), name("and"), Tok::Num(4.0)]);
}

#[test]
fn a_unit_does_not_cross_a_line() {
    assert_eq!(toks("10\nA"), [Tok::Num(10.0), name("A")]);
}

#[test]
fn operators_take_the_longest_form() {
    assert_eq!(toks("a<=b<>c!=d>=e=>f"), [
        name("a"), Tok::Op("<="), name("b"), Tok::Op("<>"), name("c"), Tok::Op("!="), name("d"), Tok::Op(">="), name("e"),
        Tok::Op("=>"), name("f"),
    ]);
    assert_eq!(toks("1..5"), [Tok::Num(1.0), Tok::Op(".."), Tok::Num(5.0)]);
    assert_eq!(toks("a.b"), [name("a"), Tok::Op("."), name("b")]);
    assert_eq!(toks(".5"), [Tok::Num(0.5)]);
}

#[test]
fn comments_end_at_the_line() {
    assert_eq!(toks("1 -- one\n+ 2"), [Tok::Num(1.0), Tok::Op("+"), Tok::Num(2.0)]);
    assert_eq!(toks("-- only"), []);
    assert_eq!(toks("\"a -- b\""), [Tok::Text("a -- b".into())]);
}

#[test]
fn text_escapes() {
    assert_eq!(toks(r#""a\"b\\c\nd\te\q""#), [Tok::Text("a\"b\\c\nd\te\\q".into())]);
}

#[test]
fn tokens_know_their_bytes() {
    let t = lex("ab + \"Ü\"").unwrap();
    let spans: Vec<(usize, usize)> = t.iter().map(|t| (t.span.start, t.span.end)).collect();
    assert_eq!(spans, [(0, 2), (3, 4), (5, 9)]);
}

#[test]
fn errors_name_the_place() {
    let e = lex("1 +\n  # 2").unwrap_err();
    assert!(e.message.contains("at #"), "{e}");
    assert_eq!(e.position("1 +\n  # 2"), (2, 3));
    let e = lex("\"open").unwrap_err();
    assert!(e.message.contains("at \""));
    assert_eq!(e.span.start, 0);
}

#[test]
fn units_are_found_by_symbol_and_alias() {
    assert_eq!(unit("kW").group, UnitGroup::Power);
    assert!(find_unit("zz").is_none());
}
