use openecraft_core::cable_numbering::{apply, plan, Options};
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use std::collections::BTreeSet;

/// Cables with these tags, their definition lines one beside the other in this order.
fn project(tags: &[&str]) -> Project {
    let mut prj = Project::new_default();
    for (i, tag) in tags.iter().enumerate() {
        let (cable, line, x) = (prj.new_id(), prj.new_id(), 20.0 + 20.0 * i as f32);
        prj.cables.push(Cable { id: cable, tag: tag.to_string(), ..Default::default() });
        prj.pages[0].cable_defs.push(CableDef { id: line, a: p(x, 50.0), b: p(x + 10.0, 50.0), cable: tag.to_string(), ..Default::default() });
    }
    prj
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

fn numbered(mut prj: Project, o: &Options) -> Vec<String> {
    let plan = plan(&prj, &drawn(&prj), o);
    apply(&mut prj, &plan);
    // The lines follow their cables.
    let tags: Vec<String> = prj.cables.iter().map(|c| c.tag.clone()).collect();
    assert_eq!(prj.pages[0].cable_defs.iter().map(|d| d.cable.clone()).collect::<Vec<_>>(), tags);
    tags
}

/// The example of E-09-031.
#[test]
fn existing_tags_are_kept_or_all_are_numbered() {
    let tags = ["-W2", "-?W", "-W3", "-W5"];
    assert_eq!(numbered(project(&tags), &Options { keep_existing: true, ..Default::default() }), ["-W2", "-W1", "-W3", "-W5"]);
    assert_eq!(numbered(project(&tags), &Options::default()), ["-W1", "-W2", "-W3", "-W4"]);
    assert_eq!(numbered(project(&tags), &Options { start: 10, step: 5, ..Default::default() }), ["-W10", "-W15", "-W20", "-W25"]);
}

#[test]
fn identifying_letters_are_kept_or_replaced() {
    let tags = ["-WB2", "-WB3", "-WD3", "-?WD3", "-WD5"];
    assert_eq!(numbered(project(&tags), &Options { keep_letters: true, ..Default::default() }), ["-WB1", "-WB2", "-WD1", "-WD2", "-WD3"]);
    assert_eq!(numbered(project(&tags), &Options::default()), ["-W1", "-W2", "-W3", "-W4", "-W5"]);
}

#[test]
fn tags_change_places_and_each_structure_counts_on_its_own() {
    assert_eq!(numbered(project(&["-W2", "-W1"]), &Options::default()), ["-W1", "-W2"]);
    assert_eq!(numbered(project(&["=A1-W7", "=A2-W8", "=A1-W9"]), &Options::default()), ["=A1-W1", "=A2-W1", "=A1-W2"]);
}

#[test]
fn manual_cables_come_first_and_tags_in_use_and_released_cables_stay() {
    let mut prj = project(&["-W5", "-W6", "-W7"]);
    prj.cables[0].generated = true;
    assert_eq!(numbered(prj, &Options { manual_first: true, ..Default::default() }), ["-W3", "-W1", "-W2"]);
    let only = Options { only: BTreeSet::from(["-W6".to_string()]), start: 5, ..Default::default() };
    assert_eq!(numbered(project(&["-W5", "-W6", "-W7"]), &only), ["-W5", "-W6", "-W7"], "5 is taken, 6 is its own");
    let mut prj = project(&["-W5", "-W6"]);
    prj.pages[0].locked = true;
    assert!(plan(&prj, &drawn(&prj), &Options::default()).is_empty());
}
