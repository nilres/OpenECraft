use super::*;
use crate::geom::p;
use crate::model::*;

#[test]
fn symbol_graphics_are_drawn_in_their_line_type() {
    use crate::symbols::{Dash, Prim};
    // The strokes of a line of 30 mm.
    let strokes = |dashed| {
        let svg = drawing_svg(40.0, 10.0, |d| {
            let prims = [Prim::Line { a: p(0.0, 5.0), b: p(30.0, 5.0), dashed, color: None, width: 0.0 }];
            crate::render::draw_prims(d, &prims, &Default::default(), Ink::Line);
        });
        (svg.matches("<line").count() + svg.matches("<poly").count() + svg.matches("<path").count(), svg.contains("stroke-dasharray"))
    };
    assert_eq!((strokes(Dash::Solid), strokes(Dash::Dashed)), ((1, false), (1, true)));
    let [dash_dot, dotted, dash_dot_dot] = [Dash::DashDot, Dash::Dotted, Dash::DashDotDot].map(|t| strokes(t).0);
    assert!(dash_dot > 4 && dash_dot_dot > dash_dot && dotted > 20, "{dash_dot} {dash_dot_dot} {dotted}");
}

#[test]
fn symbol_bitmap_preserves_affine_corners_in_svg() {
    let image = ImageItem {
        file: crate::document::Document { name: "sample.png".into(), data: "AA==".to_string().into() },
        ..Default::default()
    };
    let corners = [p(12., 20.), p(12., 26.), p(8., 26.), p(8., 20.)];
    let svg = drawing_svg(30., 30., |draw| draw.image_quad(&image, &corners));
    assert!(svg.contains("matrix(0.000000 6.000000 -4.000000 0.000000 12.000000 20.000000)"));
    assert!(svg.contains("data:image/png;base64,AA=="));
}

/// Word pastes a vertical tab for a line break; XML refuses the whole file for one.
#[test]
fn characters_xml_does_not_allow_are_written_as_spaces() {
    assert_eq!(esc("a\u{b}b\u{1}<\u{ffff}>\t\n\r\u{fffd}ü"), "a b &lt; &gt;\t\n\r\u{fffd}ü");
}

#[test]
fn a_spline_is_written_as_cubic_curves() {
    let mut prj = Project::default();
    let id = prj.new_id();
    let pts = vec![p(20.0, 20.0), p(40.0, 30.0), p(60.0, 20.0)];
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id, kind: ShapeKind::Polyline, pts, spline: true, ..Default::default() });
    let svg = page_svg_with(&prj, &crate::analysis::Analysis::build(&prj), 0);
    let path = svg.lines().find(|l| l.starts_with("<path d=\"M20.00,20.00 C")).unwrap_or_else(|| panic!("{svg}"));
    // One curve per pair of neighbouring points, ending at the points.
    assert_eq!(path.matches(" C").count(), 2, "{path}");
    assert!(path.contains(" 40.00,30.00 C") && path.contains(" 60.00,20.00\""), "{path}");
    assert!(path.contains("fill=\"none\""), "{path}");
    // Closed and filled: a closed path, filled.
    let s = &mut prj.pages[0].graphics_mut().shapes_mut()[0];
    (s.kind, s.fill) = (ShapeKind::Polygon, true);
    let svg = page_svg_with(&prj, &crate::analysis::Analysis::build(&prj), 0);
    let paths: Vec<&str> = svg.lines().filter(|l| l.starts_with("<path d=\"M20.00,20.00 C")).collect();
    assert_eq!(paths.len(), 2, "the fill and the outline: {paths:?}");
    assert!(paths.iter().all(|l| l.contains(" Z\"") && l.matches(" C").count() == 3), "{paths:?}");
    assert!(!paths[0].contains("fill=\"none\""), "{paths:?}");
}

#[test]
fn arrow_heads_are_written_as_polygons_beside_the_line() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id, a: p(20.0, 20.0), b: p(60.0, 20.0), start_arrow: LineEnd::Open, end_arrow: LineEnd::Filled, ..Default::default() });
    let svg = page_svg_with(&prj, &crate::analysis::Analysis::build(&prj), 0);
    assert!(svg.contains("<polyline points=\"22.50,19.17 20.00,20.00 22.50,20.83\" fill=\"none\""), "{svg}");
    let filled: Vec<&str> = svg.lines().filter(|l| l.starts_with("<polygon points=\"57.50,20.83 60.00,20.00 57.50,19.17\"")).collect();
    assert_eq!(filled.len(), 2, "the fill and the outline: {svg}");
    assert!(svg.contains("<line x1=\"20.00\" y1=\"20.00\" x2=\"57.50\" y2=\"20.00\""), "{svg}");
}

