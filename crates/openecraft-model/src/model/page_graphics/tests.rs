use super::*;

fn drawn() -> Page {
    let mut pg = Page::default();
    pg.shapes.push(Shape { id: 1, ..Default::default() });
    pg.dimensions.push(Dimension { id: 5, ..Default::default() });
    pg.images.push(ImageItem { id: 2, ..Default::default() });
    pg.ref_drawings.push(RefDrawing { id: 3, ..Default::default() });
    pg.document = Some(Document { name: "a.pdf".into(), ..Default::default() });
    pg
}

#[test]
fn graphics_read_every_drawn_field() {
    let pg = drawn();
    let g = pg.graphics();
    assert_eq!(g.document().map(|d| d.name.as_str()), Some("a.pdf"));
    assert_eq!(g.shapes().iter().map(|s| s.id).collect::<Vec<_>>(), [1]);
    assert_eq!(g.dimensions().iter().map(|d| d.id).collect::<Vec<_>>(), [5]);
    assert_eq!(g.images().iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
    assert_eq!(g.ref_drawings().iter().map(|r| r.id).collect::<Vec<_>>(), [3]);
    assert!(!g.is_empty());
}

#[test]
fn graphics_mut_writes_the_page() {
    let mut pg = drawn();
    pg.graphics_mut().shapes_mut().push(Shape { id: 4, ..Default::default() });
    pg.graphics_mut().dimensions_mut().clear();
    pg.graphics_mut().images_mut().clear();
    let refs = pg.graphics_mut().ref_drawings_mut();
    refs.clear();
    *pg.graphics_mut().document_mut() = None;
    assert_eq!(pg.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 4]);
    assert!(pg.dimensions.is_empty() && pg.images.is_empty() && pg.ref_drawings.is_empty() && pg.document.is_none());
    pg.graphics_mut().shapes_mut().clear();
    assert!(!pg.has_graphics(), "nothing drawn is left");
}

#[test]
fn loaded_graphics_are_ready_and_loaded() {
    let pg = drawn();
    assert_eq!(pg.graphics_ready(), Some(pg.graphics()));
    assert_eq!(pg.graphics_if_loaded(), Some(pg.graphics()));
    assert_eq!(pg.with_graphics(|g| g.shapes().len() + g.images().len()), 2);
}

#[test]
fn graphics_compare_the_drawn_fields_only() {
    let (a, mut b) = (drawn(), drawn());
    b.name = "Other".into();
    b.texts.push(Default::default());
    assert_eq!(a.graphics(), b.graphics());
    b.graphics_mut().shapes_mut()[0].id = 9;
    assert_ne!(a.graphics(), b.graphics());
}

#[test]
fn a_page_has_graphics_when_any_drawn_field_holds_something() {
    assert!(!Page::default().has_graphics());
    assert!(Page::default().graphics().is_empty());
    let only = |f: fn(&mut Page)| {
        let mut pg = Page::default();
        f(&mut pg);
        pg.has_graphics()
    };
    assert!(only(|p| p.document = Some(Document::default())));
    assert!(only(|p| p.shapes.push(Shape::default())));
    assert!(only(|p| p.dimensions.push(Dimension::default())));
    assert!(only(|p| p.images.push(ImageItem::default())));
    assert!(only(|p| p.ref_drawings.push(RefDrawing::default())));
    // Engineering alone is no drawn content.
    assert!(!only(|p| p.texts.push(Default::default())));
}
