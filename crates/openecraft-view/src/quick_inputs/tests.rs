use super::*;
use crate::criteria::Operator;
use crate::rows;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::index::Index;

fn line(property: &str, operator: Operator, value: &str) -> Criterion {
    Criterion { property: property.into(), operator, value: value.into(), ..Default::default() }
}

fn quick(property: &str, operator: Operator, value: &str) -> Criterion {
    Criterion { quick: true, ..line(property, operator, value) }
}

fn typed(of: &[(&str, &str)]) -> BTreeMap<String, String> {
    of.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
}

fn listed(filter: &str) -> usize {
    let prj = openecraft_core::sample::demo_project();
    let def = ViewDef { name: "x".into(), root: ReportRoot::Device, filter: filter.into(), ..Default::default() };
    let found = rows(&prj, &Index::build(&prj), &def).unwrap();
    assert_eq!(found.error, None, "{filter}");
    found.rows.len()
}

#[test]
fn a_quick_line_is_read_back_with_and_without_a_value() {
    for op in Operator::ALL.into_iter().filter(|o| *o != Operator::Empty) {
        for value in ["", "3"] {
            for not in [false, true] {
                for any in [false, true] {
                    let of = Criteria { lines: vec![Line::One(line("device.tag", Operator::Is, "-K*")), Line::One(Criterion { not, ..quick("device.location", op, value) })], any, off: false };
                    assert_eq!(Criteria::read(&of.expression()), Some(of.clone()), "{}", of.expression());
                    let alone = Criteria { lines: of.lines[1..].to_vec(), ..Default::default() };
                    assert_eq!(Criteria::read(&alone.expression()), Some(alone.clone()), "{}", alone.expression());
                }
            }
        }
    }
    // Two of one property stay two lines, and one switched off with a value stays off.
    let two = Criteria { lines: vec![Line::One(quick("device.tag", Operator::Is, "a")), Line::One(quick("device.tag", Operator::Is, "b"))], any: true, off: false };
    assert_eq!(Criteria::read(&two.expression()), Some(two));
    let off = Criteria { lines: vec![Line::One(Criterion { off: true, ..quick("device.tag", Operator::Is, "a") })], ..Default::default() };
    assert_eq!(Criteria::read(&off.expression()), Some(off.clone()));
    assert!(quick_inputs(&off.expression()).is_empty());
    // *is empty* has no value to type.
    let empty = Criteria { lines: vec![Line::One(quick("device.tag", Operator::Empty, ""))], ..Default::default() };
    assert_eq!(empty.expression(), "is_empty(device.tag)");
}

#[test]
fn what_is_typed_narrows_the_rows_and_an_empty_box_does_not() {
    let ones = Line::One(line("device.tag", Operator::Is, "-*1"));
    let filter = Criteria { lines: vec![ones.clone(), Line::One(quick("device.tag", Operator::Is, ""))], ..Default::default() }.expression();
    let all = listed(&Criteria { lines: vec![ones], ..Default::default() }.expression());
    assert!(all > 1);
    assert_eq!(quick_inputs(&filter).iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["device.tag"]);
    assert_eq!(listed(&filter), all, "waits for a value");
    let one = with_typed(&filter, &typed(&[("device.tag", "-K1")]));
    assert_eq!(listed(&one), 1);
    assert_eq!(listed(&with_typed(&one, &typed(&[("device.tag", " ; ")]))), all, "emptied again");
    assert_eq!(listed(&with_typed(&filter, &typed(&[("device.tag", "nothing")]))), 0);
    assert_eq!(with_typed(&filter, &typed(&[("no.such", "x")])), filter);
    assert_eq!(with_typed("count(device.parts) > 1", &typed(&[("device.tag", "x")])), "count(device.parts) > 1");
}

#[test]
fn an_empty_box_among_alternatives_lists_what_the_others_do() {
    let any = |of: Vec<Line>| Criteria { lines: of, any: true, off: false };
    let relay = Line::One(line("device.tag", Operator::Is, "-K1"));
    let filter = any(vec![relay.clone(), Line::One(quick("device.tag", Operator::Is, ""))]).expression();
    assert_eq!(listed(&filter), 1);
    assert_eq!(listed(&with_typed(&filter, &typed(&[("device.tag", "-Q1")]))), 2);
    // In a bracket, and the second of the same property by its number.
    let nested = Criteria { lines: vec![Line::One(quick("device.tag", Operator::Contains, "k")), Line::Bracket(any(vec![relay, Line::One(quick("device.tag", Operator::Is, "-Q1"))]))], ..Default::default() }.expression();
    assert_eq!(quick_inputs(&nested).iter().map(|q| (q.name.as_str(), q.line.value.as_str())).collect::<Vec<_>>(), [("device.tag", "k"), ("device.tag 2", "-Q1")]);
    assert_eq!((listed(&nested), listed(&with_typed(&nested, &typed(&[("device.tag", "")])))), (1, 2));
}
