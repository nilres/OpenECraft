use super::*;
use crate::symbols::{Anchor, FieldKind, LabelSide, PortKind};

fn line(a: P, b: P) -> Prim {
    Prim::Line { a, b, dashed: false.into(), color: None, width: 0.0 }
}

fn text(kind: FieldKind, pos: P, anchor: Anchor, angle: Option<f32>) -> Prim {
    Prim::Field { kind, pos, size: 2.5, anchor, angle }
}

/// A valve with a coil: two points, a point with USB, the texts of its tag and first point.
fn valve() -> UserSymbol {
    let pin = |x: f32, y: f32, label: &str, when: &str| UserPin { pos: p(x, y), label: label.into(), when: when.into(), ..Default::default() };
    UserSymbol {
        key: "user:valve".into(),
        name: "Valve".into(),
        inputs: vec![SymbolInput { name: "usb".into(), default: Some("false".into()), ..Default::default() }],
        prims: vec![line(p(0.0, -8.0), p(0.0, 8.0)), text(FieldKind::Tag, p(-4.0, 0.0), Anchor::Right, None), text(FieldKind::Pin(1), p(1.0, 8.0), Anchor::Left, Some(0.0)), Prim::When { when: "usb".into(), draw: Box::new(line(p(4.0, 0.0), p(8.0, 0.0))) }],
        pins: vec![pin(0.0, -8.0, "1", ""), pin(0.0, 8.0, "2", ""), pin(8.0, 0.0, "D", "usb")],
        bridges: vec![(0, 1)],
        fluid_ports: [(0, PortKind::Supply)].into(),
        pin_directions: [(0, 1)].into(),
        pin_label_sides: [(1, LabelSide::Right)].into(),
        ..Default::default()
    }
}

fn values(pairs: &[(&str, &str)]) -> Values {
    pairs.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
}

/// The symbol a placement with `pairs` draws, without what only the library symbol has.
fn drawn(u: &UserSymbol, pairs: &[(&str, &str)]) -> UserSymbol {
    UserSymbol { inputs: Vec::new(), ..inputs::resolve(u, &values(pairs)).0.into_owned() }
}

#[test]
fn a_variant_is_a_turned_copy_and_the_first_drawing_stays_variant_a() {
    let (before, mut u) = (valve(), valve());
    let (letter, origin) = make(&mut u, None, None, 1, false).unwrap();
    assert_eq!((letter.as_str(), &origin[..]), ("B", &[0, 1, 2, 0, 1, 2][..]));
    assert_eq!((letters(&u), default_letter(&u)), (&["A".to_string(), "B".to_string()][..], Some("A")));
    assert_eq!(super::super::problems(&u), super::super::problems(&before), "nothing new is wrong");
    for usb in ["false", "true"] {
        assert_eq!(drawn(&u, &[("usb", usb)]), drawn(&before, &[("usb", usb)]), "variant A is the drawing there was");
        assert_eq!(drawn(&u, &[("usb", usb), (INPUT, "A")]), drawn(&before, &[("usb", usb)]));
    }
    let b = drawn(&u, &[(INPUT, "B")]);
    assert_eq!(b.pins.iter().map(|x| (x.pos, x.label.as_str())).collect::<Vec<_>>(), [(p(8.0, 0.0), "1"), (p(-8.0, 0.0), "2")]);
    assert_eq!((&b.bridges[..], b.fluid_ports[&0], b.pin_directions[&0], b.pin_label_sides[&1]), (&[(0, 1)][..], PortKind::Supply, 2, LabelSide::Below));
    assert_eq!(b.prims[0], line(p(8.0, 0.0), p(-8.0, 0.0)));
    assert!(matches!(b.prims[2], Prim::Field { kind: FieldKind::Pin(1), pos, angle: Some(a), .. } if pos == p(-8.0, 1.0) && a == 90.0 || a == -90.0), "{:?}", b.prims[2]);
    assert_eq!(drawn(&u, &[(INPUT, "B"), ("usb", "true")]).pins[2].pos, p(0.0, 8.0));
}

