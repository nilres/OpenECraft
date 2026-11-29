use super::*;
use crate::params::Args;
use serde_json::Map;

#[test]
fn the_importers_name_their_files_and_options() {
    let all = builtin();
    let epr = all.iter().find(|i| i.name == "epr").unwrap();
    assert!(epr.reads("Haus.EPR") && epr.reads("a.b.epr") && !epr.reads("haus.oec") && !epr.reads("epr"));
    assert_eq!(epr.params.iter().map(|p| p.name.as_ref()).collect::<Vec<_>>(), ["fit", "rooms", "plan_scale"]);
    assert!((epr.run)(b"no project", &Args(&Map::new())).is_err());
    // It says what to know about a file before it reads it.
    assert!(epr.notes.is_some() && epr.notes_of(b"no project").is_err());
}
