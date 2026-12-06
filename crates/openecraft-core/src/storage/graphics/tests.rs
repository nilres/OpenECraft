use super::*;
use crate::model::{PageKind, Project, TextItem};
use crate::sample::demo_project;
use crate::storage::{canonical, join, split};

#[test]
fn every_page_field_has_a_side() {
    // A new field of `Page` does not compile here (nor in `engineering`): decide its side.
    // Engineering is what any check, report, connection or cross-reference reads (the reader
    // list in docs/architecture/storage.md); graphics is what is only drawn. A graphics field
    // goes into `FIELDS` and `Graphics`, and `engineering` leaves it out.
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
        conn_defs: "engineering",
        cable_defs: "engineering",
        junctions: "engineering",
        values: "engineering",
        macro_boxes: "engineering",
        structure_boxes: "engineering",
        moved_lines: "engineering",
        extra: "engineering",
    );
    let drawn: Vec<&str> = sides.iter().filter(|(_, side)| *side == "graphics").map(|(field, _)| *field).collect();
    assert_eq!(drawn, FIELDS);
    // The files of a page with every graphics field hold each field on its side.
    let pg = drawn_page();
    let own: serde_json::Value = serde_json::from_slice(&canonical(&engineering(&pg)).unwrap()).unwrap();
    let gfx: serde_json::Value = serde_json::from_slice(&canonical(&Graphics::of(&pg)).unwrap()).unwrap();
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&gfx), ["dimensions", "document", "images", "shapes"]);
    assert!(keys(&own).iter().all(|key| !FIELDS.contains(&key.as_str())), "{own}");
    assert!(own.get("texts").is_some());
}

/// A page with every kind of drawn content and a text.
fn drawn_page() -> Page {
    let mut pg = Page::new(7, "7", "Drawn", PageKind::Schematic);
    pg.texts.push(TextItem { id: 1, text: "Note".into(), ..Default::default() });
    pg.shapes.push(Shape { id: 2, ..Default::default() });
    pg.dimensions.push(Dimension { id: 3, ..Default::default() });
    pg.images.push(ImageItem { id: 4, ..Default::default() });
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

#[test]
fn a_project_without_drawn_content_has_no_graphics_files() {
    let mut prj = Project::default();
    prj.pages.push(Page::new(1, "1", "", PageKind::Schematic));
    prj.pages[0].texts.push(TextItem { id: 2, text: "Note".into(), ..Default::default() });
    assert!(!split(&prj).unwrap().keys().any(|path| path.ends_with(EXT)));
}
