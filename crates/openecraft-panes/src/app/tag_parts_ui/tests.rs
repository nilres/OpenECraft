use super::*;
use crate::test_steps::{one_step, refused};

fn session() -> (Session, u64) {
    let mut prj = Project::new_default();
    prj.pages[0].function = "A1".into();
    let mut add = |tag: &str, y: f32| {
        let id = prj.new_id();
        prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "coil".into(), tag: tag.into(), pos: openecraft_core::geom::p(40.0, y), ..Default::default() });
        id
    };
    let id = add("=A1-K1", 40.0);
    add("=A1-K2", 80.0);
    (Session::new(prj, None), id)
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn tag(session: &Session, id: u64) -> String {
    find_symbol(&session.prj, id).unwrap().1.tag.clone()
}

#[test]
fn the_tag_as_shown_and_its_parts_follow_each_other() {
    let (session, id) = session();
    let mut d = Draft::new(&session.prj, id).unwrap();
    assert_eq!((d.typed.as_str(), d.form.structure.get(Aspect::Function)), ("-K1", "A1"));
    d.form.device_mut().counter = "5".into();
    d.show_parts(&session.prj);
    assert_eq!(d.typed, "-K5");
    d.typed = "=B2-U1-3K7.1".into();
    d.read_typed(&session.prj);
    assert_eq!((d.form.structure.get(Aspect::Function), d.form.levels.len()), ("B2", 2));
    assert_eq!(d.form.device_mut().clone(), Level::parse("3K7.1"));
    // Parts that make no tag leave the text as it was.
    d.form.device_mut().letters.clear();
    d.show_parts(&session.prj);
    assert_eq!(d.typed, "=B2-U1-3K7.1");
    assert!(Draft::new(&session.prj, 9999).is_none());
}

#[test]
fn the_parts_are_applied_as_one_step() {
    let (mut session, id) = session();
    let plugins = plugins();
    let mut d = Draft::new(&session.prj, id).unwrap();
    *d.form.structure.get_mut(Aspect::Location) = "CAB1".into();
    d.form.levels.insert(0, Level::parse("U1"));
    d.form.device_mut().subcounter = "2".into();
    one_step(&mut session, "change_tag_parts", |s| d.apply(s, &plugins)).unwrap();
    assert_eq!(tag(&session, id), "=A1+CAB1-U1-K1.2");
    assert!(!d.is_current(&session.prj), "the dialog was for the tag before");
    let mut d = Draft::new(&session.prj, id).unwrap();
    d.form.device_mut().counter = "x".into();
    refused(&mut session, |s| d.apply(s, &plugins));
    let mut off = Plugins::new(Vec::<String>::new());
    off.set_enabled("devices", false);
    d.form.device_mut().counter = "9".into();
    refused(&mut session, |s| d.apply(s, &off));
}
