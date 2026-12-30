use super::*;
use crate::model::Pin;

#[test]
fn a_device_box_gets_an_outline_unless_its_graphic_has_one() {
    let line = |closed| Graphic::Path { points: vec![(0.0, 0.0), (10.0, 5.0)], closed, filled: false, dashed: false, width: 0.0, color: None };
    let mut d = Definition { key: "box".into(), function: Function::BlackBox, graphics: vec![line(false)], pins: vec![Pin { name: "1".into(), at: (12.0, 0.0), port: None }], ..Default::default() };
    let s = symbol(&d, "Import");
    assert_eq!((s.key.as_str(), s.func, s.prims.len()), ("user:box", Func::Main { mirror: false }, 2));
    assert!(matches!(&s.prims[1], Prim::Path { pts, closed: true, .. } if pts[0] == p(-2.0, -2.0) && pts[2] == p(14.0, 7.0)));
    d.graphics = vec![line(true)];
    assert_eq!(symbol(&d, "Import").prims.len(), 1);
}

#[test]
fn a_terminal_shows_its_number_once() {
    let mut d = Definition { function: Function::Terminal, ..Default::default() };
    assert!(matches!(symbol(&d, "").prims[..], [Prim::Field { kind: FieldKind::Label, .. }]));
    d.graphics = vec![Graphic::Field { kind: FieldKind::Label, at: (3.0, 3.0), size: 2.0, angle: 0.0, anchor: None }];
    assert_eq!(symbol(&d, "").prims.len(), 1);
    assert!(!symbol(&d, "").show_tag);
}
