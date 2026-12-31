use super::*;
use crate::sample::demo_project;

fn mounting(prj: &Project) -> usize {
    prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap()
}

/// Where the outlines of the page lie: the corners of every polygon drawn.
#[derive(Default)]
struct Corners(Vec<P>);

impl Draw for Corners {
    fn line(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.0.extend([a, b]);
    }
    fn poly(&mut self, pts: &[P], _: bool, _: f32, _: Ink, _: bool) {
        self.0.extend(pts);
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
    fn image(&mut self, _: &ImageItem) {}
}

#[test]
fn the_views_say_where_the_page_draws_the_items() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    let an = Analysis::build(&prj);
    // All faces side by side, and the plate alone at a larger scale.
    for only in [None, Some(Face::Plate)] {
        prj.pages[pi].mounting_face = only;
        let (ei, views) = views(&prj, pi).unwrap();
        let e = &prj.layout.enclosures[ei];
        let mut drawn = Corners::default();
        draw_page(&mut drawn, &prj, &an.index, &an, pi, &Opts::default());
        let v = views.iter().find(|v| v.face == Face::Plate).unwrap();
        let ducts: Vec<_> = e.items.iter().filter(|i| i.face == Face::Plate && i.kind == ItemKind::Duct).collect();
        assert!(!ducts.is_empty());
        for it in ducts {
            for q in [it.rect().min, it.rect().max] {
                let at = v.at(q);
                assert!(v.area.expand(0.01).contains(at), "{q:?} {:?}", v.area);
                assert!(drawn.0.iter().any(|c| c.dist(at) < 0.05), "{only:?} {q:?}");
                assert!(v.on_face(at).dist(q) < 0.1);
            }
        }
    }
}

#[test]
fn only_a_mounting_layout_page_has_views() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    assert!(views(&prj, 0).is_none() && views(&prj, 10_000).is_none());
    prj.layout.enclosures.clear();
    assert!(views(&prj, pi).is_none());
}

/// Roadmap F07.5: a main function names page and column of its device on the mounting layout page.
#[test]
fn a_main_function_refers_to_its_device_in_the_panel_layout() {
    use crate::references::{shown, Reference};
    install();
    let mut prj = demo_project();
    let pi = mounting(&prj);
    let all = |prj: &Project, main: bool| -> Vec<Reference> {
        let an = Analysis::build(prj);
        let e = &prj.layout.enclosures[0];
        let found = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (i, s))).find_map(|(i, s)| {
            let def = prj.symbol(&s.sym)?;
            let placed = e.items.iter().any(|it| it.kind == ItemKind::Device && it.tag == s.tag);
            let wanted = if main { matches!(s.func(&def), Func::Main { mirror: true }) } else { matches!(s.func(&def), Func::Aux(_)) };
            (placed && wanted).then(|| shown(prj, &an.index, i, &def, s))
        });
        found.unwrap()
    };
    let refs = |prj: &Project, main: bool| -> Vec<Reference> { all(prj, main).into_iter().filter(|r| r.page == Some(pi)).collect() };
    assert!(refs(&prj, true).is_empty(), "off in a new project");
    prj.xref.panel_places = true;
    prj.xref.format.prefixes.insert("panel".into(), "%".into());
    let at = refs(&prj, true);
    let [r] = &at[..] else { panic!("one place: {at:?}") };
    assert!(r.text.starts_with(&format!("%{}.", prj.pages[pi].name)), "{r:?}");
    assert!(prj.layout.enclosures[0].items.iter().any(|i| i.id == r.sym_id));
    assert!(refs(&prj, false).is_empty(), "a contact refers to its main function alone");
    // Another page of the same enclosure is a second place; where only the first reference is wanted, it is left out.
    let id = prj.new_id();
    let kind = prj.pages[pi].kind;
    prj.pages.push(Page::new(id, "99", "", kind));
    let second = |prj: &Project| all(prj, true).iter().filter(|r| r.text.starts_with("%99.")).count();
    assert_eq!((refs(&prj, true).len(), second(&prj)), (1, 1));
    prj.xref.first_only = true;
    assert_eq!((refs(&prj, true).len(), second(&prj)), (1, 0));
    prj.pages.remove(pi);
    assert_eq!(second(&prj), 1);
}

/// The places are kept with the index: the one built after a device moved gives the new place.
#[test]
fn a_moved_device_is_referred_to_at_its_new_place() {
    install();
    let mut prj = demo_project();
    prj.xref.panel_places = true;
    let i = prj.layout.enclosures[0].items.iter().position(|i| i.kind == ItemKind::Device && i.face == Face::Plate).unwrap();
    let tag = prj.layout.enclosures[0].items[i].tag.clone();
    let mut db = crate::index::IndexDb::default();
    let place = |prj: &Project, db: &mut crate::index::IndexDb| crate::references::panel_places(prj, &db.build(prj), &tag)[0].pos;
    let before = place(&prj, &mut db);
    prj.layout.enclosures[0].items[i].x += 10.0;
    assert!(place(&prj, &mut db).x > before.x);
}

