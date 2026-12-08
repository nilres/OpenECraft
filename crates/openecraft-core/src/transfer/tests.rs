use super::*;
use crate::geom::p;
use crate::graphics::Layer;
use crate::model::frame::PlotFrame;
use crate::model::forms::Form;
use crate::sample::demo_project;
use crate::symlib::UserSymbol;

fn user_symbol(key: &str, name: &str) -> UserSymbol {
    UserSymbol { key: key.into(), name: name.into(), ..Default::default() }
}

/// The demo project with a page that uses a symbol both projects define, one only it
/// defines, a frame and a title block of its own and a text on a layer of its own.
fn source() -> (Project, u64) {
    let mut src = demo_project();
    src.symbols.push(user_symbol("user:shared", "Source drawing"));
    src.symbols.push(user_symbol("user:only_source", "Only in the source"));
    src.forms.frames.push(PlotFrame { name: "Source frame".into(), title_block: "Source block".into(), ..Default::default() });
    src.forms.frames.push(PlotFrame { name: "Both frame".into(), columns: 4, ..Default::default() });
    src.forms.title_blocks.push(Form { name: "Source block".into(), items: Vec::new() });
    src.layers.push(Layer { name: "Notes".into(), ..Default::default() });
    let i = src.pages.iter().position(|pg| pg.kind == PageKind::Schematic && !pg.symbols.is_empty()).unwrap();
    let (a, b, t) = (src.new_id(), src.new_id(), src.new_id());
    let pg = &mut src.pages[i];
    pg.frame = "Source frame".into();
    pg.symbols.push(SymbolInst { id: a, sym: "user:shared".into(), pos: p(300.0, 40.0), ..Default::default() });
    pg.symbols.push(SymbolInst { id: b, sym: "user:only_source".into(), pos: p(320.0, 40.0), ..Default::default() });
    pg.texts.push(TextItem { id: t, pos: p(300.0, 60.0), text: "note".into(), layer: "Notes".into(), ..Default::default() });
    let id = pg.id;
    (src, id)
}

/// A project of another standard: its own drawing of `user:shared` and its own
/// `Both frame`.
fn target() -> Project {
    let mut to = Project::new_default();
    to.symbols.push(user_symbol("user:shared", "Target drawing"));
    to.forms.frames.push(PlotFrame { name: "Both frame".into(), columns: 12, ..Default::default() });
    to
}

fn ids_of(pg: &Page) -> Vec<u64> {
    std::iter::once(pg.id).chain(crate::options::item_ids(pg)).collect()
}

#[test]
fn a_copied_page_gets_new_ids_and_the_targets_standard_and_the_source_is_unchanged() {
    let (src, page) = source();
    let before = src.clone();
    let mut to = target();
    let used: BTreeSet<u64> = to.object_ids().into_iter().collect();
    let first = to.next_id;
    let original = src.pages.iter().find(|pg| pg.id == page).unwrap().clone();

    let end = to.pages.len();
    let r = copy_pages(&src, &[page], &mut to, end).unwrap();
    assert_eq!(src, before, "the source is unchanged");
    assert_eq!(r.pages.len(), 1);
    let pg = to.pages.iter().find(|pg| pg.id == r.pages[0]).unwrap();

    // New ids of the target: none was in use there, every one from its counter.
    let ids = ids_of(pg);
    assert_eq!(ids.len(), ids_of(&original).len());
    assert!(ids.iter().all(|id| !used.contains(id) && crate::objectid::counter_of(*id) >= first));
    let all = to.object_ids();
    assert_eq!(all.len(), all.iter().collect::<BTreeSet<_>>().len(), "no id twice in the target");
    assert_eq!(pg.symbols.len(), original.symbols.len());
    assert_eq!(pg.wires.len(), original.wires.len());

    // The target's drawing of `user:shared` is kept and used; no second copy of it.
    let shared: Vec<&UserSymbol> = to.symbols.iter().filter(|s| s.key.starts_with("user:shared")).collect();
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].name, "Target drawing");
    assert!(pg.symbols.iter().any(|s| s.sym == "user:shared"));
    assert_eq!(to.symbol("user:shared").unwrap().name, "Target drawing");
    assert!(!r.symbols.contains(&"user:shared".to_string()));
}

