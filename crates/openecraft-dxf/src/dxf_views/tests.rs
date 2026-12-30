use super::*;
use openecraft_i18n::{with_lang, Lang};

/// A DXF file from the contents of its sections, `code value` pairs separated by blanks.
fn dxf(sections: &[(&str, &str)]) -> String {
    let body = |s: &str| s.split_whitespace().map(|v| format!("{v}\n")).collect::<String>();
    let sections: String = sections.iter().map(|(name, content)| format!("0\nSECTION\n2\n{name}\n{}0\nENDSEC\n", body(content))).collect();
    sections + "0\nEOF\n"
}

fn only(text: &str) -> Model2d {
    let views = read(text).unwrap().views;
    assert_eq!(views.len(), 1, "{:?}", views.iter().map(|v| &v.0).collect::<Vec<_>>());
    (*views[0].1).clone()
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01
}

const OUTLINE: &str = "0 LWPOLYLINE 90 4 70 1 10 100 20 100 10 140 20 100 10 140 20 160 10 100 20 160 ";

#[test]
fn entities_become_primitives_in_millimetres() {
    // A block of a line, set at the lower left corner, turned by 90° and twice as large.
    let blocks = "0 BLOCK 2 CLAMP 10 1 20 1 0 LINE 10 1 20 1 11 6 21 1 0 ENDBLK";
    let entities = OUTLINE.to_string()
        + "0 LINE 10 100 20 100 11 140 21 160
           0 CIRCLE 10 120 20 130 40 5
           0 ARC 10 120 20 130 40 10 50 0 51 90
           0 LWPOLYLINE 90 2 70 0 10 110 20 110 42 1 10 130 20 110
           0 INSERT 2 CLAMP 10 100 20 100 41 2 42 2 50 90
           0 SOLID 10 100 20 100 11 104 21 100 12 100 22 103 13 104 23 103
           0 TEXT 10 105 20 150 40 4 1 L1";
    let m = only(&dxf(&[("BLOCKS", blocks), ("ENTITIES", &entities)]));
    // The top left corner of the drawing is the origin, y runs down.
    assert_eq!((m.width, m.height), (40.0, 60.0));
    assert_eq!(m.prims.len(), 8);
    assert_eq!(m.prims[0], Prim2d::Polyline { pts: vec![[0.0, 60.0], [40.0, 60.0], [40.0, 0.0], [0.0, 0.0]], closed: true, fill: false });
    assert_eq!(m.prims[1], Prim2d::Line { a: [0.0, 60.0], b: [40.0, 0.0] });
    assert_eq!(m.prims[2], Prim2d::Circle { c: [20.0, 30.0], r: 5.0, fill: false });
    let Prim2d::Polyline { pts, closed: false, fill: false } = &m.prims[3] else { panic!("{:?}", m.prims[3]) };
    assert!(near(pts[0], [30.0, 30.0]) && near(*pts.last().unwrap(), [20.0, 20.0]), "{pts:?}");
    // The bulge of 1 is a half circle below its chord.
    let Prim2d::Polyline { pts, closed: false, .. } = &m.prims[4] else { panic!("{:?}", m.prims[4]) };
    assert!(near(pts[0], [10.0, 50.0]) && near(pts[pts.len() / 2], [20.0, 60.0]) && near(*pts.last().unwrap(), [30.0, 50.0]), "{pts:?}");
    let Prim2d::Line { a, b } = m.prims[5] else { panic!("{:?}", m.prims[5]) };
    assert!(near(a, [0.0, 60.0]) && near(b, [0.0, 50.0]), "{a:?} {b:?}");
    assert!(matches!(&m.prims[6], Prim2d::Polyline { closed: true, fill: true, .. }));
    let Prim2d::Text { pos, text, size } = &m.prims[7] else { panic!("{:?}", m.prims[7]) };
    assert!(near(*pos, [5.0, 8.0]), "{pos:?}");
    assert_eq!((text.as_str(), *size), ("L1", 4.0));
}

#[test]
fn a_drawing_in_inches_is_read_in_millimetres() {
    let m = only(&dxf(&[("HEADER", "9 $INSUNITS 70 1"), ("ENTITIES", "0 LINE 10 0 20 0 11 1 21 2")]));
    assert!(near([m.width, m.height], [25.4, 50.8]));
}

#[test]
fn layouts_and_blocks_are_views_and_what_is_hidden_is_left_out() {
    let tables = "0 LAYER 2 AUX 62 -3 70 0";
    let blocks = "0 BLOCK 2 PART 0 LINE 10 0 20 0 11 1 21 1 0 ENDBLK
                  0 BLOCK 2 FRONT 0 INSERT 2 PART 10 0 20 0 0 LINE 10 0 20 0 11 5 21 9 0 ENDBLK
                  0 BLOCK 2 *Paper_Space0 0 LINE 10 0 20 0 11 7 21 7 0 ENDBLK";
    let entities = "0 INSERT 2 FRONT 10 0 20 0
                    0 LINE 10 0 20 0 11 30 21 9
                    0 LINE 8 AUX 10 0 20 0 11 500 21 500
                    0 LINE 60 1 10 0 20 0 11 600 21 600
                    0 LINE 67 1 10 0 20 0 11 8 21 8
                    0 IMAGE 10 0 20 0";
    let read = read(&dxf(&[("TABLES", tables), ("BLOCKS", blocks), ("ENTITIES", entities)])).unwrap();
    let views: Vec<_> = read.views.iter().map(|(name, m)| (name.clone(), m.width)).collect();
    // PART is only a piece of FRONT.
    assert_eq!(views, [(ViewName::Drawing, 30.0), (ViewName::Layout(1), 8.0), (ViewName::Layout(2), 7.0), (ViewName::Block("FRONT".into()), 5.0)]);
    assert_eq!(read.skipped, ["IMAGE"]);
}

#[test]
fn damaged_empty_and_huge_drawings_are_refused() {
    let error = |text: &str| with_lang(Lang::En, || read(text).err().expect("refused"));
    let whole = dxf(&[("ENTITIES", OUTLINE)]);
    assert_eq!(error(&whole[..whole.len() - 6]), "The DXF file is incomplete: its end is missing");
    assert_eq!(error(""), "Not a DXF file");
    assert_eq!(error("AutoCAD Binary DXF\r\n\u{1a}\0"), "Not a DXF file (binary DXF is not supported)");
    assert_eq!(error(&dxf(&[("ENTITIES", "")])), "The DXF file contains nothing that can be imported");
    assert_eq!(error(&dxf(&[("ENTITIES", "0 INSERT 2 GONE 10 0 20 0")])), "The drawing refers to the block GONE, which it does not define");
    // Blocks of ten references each, seven deep: ten million lines from a small file.
    let mut blocks = "0 BLOCK 2 B0 0 LINE 10 0 20 0 11 1 21 1 0 ENDBLK ".to_string();
    for i in 1..8 {
        blocks += &format!("0 BLOCK 2 B{i} {} 0 ENDBLK ", format!("0 INSERT 2 B{} 10 {i} 20 0 ", i - 1).repeat(10));
    }
    assert_eq!(error(&dxf(&[("BLOCKS", &blocks), ("ENTITIES", "0 INSERT 2 B7 10 0 20 0")])), "The drawing has more than 50000 objects");
}
