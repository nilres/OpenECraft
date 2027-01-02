use super::*;
use openecraft_base::xml::parse;

fn texts_of(shapes: &[Shape]) -> Vec<(&str, Point)> {
    shapes.iter().filter_map(|s| if let Shape::Text(t) = s { Some((t.text.as_str(), (t.at.0.round(), t.at.1.round()))) } else { None }).collect()
}

#[test]
fn a_colour_code_shows_its_printed_text() {
    assert_eq!(["||&3", "||&DBL/WS", "|BN", "12", "||&A/||&B"].map(printed), ["3", "DBL/WS", "|BN", "12", "A/B"]);
}

#[test]
fn a_plc_address_has_the_german_prefix() {
    assert_eq!(plc_address("0#|#True#|#True#|#EN|T|I|L|DE|T|E#|##|#0#|#7#|#1#|#.#|#"), "E0.7");
    assert_eq!(plc_address("0#|#False#|#True#|#EN|T|IW|L|DE|T|EW#|##|#64#|#-1#|#1#|#.#|#"), "EW64");
}

#[test]
fn an_arc_runs_clockwise_from_its_start() {
    let e = parse(r#"<SL><kreis cx="1" cy="2" r="3" as="0" ag="90"/><kreis cx="1" cy="2" r="3" type="KreisH" qd="6"/><odd/></SL>"#).unwrap();
    let mut counts = Counts::new();
    let arc = |from, to| Shape::Arc { center: (1.0, 2.0), radius: 3.0, from, to };
    assert_eq!(symbol_shapes(&e, &mut counts), [arc(-90.0, 0.0), arc(-270.0, -90.0)]);
    assert_eq!(counts, Counts::from([("odd".to_owned(), 1)]));
}

#[test]
fn the_bits_of_an_alignment_name_side_and_height() {
    use {Height::*, Side::*};
    let cases = [(0, Left, Top), (2, Right, Top), (8, Left, Height::Bottom), (16, Left, Height::Middle), (18, Right, Height::Middle), (26, Right, Baseline), (30, Side::Middle, Baseline)];
    for (bits, side, height) in cases {
        assert_eq!(anchor(bits), (side, height), "{bits}");
    }
}

#[test]
fn a_half_circle_is_the_half_its_number_names() {
    for (qd, side) in [("3", (1.0, -1.0)), ("6", (-2.0, 2.0)), ("9", (4.0, 2.0)), ("12", (1.0, 5.0))] {
        let e = parse(&format!(r#"<SL><kreis cx="1" cy="2" r="3" type="KreisH" qd="{qd}"/></SL>"#)).unwrap();
        let shapes = symbol_shapes(&e, &mut Counts::new());
        let [Shape::Arc { center, radius, from, to }] = shapes[..] else { panic!("{shapes:?}") };
        assert_eq!(to - from, 180.0);
        let (sin, cos) = ((from + to) / 2.0).to_radians().sin_cos();
        let middle: Point = (center.0 + radius * cos, center.1 - radius * sin);
        assert!((middle.0 - side.0).hypot(middle.1 - side.1) < 1e-9, "{qd}: {middle:?}");
    }
}

#[test]
fn a_placeholder_shows_its_property_in_its_box() {
    let e = parse(r#"<SL><P id="BMKZ" prd="-K1"/><P id="QV" val="=A/1.3"/><P id="T"><T id="EN">pump one two</T></P>
        <PHL xpath="../P[@id='BMKZ']" x="1" y="2" style="wstype:BMKZ"/><PHL xpath="../P[@id='QV']" x="3" y="4"/>
        <PHL xpath="../P[@id='T']" x="0" y="10" wd="12" hg="8" style="size:2;tc:6;align:4"/></SL>"#).unwrap();
    let shown = symbol_texts(&e, "=A");
    assert_eq!(texts_of(&shown), [("-K1", (1.0, 2.0)), ("/1.3", (3.0, 4.0)), ("pump one", (6.0, 10.0)), ("two", (6.0, 12.0))]);
    assert!(matches!(&shown[0], Shape::Text(t) if t.role == Role::Tag && t.height == Height::Baseline));
}

#[test]
fn pins_of_groups_belong_to_the_symbol_and_those_of_symbols_inside_do_not() {
    let e = parse(r#"<SL><Pin pos="0 5" connDir="4" nr="||&amp;1"/><PinGP><Pin pos="1,2" nm="A"/></PinGP><SL><Pin pos="9 9"/></SL></SL>"#).unwrap();
    let pins = pins(&e);
    assert_eq!(pins.iter().map(|p| (p.at, p.direction, p.number.as_str(), p.name.as_str())).collect::<Vec<_>>(), [((0.0, 5.0), 4, "1", ""), ((1.0, 2.0), 0, "", "A")]);
}

#[test]
fn an_arc_goes_around_once_at_most() {
    let e = openecraft_base::xml::parse(r#"<e x="0" y="0" wd="10" hg="10" as="0" ag="1e12"/>"#).unwrap();
    let Shape::Path { points, .. } = ellipse(&e, (0.0, 0.0), &mut Counts::default()) else { panic!("no path") };
    assert_eq!(points.len(), 37);
}