#[test]
fn definitions_the_target_lacks_come_with_the_page() {
    let (src, page) = source();
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    // A symbol only the source has.
    assert_eq!(r.symbols, vec!["user:only_source".to_string()]);
    assert_eq!(to.symbol("user:only_source").unwrap().name, "Only in the source");
    // The frame and the title block it names, and the layer of the text.
    assert_eq!(r.frames, vec!["Source frame".to_string()]);
    assert_eq!(r.title_blocks, vec!["Source block".to_string()]);
    assert_eq!(r.layers, vec!["Notes".to_string()]);
    assert!(to.forms.title_blocks.iter().any(|f| f.name == "Source block"));
    // The parts of the devices on the page, which the empty target lacked.
    assert!(!r.parts.is_empty());
    assert!(r.parts.iter().all(|n| to.parts.iter().any(|p| &p.number == n)));
    assert!(to.pages.iter().any(|pg| pg.id == r.pages[0] && pg.frame == "Source frame"));

    // A frame of the same name in the target stays the target's.
    let mut src = src;
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    src.pages[i].frame = "Both frame".into();
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.frames.is_empty());
    assert_eq!(to.forms.frames.iter().filter(|f| f.name == "Both frame").map(|f| f.columns).collect::<Vec<_>>(), vec![12]);
}

#[test]
fn a_part_of_the_target_stays_the_targets() {
    let (src, page) = source();
    let mut to = target();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let used: BTreeSet<&str> = src.pages[i].symbols.iter().filter_map(|s| src.devices.get(&s.tag)).flat_map(|d| d.parts.iter().map(|p| p.number.as_str())).collect();
    let number = used.iter().next().expect("the page has a device with a part").to_string();
    let mut own = src.parts.iter().find(|p| p.number == number).unwrap().clone();
    own.description = "The target's own".into();
    to.parts.push(own);
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(!r.parts.contains(&number));
    let kept: Vec<&Part> = to.parts.iter().filter(|p| p.number == number).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].description, "The target's own");
}

#[test]
fn copied_pages_keep_their_names_unless_taken_and_are_not_released() {
    let (mut src, page) = source();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    src.pages[i].locked = true;
    let name = src.pages[i].name.clone();
    let mut to = target();
    let r = copy_pages(&src, &[page, page], &mut to, 0).unwrap();
    assert_eq!(r.pages.len(), 2);
    assert_eq!(to.pages[0].name, name);
    assert_ne!(to.pages[1].name, name);
    assert!(to.pages[..2].iter().all(|pg| !pg.locked));
    assert_eq!(to.pages[..2].iter().map(|pg| pg.id).collect::<Vec<_>>(), r.pages);
}

#[test]
fn pages_of_the_panel_layout_stay_in_their_project() {
    let src = demo_project();
    let mounting = src.pages.iter().find(|pg| matches!(pg.kind, PageKind::Mounting(_))).unwrap().id;
    let mut to = target();
    let before = to.clone();
    assert!(copy_pages(&src, &[mounting], &mut to, 0).is_err());
    assert!(copy_pages(&src, &[], &mut to, 0).is_err());
    assert!(copy_pages(&src, &[u64::MAX], &mut to, 0).is_err());
    assert_eq!(to, before);
}

#[test]
fn copied_objects_get_new_ids_and_free_tags_in_the_target() {
    let (src, page) = source();
    let before = src.clone();
    // The target already has the devices of the page: the copies get new numbers.
    let mut to = src.clone();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let coil = src.pages[i].symbols.iter().find(|s| !s.tag.is_empty() && src.symbol(&s.sym).is_some_and(|d| matches!(d.func, crate::symbols::Func::Main { .. }))).unwrap();
    let sel: BTreeSet<u64> = [coil.id].into();
    let target_page = to.pages[i].id;
    let r = copy_objects(&src, page, &sel, &mut to, target_page, Some(p(200.0, 200.0))).unwrap();
    assert_eq!(src, before);
    assert_eq!(r.objects.len(), 1);
    let new = to.pages[i].symbols.iter().find(|s| r.objects.contains(&s.id)).unwrap();
    assert!(!src.object_ids().contains(&new.id));
    assert_ne!(new.tag, coil.tag);
    assert!(r.symbols.is_empty(), "the target has every definition");

    // Nothing chosen, or a released target page.
    assert!(copy_objects(&src, page, &BTreeSet::new(), &mut to, target_page, None).is_err());
    to.pages[i].locked = true;
    assert!(copy_objects(&src, page, &sel, &mut to, target_page, None).is_err());
}