#[test]
fn a_line_type_of_the_table_is_written_as_its_strokes() {
    let mut prj = Project::default();
    prj.line_types.push(crate::graphics::LineTypeDef { name: "Long".into(), pattern: vec![3.0, -1.0], ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id, a: p(20.0, 20.0), b: p(60.0, 20.0), line_type: "Long".into(), dashed: true, ..Default::default() });
    let svg = page_svg_with(&prj, &crate::analysis::Analysis::build(&prj), 0);
    assert!(svg.contains("<polyline points=\"20.00,20.00 23.00,20.00\""), "{svg}");
    assert!(svg.contains("<polyline points=\"56.00,20.00 59.00,20.00\""), "{svg}");
}

/// The demo with a note on a layer that is not printed on the page of the main function
/// of a device whose contacts are on other pages, that page and the symbol of the main function.
fn page_with_cross_references() -> (Project, usize, u64) {
    let mut prj = crate::sample::demo_project();
    let index = crate::index::Index::build(&prj);
    let (page, id) = index.devices.values().find_map(|d| d.mains.first().filter(|_| !d.auxs.is_empty()).map(|m| (m.page, m.sym_id))).expect("a device with contacts");
    prj.layers.push(crate::model::graphics::Layer { print: false, ..crate::model::graphics::Layer::new("Notes") });
    let note = prj.new_id();
    prj.pages[page].texts.push(TextItem { id: note, pos: p(40., 40.), text: "hidden note".into(), layer: "Notes".into(), ..Default::default() });
    (prj, page, id)
}

#[test]
fn a_preview_shows_each_option() {
    let (prj, page, id) = page_with_cross_references();
    let an = crate::analysis::Analysis::build(&prj);
    let base = Preview { cross_references: true, selected: vec![id], ..Preview::default() };
    let shown = |change: fn(&mut Preview)| {
        let mut preview = base.clone();
        change(&mut preview);
        page_preview(&prj, &an, page, &preview)
    };
    let plain = shown(|_| {});
    assert!(plain.contains("viewBox=\"0 0 420 297\"") && plain.contains("#1a3d8f") && !plain.contains("hidden note"), "the whole page with its cross references");
    let black = shown(|p| p.black_white = true);
    assert!(black != plain && !black.contains("#1a3d8f"), "black and white");
    let centred = shown(|p| p.centre_view = true);
    assert!(!centred.contains("viewBox=\"0 0 420 297\"") && centred.contains("viewBox="), "the area around the selection");
    let invisible = shown(|p| p.invisible_objects = true);
    assert!(invisible.contains("hidden note"), "the items of a layer that is not printed");
    let no_refs = shown(|p| p.cross_references = false);
    assert!(no_refs != plain && !no_refs.contains("#1a3d8f"), "without cross references");
    let both = shown(|p| {
        p.black_white = true;
        p.cross_references = false;
    });
    assert!(both.matches("<text").count() < black.matches("<text").count(), "without cross references in black and white too (a plot style changes their ink)");
    let nothing = page_preview(&prj, &an, page, &Preview { centre_view: true, ..Preview::default() });
    assert!(nothing.contains("viewBox=\"0 0 420 297\""), "nothing selected: the whole page");
}

