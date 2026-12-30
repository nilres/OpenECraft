use super::*;
use crate::eod::files;

fn number(id: u16, n: u16) -> Vec<u8> {
    [id.to_le_bytes(), n.to_le_bytes()].concat()
}

fn floats(id: u16, v: &[f64]) -> Vec<u8> {
    v.iter().fold(id.to_le_bytes().to_vec(), |mut out, x| {
        out.extend(x.to_le_bytes());
        out
    })
}

fn named(id: u16, class: u16, object: u32) -> Vec<u8> {
    [&id.to_le_bytes()[..], &class.to_le_bytes(), &object.to_le_bytes()].concat()
}

fn byte(id: u16, b: u8) -> Vec<u8> {
    [&id.to_le_bytes()[..], &[b]].concat()
}

fn symbol(name: &str, n: u16, category: u16) -> Vec<u8> {
    [&0xEB51u16.to_le_bytes()[..], name.as_bytes(), &[0], &number(0xEB52, n), &number(0xEFC5, category), &number(0xEFC6, 1)].concat()
}

#[test]
fn a_function_finds_its_symbol_variant_and_drawing() {
    let second = [&0xEDBDu16.to_le_bytes()[..], &7u16.to_le_bytes(), &floats(0xEDBE, &[0.0, 8.0]), &byte(0xEDBF, 1), &[0xFF, 0xFF]].concat();
    let turned = [named(0xED95, SYMBOL, 1), byte(0xED96, 2), floats(0xEDBE, &[4.0, 0.0]), second].concat();
    let line = [named(0xEBF1, VARIANT, 6), floats(0xEC73, &[0.0, 0.0]), floats(0xEC74, &[4.0, 8.0])].concat();
    let other = [named(0xEBF1, VARIANT, 5), floats(0xEC73, &[0.0, 0.0]), floats(0xEC74, &[1.0, 1.0])].concat();
    let tables = files(&[
        ("a.sdb/Symbol", vec![(1, SYMBOL, symbol("Lamp", 7, 100))]),
        ("a.sdb/Variant", vec![(5, VARIANT, named(0xED95, SYMBOL, 1)), (6, VARIANT, turned)]),
        ("a.sdb/Instance", vec![(8, 31, line), (9, 31, other)]),
        ("special.sdb/Symbol", vec![(1, SYMBOL, symbol("Angle", 7, 200))]),
        ("special.sdb/Variant", vec![(5, VARIANT, named(0xED95, SYMBOL, 1))]),
    ]);
    let mut l = Libraries::read(&tables, "");
    assert_eq!(l.all.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["special.sdb", "a.sdb"]);
    let lamp = |variant| SymbolRef { library: Some(3), symbol: Some(7), variant };
    l.assign([(lamp(None), (Some(100), Some(1), None))].into_iter());
    let v = l.variant(lamp(Some(2))).unwrap();
    assert_eq!((v.id, l.name(v).as_str()), (6, "Lamp"));
    assert_eq!(l.pins(v), [Pin { pos: (4.0, 0.0), direction: DOWN }, Pin { pos: (0.0, 8.0), direction: 1 }]);
    assert_eq!(l.shapes(v), [Shape::Line([(0.0, 0.0), (4.0, 8.0)])]);
    // A symbol without a connection point has one where it is placed.
    assert_eq!(l.pins(l.variant(lamp(None)).unwrap()), [Pin { pos: (0.0, 0.0), direction: DOWN }]);
    assert_eq!((l.variant(lamp(Some(3))), l.variant(SymbolRef { library: Some(4), ..lamp(None) })), (None, None));
}

#[test]
fn arcs_ellipses_curves_and_turned_rectangles() {
    let prop = |id: u16, value: Value| Prop { id, kind: Kind::Point, value };
    let arc = |axis: (f64, f64), from: f64, to: f64, ratio: f64| {
        shape(32, &[prop(0xEC8B, Value::Point(1.0, 1.0)), prop(0xEC8C, Value::Point(axis.0, axis.1)), prop(0xEC89, Value::Float(from)), prop(0xEC8A, Value::Float(to)), prop(0xEC8D, Value::Float(ratio))])
    };
    assert_eq!(arc((0.0, 0.0), 0.0, 1.0, 1.0), None);
    assert_eq!(arc((-2.0, 0.0), 0.0, 0.0, 1.0), Some(Shape::Arc { center: (1.0, 1.0), radius: 2.0, from: 0.0, to: 0.0 }));
    // The angles count from the axis: a quarter from the left goes down.
    let Some(Shape::Arc { from, to, .. }) = arc((-2.0, 0.0), 0.0, PI / 2.0, 1.0) else { panic!() };
    assert!((from - PI).abs() < 1e-9 && (to - 1.5 * PI).abs() < 1e-9);
    let Some(Shape::Path(points, true)) = arc((0.0, 2.0), 0.0, 0.0, 0.5) else { panic!() };
    let most = |of: fn(&(f64, f64)) -> f64| points.iter().map(of).fold(0.0, f64::max);
    assert!((most(|p| p.0) - 2.0).abs() < 1e-6 && (most(|p| p.1) - 3.0).abs() < 1e-6);

    let corners = [prop(0xF0D3, Value::Point(1.0, 0.0)), prop(0xF0D4, Value::Point(3.0, 1.0)), prop(0xF0D5, Value::Float(PI / 2.0))];
    let Some(Shape::Path(corners, true)) = shape(89, &corners) else { panic!() };
    assert!((corners[2].0 - 0.0).abs() < 1e-9 && (corners[2].1 - 2.0).abs() < 1e-9);

    let control: Vec<Prop> = [(0.0, 0.0), (0.0, 4.0), (4.0, 4.0), (4.0, 0.0)].map(|(x, y)| prop(0xECCD, Value::Point(x, y))).into();
    let Some(Shape::Path(points, false)) = shape(44, &control) else { panic!() };
    assert_eq!((points.len(), points[6]), (13, (2.0, 3.0)));
    assert_eq!(shape(99, &[]), None);
}
