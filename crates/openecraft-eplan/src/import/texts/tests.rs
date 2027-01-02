use super::*;

#[test]
fn a_block_is_shown_only_if_all_of_it_is_known() {
    let value = |id| (id == 20404).then(|| "S1".to_string());
    assert_eq!(block("[20201<20404,0>][SP]on[LF]", value).as_deref(), Some("S1 on"));
    assert_eq!(block("[20201<20027,0>]", value), None);
    assert_eq!(block("[XY]", value), None);
}

#[test]
fn a_symbolic_address_has_the_signs_of_the_project() {
    let signs: BTreeMap<&str, String> = SIGNS.iter().map(|(n, _)| (*n, if *n == "PlantDesignationMain" { "" } else { "_" }.to_string())).collect();
    assert_eq!(with_signs("=A.B+C-S1:2", &signs).as_deref(), Some("A_B_C_S1_2"));
    for other in ["-S1:2", "=A-S1", "=A=B-S1:2", "=A+C.D-S1:2", ""] {
        assert_eq!(with_signs(other, &signs), None, "{other}");
    }
}

#[test]
fn equal_values_of_one_property_are_texts_of_their_own() {
    let shown = |property, y| (property, ".".to_string(), (10.0, y));
    assert!(one_text(&shown(BLOCK, 20.0), &shown(SYMBOLIC[0], 21.0)));
    assert!(!one_text(&shown(BLOCK, 20.0), &shown(SYMBOLIC[0], 23.5)));
    assert!(!one_text(&shown(SYMBOLIC[0], 20.0), &shown(SYMBOLIC[0], 22.7)));
}

#[test]
fn points_of_a_box_by_their_number() {
    let at = |n| on_box([1.0, -10.0, 21.0, 0.0], n);
    assert_eq!([1, 2, 3, 4].map(at), [Some((1.0, 0.0)), Some((21.0, 0.0)), Some((1.0, -10.0)), Some((21.0, -10.0))]);
    assert_eq!([5, 6, 7, 8, 9].map(at), [Some((11.0, 0.0)), Some((11.0, -10.0)), Some((1.0, -5.0)), Some((21.0, -5.0)), Some((11.0, -5.0))]);
    assert_eq!([-1, 0, 10, 16].map(at), [None; 4]);
}

#[test]
fn texts_of_a_connection_point_are_measured_from_it() {
    let (frame, pin) = (Some([1.0, -10.0, 21.0, 0.0]), Some((4.0, -3.0)));
    // The description of a connection point says so, its designation always is.
    assert_eq!(measured_from(None, Some(16), Some(20029), pin), (4.0, -3.0));
    assert_eq!(measured_from(None, None, Some(PIN_NAME), pin), (4.0, -3.0));
    assert_eq!(measured_from(None, None, Some(20029), pin), (0.0, 0.0));
    assert_eq!(measured_from(None, Some(16), Some(20029), None), (0.0, 0.0));
    // A point of the box goes before it.
    assert_eq!(measured_from(frame, Some(2), Some(PIN_NAME), pin), (21.0, 0.0));
}

#[test]
fn texts_of_a_column_are_turned_like_its_first_one() {
    let prop = |id, value| Prop { id, kind: crate::eod::Kind::U8, value };
    let shown = |number: i64, below: Option<u32>| {
        let mut p = vec![prop(NUMBER, Value::Int(number))];
        p.extend(below.map(|n| prop(BELOW, Value::RefWith(17, 1, n))));
        prop(SHOWN, Value::Object(CLASS, p))
    };
    let props = [shown(1, None), shown(2, Some(1)), shown(3, Some(2))];
    let column = |turned: f64| {
        let angle = |p: &[Prop]| if p.int(NUMBER) == Some(1) { turned } else { 0.0 };
        let texts = Texts::read(&props, |p| Placeholder { property: None, index: 0, source: None, pos: (0.0, 0.0), height: 2.0, angle: angle(p), anchor: 1, frame: None }, 1.0, 1.0);
        assert_eq!([1, 2, 3].map(|n| texts.angle(n)), [turned; 3]);
        [1, 2, 3].map(|n| texts.place(n, &|_, _| (50.0, 50.0), &|_| 1)).map(|(x, y)| (x - 50.0, y - 50.0))
    };
    let (upright, turned) = (column(0.0), column(std::f64::consts::FRAC_PI_2));
    assert!(upright[1].1 < 0.0 && upright[2].1 < upright[1].1, "{upright:?}");
    // What is below an upright text is to the right of a turned one.
    for (u, t) in upright.iter().zip(turned) {
        assert!((t.0 + u.1).abs() < 1e-9 && t.1.abs() < 1e-9 && u.0 == 0.0, "{u:?} {t:?}");
    }
}

#[test]
fn the_first_text_to_be_seen_begins_its_column() {
    let prop = |id, value| Prop { id, kind: crate::eod::Kind::U8, value };
    let props = [vec![prop(NUMBER, Value::Int(1))], vec![prop(NUMBER, Value::Int(2)), prop(BELOW, Value::RefWith(17, 1, 1))]].map(|p| prop(SHOWN, Value::Object(CLASS, p)));
    // The text itself is above its point, the first entry of the column has nothing to show.
    let moved = |first: i64| {
        let anchor = |p: &[Prop]| if p.int(NUMBER) == Some(1) { first } else { 7 };
        let texts = Texts::read(&props, |p| Placeholder { property: None, index: 0, source: None, pos: (0.0, 0.0), height: 2.0, angle: 0.0, anchor: anchor(p), frame: None }, 1.0, 1.0);
        texts.place(2, &|_, _| (0.0, 0.0), &|n| usize::from(n == 2)).1
    };
    let line = -moved(1);
    assert!(line > 2.0 && moved(7) == 0.0 && (moved(4) + line / 2.0).abs() < 1e-9, "{line} {} {}", moved(7), moved(4));
}

#[test]
fn a_text_can_have_its_place_on_the_page() {
    let (own, at) = ((6.5, 60.0), (42.5, 312.0));
    assert_eq!([None, Some(0), Some(2), Some(3)].map(|which| on_page(which, own, at)), [at, at, (42.5, 60.0), own]);
}

#[test]
fn on_a_layout_only_a_column_placed_on_the_page_is_as_large_as_the_panel() {
    let prop = |id, value| Prop { id, kind: crate::eod::Kind::U8, value };
    let heights = |which: i64, panel: f64, own: bool| {
        let height = if own { Value::Float(20.0) } else { Value::Float(0.0) };
        let format = prop(FORMAT, Value::Object(54, vec![prop(HEIGHT, height)]));
        let first = vec![prop(NUMBER, Value::Int(1)), prop(ON_PAGE, Value::Int(which)), format.clone()];
        let props = [first, vec![prop(NUMBER, Value::Int(2)), prop(BELOW, Value::RefWith(17, 1, 1)), format]].map(|p| prop(SHOWN, Value::Object(CLASS, p)));
        let texts = Texts::read(&props, |_| Placeholder { property: None, index: 0, source: None, pos: (0.0, 0.0), height: 20.0, angle: 0.0, anchor: 1, frame: None }, 1.0, panel);
        [1, 2].map(|n| texts.all[&n].0.height)
    };
    assert_eq!([heights(0, 10.0, true), heights(3, 10.0, true), heights(3, 1.0, true)], [[20.0; 2], [2.0; 2], [20.0; 2]]);
    // The height of a layer is one on paper.
    assert_eq!(heights(3, 10.0, false), [20.0; 2]);
}
