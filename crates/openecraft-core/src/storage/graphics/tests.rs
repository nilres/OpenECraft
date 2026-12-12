use super::*;
use crate::model::{PageKind, TextItem};
use crate::sample::demo_project;
use crate::storage::{canonical, join, split};

#[test]
fn every_page_field_has_a_side() {
    // A new field of `Page` does not compile in `Page::same_engineering` (openecraft-model,
    // model/page_graphics.rs): decide its side, and list it here. Engineering is what any
    // check, report, connection or cross-reference reads (the reader list in
    // docs/architecture/storage.md); graphics is what is only drawn. A graphics field is
    // private, goes into `PageGraphics` and `Graphics`, is left out by `same_engineering` and
    // by the page's writer in `graphics_apart`. The engineering fields listed are fields of
    // `Page` (`@fields` reads them); the drawn ones are those of `PageGraphics`.
    macro_rules! sides {
        (@fields [$($e:ident)*]) => {{
            let pg = Page::default();
            $(let _ = &pg.$e;)*
        }};
        (@fields [$($e:ident)*] $f:ident: "engineering", $($rest:tt)*) => {
            sides!(@fields [$($e)* $f] $($rest)*)
        };
        (@fields [$($e:ident)*] $f:ident: "graphics", $($rest:tt)*) => {
            sides!(@fields [$($e)*] $($rest)*)
        };
        ($($field:ident: $side:tt),* $(,)?) => {{
            sides!(@fields [] $($field: $side,)*);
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
        grid: "engineering",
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
        regions: "engineering",
        moved_lines: "engineering",
        extra: "engineering",
    );
    let mut drawn: Vec<&str> = sides.iter().filter(|(_, side)| *side == "graphics").map(|(field, _)| *field).collect();
    drawn.sort();
    // Every drawn field has its accessor: `PageGraphics` names the same fields.
    let mut accessed = PageGraphics::FIELDS.to_vec();
    accessed.sort();
    assert_eq!(accessed, drawn, "a graphics field without an accessor of `PageGraphics` (openecraft-model, model/page_graphics.rs)");
    // The files of a page with every graphics field hold each field on its side.
    let pg = drawn_page();
    let own: serde_json::Value = serde_json::from_slice(&engineering_file(&pg).unwrap()).unwrap();
    let gfx: serde_json::Value = serde_json::from_slice(&canonical(&Graphics::of(&pg).unwrap()).unwrap()).unwrap();
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&gfx), drawn);
    assert!(keys(&own).iter().all(|key| !drawn.contains(&key.as_str())), "{own}");
    assert!(own.get("texts").is_some());
    // The engineering of two pages that differ only in their drawing is the same.
    let mut plain = pg.clone();
    plain.graphics_mut().assign(Page::default().graphics());
    assert!(!plain.has_graphics());
    let mut other = plain.clone();
    other.description = "Other".into();
    assert!(engineering_eq(&pg, &plain) && !engineering_eq(&pg, &other));
}

/// A page with every kind of drawn content and a text.
fn drawn_page() -> Page {
    let mut pg = Page::new(7, "7", "Drawn", PageKind::Schematic);
    pg.texts.push(TextItem { id: 1, text: "Note".into(), ..Default::default() });
    pg.graphics_mut().shapes_mut().push(Shape { id: 2, ..Default::default() });
    pg.graphics_mut().dimensions_mut().push(Dimension { id: 3, ..Default::default() });
    pg.graphics_mut().images_mut().push(ImageItem { id: 4, ..Default::default() });
    pg.graphics_mut().ref_drawings_mut().push(RefDrawing { id: 5, ..Default::default() });
    *pg.graphics_mut().document_mut() = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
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
    other.graphics_mut().shapes_mut().clear();
    let pg = combined(&other, &drawn_page());
    assert_eq!((pg.description.as_str(), pg.graphics().shapes().len(), pg.texts.len()), ("Other", 1, 1));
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
            pg.graphics_mut().assign(from.graphics());
            assert_eq!(from.with_graphics(|g| g.is_empty()), !from.has_graphics());
            assert_eq!(Graphics::of(from).map(|g| canonical(&g).unwrap()), Some(canonical(&Graphics::from(pg.graphics())).unwrap()));
        }
        assert!(copy.to_json() == prj.to_json(), "{}", prj.info.name);
        assert!(split(&copy).unwrap() == split(&prj).unwrap(), "{}", prj.info.name);
    }
}

/// A save never loads the graphics of a page (plan 3.27, section 6): the save of the split
/// files takes them through `Graphics::of`, which reads loaded graphics only.
#[test]
fn the_save_reads_graphics_without_loading_them() {
    let code = |text: &'static str, from: &str| {
        let body = &text[text.find(from).unwrap()..];
        let end = ["fn ", "pub fn ", "pub(crate) fn ", "impl"].iter().filter_map(|item| body[1..].find(&format!("\n{item}"))).min().map_or(body.len(), |i| i + 1);
        body[..end].lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
    };
    let save = code(include_str!("../../storage.rs"), "fn split_files(");
    assert!(save.contains("Graphics::of("));
    let of = code(include_str!("../graphics.rs"), "pub(crate) fn of(");
    assert!(of.contains("graphics_if_loaded()"), "{of}");
    for loading in [".graphics()", ".graphics_mut()", ".with_graphics(", ".graphics_ready("] {
        assert!(!save.contains(loading) && !of.contains(loading), "{loading} in the save");
    }
}
