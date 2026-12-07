use super::*;
use crate::model::{PageKind, TextItem};
use crate::sample::demo_project;
use crate::storage::{canonical, join, split};

#[test]
fn every_page_field_has_a_side() {
    // A new field of `Page` does not compile here (nor in `engineering_eq`): decide its side.
    // Engineering is what any check, report, connection or cross-reference reads (the reader
    // list in docs/architecture/storage.md); graphics is what is only drawn. A graphics field
    // goes into `Graphics`, is left out by `engineering_eq` and by the page's writer in
    // `graphics_apart`.
    macro_rules! sides {
        ($($field:ident: $side:literal),* $(,)?) => {{
            let Page { $($field: _),* } = Page::default();
            vec![$((stringify!($field), $side)),*]
        }};
    }
    let sides = sides!(
        id: "engineering",
        name: "engineering",
        description: "engineering",
        section: "engineering",
        assignment: "engineering",
        function: "engineering",
        installation: "engineering",
        location: "engineering",
        other: "engineering",
        product: "engineering",
        designation: "engineering",
        locked: "engineering",
        generated: "engineering",
        condition: "engineering",
        title_block: "engineering",
        frame: "engineering",
        scale: "engineering",
        document: "graphics",
        kind: "engineering",
        plan: "engineering",
        model: "engineering",
        report: "engineering",
        symbols: "engineering",
        wires: "engineering",
        texts: "engineering",
        shapes: "graphics",
        dimensions: "graphics",
        images: "graphics",
        ref_drawings: "graphics",
        conn_defs: "engineering",
        cable_defs: "engineering",
        junctions: "engineering",
        values: "engineering",
        macro_boxes: "engineering",
        structure_boxes: "engineering",
        moved_lines: "engineering",
        extra: "engineering",
    );
    let mut drawn: Vec<&str> = sides.iter().filter(|(_, side)| *side == "graphics").map(|(field, _)| *field).collect();
    drawn.sort();
    // The files of a page with every graphics field hold each field on its side.
    let pg = drawn_page();
    let own: serde_json::Value = serde_json::from_slice(&engineering_file(&pg).unwrap()).unwrap();
    let gfx: serde_json::Value = serde_json::from_slice(&canonical(&Graphics::of(&pg)).unwrap()).unwrap();
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&gfx), drawn);
    assert!(keys(&own).iter().all(|key| !drawn.contains(&key.as_str())), "{own}");
    assert!(own.get("texts").is_some());
    // The engineering of two pages that differ only in their drawing is the same.
    let mut plain = pg.clone();
    (plain.document, plain.shapes, plain.dimensions, plain.images, plain.ref_drawings) = (None, Vec::new(), Vec::new(), Vec::new(), Vec::new());
    assert!(engineering_eq(&pg, &plain) && !engineering_eq(&pg, &Page { description: "Other".into(), ..plain }));
}

/// A page with every kind of drawn content and a text.
fn drawn_page() -> Page {
    let mut pg = Page::new(7, "7", "Drawn", PageKind::Schematic);
    pg.texts.push(TextItem { id: 1, text: "Note".into(), ..Default::default() });
    pg.shapes.push(Shape { id: 2, ..Default::default() });
    pg.dimensions.push(Dimension { id: 3, ..Default::default() });
    pg.images.push(ImageItem { id: 4, ..Default::default() });
    pg.ref_drawings.push(RefDrawing { id: 5, ..Default::default() });
    pg.document = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
    pg
}

#[test]
fn a_page_comes_back_whole_from_both_files() {
    let mut prj = demo_project();
    prj.pages.push(drawn_page());
    let files = split(&prj).unwrap();
    assert!(files.contains_key(&path(7)));
    assert!(join(&files).unwrap().0 == prj);
    // The graphics of one page with the engineering of another.
    let mut other = drawn_page();
    other.description = "Other".into();
    other.shapes.clear();
    let pg = combined(&other, &drawn_page());
    assert_eq!((pg.description.as_str(), pg.shapes.len(), pg.texts.len()), ("Other", 1, 1));
}

/// The drawn fields read through `Page::graphics` and written back through `graphics_mut`
/// give the same project file and split files, byte for byte, for the demo and every example
/// (plan 3.27, PR 7: the accessors keep the file forms).
#[test]
fn every_example_writes_the_same_files_through_the_accessors() {
    let projects = std::iter::once(demo_project()).chain(crate::sample::EXAMPLES.iter().map(|e| (e.build)()));
    for prj in projects {
        let mut copy = prj.clone();
        for (pg, from) in copy.pages.iter_mut().zip(&prj.pages) {
            *pg = combined(pg, &Page::default());
            assert!(!pg.has_graphics());
            let g = from.graphics();
            *pg.graphics_mut().document_mut() = g.document().cloned();
            *pg.graphics_mut().shapes_mut() = g.shapes().to_vec();
            *pg.graphics_mut().dimensions_mut() = g.dimensions().to_vec();
            *pg.graphics_mut().images_mut() = g.images().to_vec();
            *pg.graphics_mut().ref_drawings_mut() = g.ref_drawings().to_vec();
            assert_eq!(from.has_graphics(), !Graphics::of(from).is_empty());
            assert_eq!(from.with_graphics(|g| g.is_empty()), Graphics::of(from).is_empty());
        }
        assert!(copy.to_json() == prj.to_json(), "{}", prj.info.name);
        assert!(split(&copy).unwrap() == split(&prj).unwrap(), "{}", prj.info.name);
    }
}