#[test]
fn four_quarter_turns_and_two_mirrors_draw_the_symbol_again() {
    let mut u = valve();
    for (from, rot, mirror) in [("A", 1, false), ("B", 3, false), ("A", 0, true), ("D", 0, true)] {
        make(&mut u, None, Some(from), rot, mirror).unwrap();
    }
    assert_eq!(letters(&u).concat(), "ABCDE");
    let a = drawn(&u, &[("usb", "true")]);
    for letter in ["C", "E"] {
        let other = drawn(&u, &[("usb", "true"), (INPUT, letter)]);
        assert_eq!((&other.pins, &other.pin_directions, &other.pin_label_sides), (&a.pins, &a.pin_directions, &a.pin_label_sides), "{letter}");
        assert_eq!((&other.prims[0], &other.prims[1], &other.prims[3]), (&a.prims[0], &a.prims[1], &a.prims[3]), "{letter}");
    }
    let d = drawn(&u, &[(INPUT, "D")]);
    assert!(matches!(d.prims[1], Prim::Field { pos, anchor: Anchor::Left, .. } if pos == p(4.0, 0.0)), "the tag runs away from the graphics on the other side: {:?}", d.prims[1]);
    assert!(!serde_json::to_string(&u).unwrap().contains("-0.0"));
}

#[test]
fn variants_are_refused_with_a_reason_and_leave_the_symbol_alone() {
    let mut u = valve();
    for _ in 0..7 {
        make(&mut u, None, None, 0, false).unwrap();
    }
    let full = u.clone();
    assert!(make(&mut u, None, None, 0, false).is_err(), "all eight are there");
    assert!(make(&mut u, Some("B"), None, 0, false).is_err());
    assert!(make(&mut u, Some("K"), None, 0, false).is_err());
    assert!(remove(&mut u, "A").is_err(), "the default stays");
    assert!(remove(&mut u, "x").is_err());
    assert_eq!(u, full);
    let mut own = UserSymbol { inputs: vec![SymbolInput { name: INPUT.into(), ..Default::default() }], ..valve() };
    assert!(make(&mut own, None, None, 0, false).unwrap_err().contains(INPUT));
    let mut other = valve();
    assert!(make(&mut other, None, Some("C"), 0, false).is_err());
    assert_eq!(other, valve());
}

#[test]
fn the_last_variant_removed_gives_the_symbol_there_was() {
    let mut u = valve();
    make(&mut u, Some("c"), None, 2, false).unwrap();
    make(&mut u, None, Some("C"), 0, true).unwrap();
    assert_eq!(remove(&mut u, "C").unwrap(), [0, 1, 2, 6, 7, 8]);
    assert_eq!(letters(&u).concat(), "AB");
    remove(&mut u, "B").unwrap();
    assert_eq!(u, valve());
}

#[test]
fn a_shared_element_is_copied_for_each_variant_before_one_is_turned() {
    let mut u = valve();
    make(&mut u, None, None, 0, false).unwrap();
    let (b_line, shared) = (u.prims.len(), u.pins.len());
    u.pins.push(UserPin { pos: p(-8.0, 0.0), label: "S".into(), ..Default::default() });
    u.prims.push(text(FieldKind::Pin(shared), p(-8.0, 2.0), Anchor::Left, None));
    set_condition(&mut u.prims[b_line], "variant = \"B\"");
    u.bridges.push((shared, 3));
    let (a, b) = (drawn(&u, &[]), drawn(&u, &[(INPUT, "B")]));
    make(&mut u, None, Some("B"), 1, false).unwrap();
    let same = |x: &UserSymbol, y: &UserSymbol| {
        let set = |u: &UserSymbol| (u.pins.iter().map(|x| x.label.clone()).collect::<Vec<_>>(), u.bridges.iter().map(|&(i, k)| std::collections::BTreeSet::from([u.pins[i].label.clone(), u.pins[k].label.clone()])).collect::<std::collections::BTreeSet<_>>());
        assert_eq!(set(x), set(y));
    };
    same(&drawn(&u, &[]), &a);
    same(&drawn(&u, &[(INPUT, "B")]), &b);
    let shown = drawn(&u, &[(INPUT, "B")]);
    assert!(shown.prims.iter().any(|x| matches!(x, Prim::Field { kind: FieldKind::Pin(i), .. } if shown.pins[*i].label == "S")), "the text still names its point");
    let c = drawn(&u, &[(INPUT, "C")]);
    assert_eq!(c.pins.iter().find(|x| x.label == "S").unwrap().pos, p(0.0, -8.0), "the shared point turns with the variant");
}

#[test]
fn a_condition_is_split_into_its_own_part_and_its_variant() {
    for (when, parts) in [
        ("", ("", None)),
        ("usb", ("usb", None)),
        ("variant = \"B\"", ("", Some("B"))),
        ("(usb) and variant = \"C\"", ("usb", Some("C"))),
        ("((usb) and (x)) and variant = \"A\"", ("(usb) and (x)", Some("A"))),
        ("variant = \"Z\"", ("variant = \"Z\"", None)),
        ("usb and variant = \"B\"", ("usb and variant = \"B\"", None)),
    ] {
        assert_eq!(split(when), parts, "{when}");
    }
}