/// What a page draws as text, the pages its links lead to.
#[derive(Default)]
struct Texts {
    texts: Vec<(P, String, Ink)>,
    links: Vec<(P, P, usize)>,
}

impl Draw for Texts {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, pos: P, text: &str, _: f32, _: Anchor, _: VAnchor, ink: Ink) {
        self.texts.push((pos, text.into(), ink));
    }
    fn link(&mut self, a: P, b: P, page: usize) {
        self.links.push((a, b, page));
    }
}

/// Roadmap F07.5, the other direction: the legend lists every device with the places of its main functions.
#[test]
fn the_legend_refers_to_the_main_functions() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    let drawn = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Texts::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        (d, an)
    };
    let (before, an) = drawn(&prj);
    assert!(references(&prj, &an.index, pi).is_empty() && reference_targets(&prj, &an.index, pi).is_empty(), "off in a new project");
    assert!(!before.texts.iter().any(|t| t.2 == Ink::CrossRef));
    let scale = views(&prj, pi).unwrap().1[0].scale();

    prj.xref.panel_mains = true;
    let (after, an) = drawn(&prj);
    let listed = references(&prj, &an.index, pi);
    let devices = prj.layout.enclosures[0].items.iter().filter(|i| i.kind == ItemKind::Device && i.terminal.is_empty() && !i.tag.is_empty()).count();
    assert_eq!(listed.len(), devices);
    // Every one with a main function names its page, in the legend and as a link.
    let targets = reference_targets(&prj, &an.index, pi);
    let mut found = 0;
    for (_, tag, refs) in &listed {
        let mains = an.index.devices.get(tag).map_or(&[][..], |d| &d.mains[..]);
        assert_eq!(refs.is_empty(), mains.is_empty(), "{tag}");
        for r in refs {
            let main = mains.iter().find(|l| l.sym_id == r.sym_id).unwrap();
            assert_eq!(r.page, Some(main.page));
            let (area, ..) = targets.iter().find(|t| t.1 == main.page && t.2 == r.sym_id).unwrap();
            assert!(after.texts.iter().any(|t| t.2 == Ink::CrossRef && t.1 == r.text && area.contains(t.0)), "{r:?}");
            assert!(after.links.iter().any(|l| l.2 == main.page && area.expand(0.1).contains(l.0) && area.expand(0.1).contains(l.1)), "{r:?}");
            found += 1;
        }
    }
    assert!(found > 5, "{found}");
    // The views the editor works with are those of the page drawn, with the wider legend.
    assert!(views(&prj, pi).unwrap().1[0].scale() >= scale);
}

/// A device without a main function of its own is found at its device box.
#[test]
fn a_device_drawn_as_a_box_is_referred_to_at_its_box() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    prj.xref.panel_mains = true;
    let mut idx = crate::index::Index::build(&prj);
    let all = references(&prj, &idx, pi);
    let (_, tag, refs) = all.iter().find(|r| !r.2.is_empty()).unwrap();
    let d = idx.devices.get_mut(tag).unwrap();
    d.boxes = std::mem::take(&mut d.mains);
    assert_eq!(&crate::references::of_mounted(&prj, &idx, pi, tag), refs);
}

/// A device whose tag fits it has no number: it stands in the legend by its tag, and the legend stays on the page.
#[test]
fn the_legend_with_references_lists_devices_without_a_number() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    prj.xref.panel_mains = true;
    let e = &mut prj.layout.enclosures[0];
    let i = e.items.iter().position(|i| i.kind == ItemKind::Device && i.tag.ends_with("-K1")).unwrap();
    e.items[i].w = 400.0;
    let e = prj.layout.enclosures[0].clone();
    let tag = &e.items[i].tag;
    let frame = crate::frame::of_page(&prj, pi);
    let s = lay_out(&prj, &e, None, "", &frame);
    assert!(!s.numbers.contains_key(&e.items[i].id));
    let row = s.legend.iter().find(|r| r.tags.iter().any(|t| t == tag)).unwrap();
    assert!(row.text.ends_with("-K1") && !row.text.contains("  "), "{}", row.text);
    let an = Analysis::build(&prj);
    let right = drawing_area(&frame).max.x;
    assert!(reference_targets(&prj, &an.index, pi).iter().all(|(r, ..)| r.max.x <= right));
}

/// Only as many rows of the legend are drawn as there are places for.
#[test]
fn the_legend_leaves_out_the_rows_without_a_place() {
    let prj = demo_project();
    let pi = mounting(&prj);
    let mut s = lay_out(&prj, &prj.layout.enclosures[0], None, "", &crate::frame::of_page(&prj, pi));
    s.legend = (1..=20).map(|i| LegendRow { text: format!("{i}  -K{i}"), tags: Vec::new() }).collect();
    (s.legend_rows, s.columns) = (4, 2);
    let mut d = Texts::default();
    s.draw_legend(&mut d, 0.0);
    assert_eq!(d.texts.len(), 1 + 8);
}