#[test]
fn a_preview_without_cross_references_keeps_cable_data_and_centres_within_the_page() {
    let (mut prj, page, _) = page_with_cross_references();
    let wire = prj.pages[page].wires.iter_mut().find(|w| w.cable.is_empty()).expect("a wire");
    wire.cable = "-W9".into();
    wire.hide_labels = false;
    let corner = prj.new_id();
    prj.pages[page].texts.push(TextItem { id: corner, pos: p(2., 2.), text: "corner".into(), ..Default::default() });
    let an = crate::analysis::Analysis::build(&prj);
    let no_refs = page_preview(&prj, &an, page, &Preview { selected: vec![corner], ..Preview::default() });
    assert!(no_refs.contains("-W9"), "the cable data stays");
    let centred = page_preview(&prj, &an, page, &Preview { centre_view: true, cross_references: true, selected: vec![corner], ..Preview::default() });
    let view = centred.split("viewBox=\"").nth(1).and_then(|v| v.split('"').next()).unwrap();
    let [x, y, w, h]: [f32; 4] = view.split(' ').map(|n| n.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap();
    assert!(x >= 0.0 && y >= 0.0 && w > 0.0 && h > 0.0 && x + w <= 420.0 && y + h <= 297.0, "within the page: {view}");
}

#[test]
fn designations_on_the_preferred_side_are_written_where_the_editor_draws_them() {
    use crate::symbols::{LabelSide, Prim};
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    let x = [0.0, 5.0, 10.0, 15.0];
    prj.symbols.push(UserSymbol {
        key: "user:four_pole".into(),
        prims: x.iter().map(|x| Prim::Line { a: p(*x, 0.0), b: p(*x, 5.0), dashed: Default::default(), color: None, width: 0.0 }).collect(),
        pins: x.iter().enumerate().map(|(k, x)| UserPin { pos: p(*x, 0.0), label: (2 * k + 1).to_string(), internal: false, ..Default::default() }).collect(),
        pin_label_sides: (0..4).map(|i| (i, LabelSide::Right)).collect(),
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:four_pole".into(), pos: p(100.0, 100.0), rot: 1, pins: ["1", "3", "5", "7"].map(String::from).to_vec(), ..Default::default() });
    let an = crate::analysis::Analysis::build(&prj);
    let def = prj.symbol("user:four_pole").unwrap();
    let places = crate::render::pin_label_places(&prj, &an.index, 0, &def, &prj.pages[0].symbols[0]);
    assert_eq!(places.len(), 4);
    let svg = page_svg_with(&prj, &an, 0);
    for l in places {
        assert_eq!(l.side, LabelSide::Right);
        let at = format!("<text x=\"{:.2}\" y=\"{:.2}\"", l.pos.x, l.pos.y + crate::render::SMALL_SIZE * crate::render::baseline(l.v));
        assert!(svg.lines().any(|line| line.starts_with(&at) && line.ends_with(&format!(">{}</text>", l.text))), "{at} {}", l.text);
    }
}

#[test]
fn the_builtin_revision_style_draws_the_marks_as_before_byte_for_byte() {
    use crate::analysis::Analysis;
    use crate::model::revision_style::RevisionStyle;
    let mut prj = crate::sample::demo_project();
    crate::revision::create(&mut prj, "A", "2026-10-20", "NS", "first release", false);
    let pg = &mut prj.pages[1];
    pg.symbols[0].function_text = "changed".into();
    pg.wires.remove(0);
    pg.texts.push(TextItem { id: 9999, text: "note".into(), pos: p(40.0, 40.0), ..Default::default() });
    let svg = |prj: &Project| page_svg_with(prj, &Analysis::build(prj), 1);
    // The project as it was before revision styles: no style, no choice.
    let before = svg(&prj);
    let an = Analysis::build(&prj);
    let unmarked = page_svg_drawn(&prj, &an, 1, &crate::render::Opts { hide_revision_marks: true, ..Default::default() }, &|_| {});
    assert_ne!(before, unmarked, "the page has revision marks");
    assert!(before.contains(">B</text>"), "the marks name the next revision");
    // Styles stored, none chosen; a copy of the built-in style chosen by its ID, after a save and a reload.
    let was = prj.clone();
    prj.revision_marking.styles.push(RevisionStyle { name: "Clouds".into(), ..RevisionStyle::default() });
    prj.revision_marking.styles.push(RevisionStyle { name: "Copy".into(), ..RevisionStyle::builtin() });
    prj.sync_library_ids(&was);
    assert_eq!(svg(&prj), before);
    let id = prj.library_id("revision_style", "Copy");
    prj.choose_revision_style(&id).unwrap();
    let read = crate::storage::join(&crate::storage::split(&prj).unwrap()).unwrap().0;
    assert_eq!(read.revision_marking.style, id);
    assert_eq!(*read.revision_style(), RevisionStyle { name: "Copy".into(), ..RevisionStyle::builtin() });
    assert_eq!(svg(&read), before);
    // The built-in style chosen again.
    prj.choose_revision_style("").unwrap();
    assert_eq!(*prj.revision_style(), RevisionStyle::builtin());
    assert_eq!(svg(&prj), before);
}

#[test]
fn a_front_view_that_repeats_is_drawn_once_and_placed_at_every_device() {
    use openecraft_parts::{Model2d, Prim2d};
    let mut prj = crate::sample::demo_project();
    let mounting = prj.pages.iter().position(|p| matches!(p.kind, crate::model::PageKind::Mounting(_))).unwrap();
    let e = &mut prj.layout.enclosures[0];
    let mut it = e.items.iter().find(|i| i.kind == crate::panel::ItemKind::Device && i.face == crate::panel::Face::Plate).unwrap().clone();
    e.items.retain(|i| i.kind != crate::panel::ItemKind::Device);
    (it.part, it.w, it.h, it.rotation) = ("REPEATED".into(), 18.0, 90.0, None);
    for n in 0..4 {
        // The last one is wider and has a drawing of its own.
        let w = if n == 3 { 20.0 } else { 18.0 };
        e.items.push(crate::panel::PanelItem { id: 990_000 + n, tag: format!("-F9{n}"), x: 41.3 + 23.7 * n as f32, y: 77.1, w, ..it.clone() });
    }
    let mut prims: Vec<Prim2d> = (0..12).map(|i| Prim2d::Line { a: [1.0, i as f32], b: [17.0, i as f32 * 2.0] }).collect();
    prims.push(Prim2d::Text { pos: [2.0, 40.0], text: "FRONT".into(), size: 3.0 });
    prj.parts.push(crate::model::Part { number: "REPEATED".into(), model_2d: Some(Model2d { width: 18.0, height: 90.0, prims }.into()), ..Default::default() });
    let svg = page_svg_with(&prj, &Analysis::build(&prj), mounting);
    assert_eq!((svg.matches("<g id=\"shapes-").count(), svg.matches("<use href=\"#shapes-").count()), (2, 2));
    let id = svg.split("<use href=\"#").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(svg.matches(&format!("<g id=\"{id}\">")).count(), 1);
    // Texts stay with every device.
    assert_eq!(svg.matches(">FRONT<").count(), 4);
}
