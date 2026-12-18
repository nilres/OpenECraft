#![allow(unused_imports)]
use openecraft_core::text::*;
// uses of the module
use openecraft_core::geom::{p, P, R};
use openecraft_core::model::{Project, SymbolInst, TextItem, VAnchor};
use openecraft_core::symbols::Anchor;

#[test]
fn annotation_bounds_include_render_scale_and_wide_glyphs() {
    let size=1.8;
    let em = openecraft_core::text_height::EM;
    let expected=(778.+722.+667.+667.)*size*em/1000.;
    assert!((annotation_width("GNYE",size)-expected).abs()<0.001);
    assert!(annotation_width("WWWW",size)>annotation_width("IIII",size));
    assert!(annotation_width("WWWW",size)>4.*size*em*0.94);
    assert!(annotation_width("GNYE",size)>est_width("GNYE",size)*1.4);
}

fn close(a: P, b: P) -> bool {
    (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01
}

#[test]
fn rotation_is_counter_clockwise_on_the_page() {
    assert!(close(rotate(p(1.0, 0.0), 90.0), p(0.0, -1.0)), "right turns into up");
    assert!(close(rotate(p(0.0, 1.0), 90.0), p(1.0, 0.0)), "down turns into right");
    assert!(close(rotate(p(1.0, 0.0), 180.0), p(-1.0, 0.0)));
    assert_eq!(rotate(p(3.0, 4.0), 0.0), p(3.0, 4.0));
}

#[test]
fn wrapping_keeps_line_breaks_and_long_words() {
    assert_eq!(wrap("a\nb", 3.0, 0.0), ["a", "b"]);
    assert_eq!(wrap("", 3.0, 0.0), [""]);
    // 0.69 × 3 mm = 2.07 mm per character: 22 mm hold 10 characters.
    assert_eq!(wrap("one two three four", 3.0, 22.0), ["one two", "three four"]);
    assert_eq!(wrap("extraordinarily long", 3.0, 22.0), ["extraordinarily", "long"]);
    assert_eq!(wrap("short\nlonger line here", 3.0, 22.0), ["short", "longer", "line here"]);
}

#[test]
fn lines_follow_the_anchor_and_the_rotation() {
    let t = TextItem { pos: p(100.0, 50.0), text: "a\nb".into(), size: 3.0, ..Default::default() };
    let ls = lines(&t, &t.text);
    assert_eq!(ls.len(), 2);
    assert_eq!(ls[0].0, p(100.0, 50.0), "the first line sits at the position (as before)");
    assert!(close(ls[1].0, p(100.0, 50.0 + 4.2)));

    let middle = TextItem { valign: VAnchor::Middle, ..t.clone() };
    let ls = lines(&middle, &middle.text);
    assert!(close(ls[0].0, p(100.0, 47.9)) && close(ls[1].0, p(100.0, 52.1)));

    let bottom = TextItem { valign: VAnchor::Bottom, ..t.clone() };
    assert!(close(lines(&bottom, &bottom.text)[1].0, p(100.0, 50.0)));

    let up = TextItem { angle: 90.0, ..t.clone() };
    let ls = lines(&up, &up.text);
    assert!(close(ls[1].0, p(104.2, 50.0)), "the second line of a text reading upwards is to its right: {:?}", ls[1].0);
}

#[test]
fn bounds_cover_the_rotated_text() {
    let t = TextItem { pos: p(100.0, 50.0), text: "abcd".into(), size: 3.0, ..Default::default() };
    let b = bounds(&t, &t.text);
    assert!(close(b.min, p(100.0, 47.9)) && close(b.max, p(108.29, 52.1)), "{b:?}");
    let old = openecraft_core::ops::text_bounds(&t);
    assert!(close(old.min, b.min) && close(old.max, b.max), "the hit area of plain texts did not change");

    let up = TextItem { angle: 90.0, ..t.clone() };
    let b = bounds(&up, &up.text);
    assert!(close(b.min, p(97.9, 41.71)) && close(b.max, p(102.1, 50.0)), "{b:?}");

    let centred = TextItem { align: Anchor::Center, ..t.clone() };
    let b = bounds(&centred, &centred.text);
    assert!(close(b.min, p(95.86, 47.9)) && close(b.max, p(104.14, 52.1)), "{b:?}");

    let c = corners(&t, &t.text, 0.25);
    assert!(close(c[0], p(99.25, 47.15)) && close(c[2], p(109.04, 52.85)), "{c:?}");
}

#[test]
fn style_of_a_text_item() {
    let t = TextItem { bold: true, angle: 270.0, size: 2.5, align: Anchor::Right, ..Default::default() };
    let st = TextStyle::of(&t);
    assert_eq!((st.size, st.h, st.v, st.angle, st.bold, st.italic), (2.5, Anchor::Right, VAnchor::Middle, 270.0, true, false));
    assert!(!st.is_plain());
    assert!(TextStyle::plain(3.0, Anchor::Left, VAnchor::Top).is_plain());
}

/// Narrow lettering: the text covers less width and wraps later; the exports draw it
/// narrow (SVG scale, PDF horizontal scaling, DXF width factor).
#[test]
fn narrow_lettering_with_a_width_factor() {
    let t = TextItem { pos: p(20.0, 20.0), text: "Narrow lettering".into(), size: 3.0, ..Default::default() };
    let narrow = TextItem { width_factor: 0.5, ..t.clone() };
    let (w, wn) = (bounds(&t, &t.text).width(), bounds(&narrow, &narrow.text).width());
    assert!((wn - w / 2.0).abs() < 0.01, "{w} {wn}");
    let wrapped = TextItem { width: est_width("Narrow", 3.0) + 1.0, ..t.clone() };
    assert_eq!(lines(&wrapped, &wrapped.text).len(), 2);
    assert_eq!(lines(&TextItem { width_factor: 0.4, ..wrapped }, &t.text).len(), 1);
    assert_eq!(TextItem { width_factor: 0.0, ..t.clone() }.factor(), 1.0, "not a width factor");
    // Stored only when not 1.
    assert!(!serde_json::to_string(&t).unwrap().contains("width_factor"));
    let back: TextItem = serde_json::from_str(&serde_json::to_string(&narrow).unwrap()).unwrap();
    assert_eq!(back.width_factor, 0.5);
    let mut prj = Project::default();
    prj.pages[0].texts.push(narrow);
    assert!(openecraft_core::svg::page_svg_with(&prj, &openecraft_core::analysis::Analysis::build(&prj), 0).contains("scale(0.500 1)"));
    assert!(openecraft_core::dxf::pages_dxf_with(&prj, &openecraft_core::analysis::Analysis::build(&prj), &[0], true).contains("\n41\n0.500\n"));
}

#[test]
fn drawn_width_follows_the_font_of_the_exports() {
    // Helvetica with capitals as high as the size (an em of 1 / 0.718 sizes): "W" 0.944 em,
    // "i" 0.222 em.
    let em = 10.0 * openecraft_core::text_height::EM;
    assert!((drawn_width("W", 10.0, false) - 0.944 * em).abs() < 1e-4);
    assert!((drawn_width("i", 10.0, false) - 0.222 * em).abs() < 1e-4);
    assert!((drawn_width("Ä", 10.0, false) - 0.556 * em).abs() < 1e-4);
    let cjk = char::from_u32(0x4E2D).unwrap().to_string();
    assert!((drawn_width(&cjk, 10.0, false) - em).abs() < 1e-4);
    assert_eq!(drawn_width("", 10.0, false), 0.0);
    // Bold texts in Helvetica-Bold: "i" 0.278 em, "t" 0.333 em.
    assert!((drawn_width("it", 10.0, true) - 0.611 * em).abs() < 1e-4);
    assert!((drawn_width("W", 10.0, true) - drawn_width("W", 10.0, false)).abs() < 1e-4);
}