#[test]
fn the_next_key_runs_through_the_variants_and_keeps_scale_and_values() {
    let mut prj = crate::model::Project::default();
    let mut u = valve();
    make(&mut u, None, None, 1, false).unwrap();
    make(&mut u, None, None, 2, false).unwrap();
    prj.symbols.push(u);
    let mut key = "user:valve?usb=true@0.5".to_string();
    let mut seen = Vec::new();
    for _ in 0..3 {
        key = next_key(&prj, &key).unwrap();
        seen.push(key.clone());
    }
    assert_eq!(seen, ["user:valve?usb=true&variant=B@0.5", "user:valve?usb=true&variant=C@0.5", "user:valve?usb=true@0.5"]);
    prj.symbols.push(UserSymbol { key: "user:plain".into(), ..valve() });
    assert_eq!((next_key(&prj, "user:plain"), next_key(&prj, "coil")), (None, None));
}

#[test]
fn a_letter_the_symbol_does_not_have_draws_the_default_alone() {
    let mut u = valve();
    make(&mut u, None, None, 1, false).unwrap();
    assert_eq!(drawn(&u, &[(INPUT, "F")]), drawn(&u, &[]));
}

#[test]
fn points_of_one_variant_on_each_other_are_still_a_problem() {
    let mut u = valve();
    make(&mut u, None, None, 0, false).unwrap();
    assert!(super::super::problems(&u).is_empty(), "{:?}", super::super::problems(&u));
    let at = u.pins[3].pos;
    u.pins[4].pos = at;
    assert_eq!(super::super::problems(&u).len(), 1);
}

#[test]
fn what_is_drawn_new_belongs_to_the_variant_shown() {
    let mut u = valve();
    u.prims.push(line(p(0.0, 0.0), p(1.0, 1.0)));
    bind_new(&mut u, 4, 3, "A");
    assert!(!matches!(u.prims[4], Prim::When { .. }), "a symbol with one drawing has no conditions");
    make(&mut u, None, None, 0, false).unwrap();
    let (prims, pins) = (u.prims.len(), u.pins.len());
    u.prims.push(line(p(0.0, 0.0), p(2.0, 2.0)));
    u.pins.push(UserPin::default());
    bind_new(&mut u, prims, pins, "B");
    assert_eq!((condition(&u.prims[prims]).as_str(), u.pins[pins].when.as_str()), ("variant = \"B\"", "variant = \"B\""));
}

#[test]
fn the_contact_image_variant_is_kept_apart_from_the_letters() {
    let mut u = valve();
    let (made, _) = make(&mut u, Some("Image"), None, 1, false).unwrap();
    assert_eq!((made.as_str(), letters(&u).concat().as_str(), all(&u).len(), has_contact_image(&u)), (CONTACT_IMAGE, "A", 2, true));
    assert_eq!(drawn(&u, &[]), drawn(&valve(), &[]), "a placement draws what it did");
    assert_eq!(drawn(&u, &[(INPUT, CONTACT_IMAGE)]).pins[0].pos, p(8.0, 0.0));
    assert_eq!(make(&mut u, None, None, 0, false).unwrap().0, "B", "the next free letter");
    assert_eq!(all(&u).concat(), "ABimage");
    for _ in 0..6 {
        make(&mut u, None, None, 0, false).unwrap();
    }
    assert_eq!((letters(&u).len(), all(&u).len()), (8, 9), "it is none of the eight");
    assert!(make(&mut u, None, None, 0, false).is_err() && make(&mut u, Some("image"), None, 0, false).is_err());
    assert!(set_default(&mut u, "image").is_err());

    let mut prj = crate::model::Project::default();
    prj.symbols.push(u.clone());
    let mut key = "user:valve?variant=H".to_string();
    for _ in 0..8 {
        key = next_key(&prj, &key).unwrap();
        assert!(!key.contains(CONTACT_IMAGE), "{key}");
    }
    assert_eq!(contact_image_key(&prj, "user:valve?usb=true&variant=C@0.5").as_deref(), Some("user:valve?usb=true&variant=image"));
    assert_eq!(contact_image_key(&prj, "coil"), None);
    assert!(not_placeable(&prj, "user:valve?variant=image").is_some() && not_placeable(&prj, "user:valve?variant=B").is_none() && not_placeable(&prj, "coil").is_none());

    // Alone beside the drawing there was, its removal gives that one back.
    let mut u = valve();
    make(&mut u, Some("image"), None, 1, false).unwrap();
    remove(&mut u, "image").unwrap();
    assert_eq!(u, valve());
}
