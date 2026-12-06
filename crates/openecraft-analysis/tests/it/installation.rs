use openecraft_core::installation::*;

use openecraft_core::issue::Severity;
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_core::panel::{self, Face};

/// The electrical room example: room +ER1 with the line-up +CAB1, whose -F2 (10 A)
/// feeds a service socket.
fn room() -> (Project, usize) {
    let prj = openecraft_core::sample::example("electrical_room").unwrap();
    let ri = prj.layout.enclosures.iter().position(|e| e.is_room() && e.name.ends_with("ER1")).unwrap();
    (prj, ri)
}

/// A point of the plant `off` mm in front of the middle of wall `n` of the room.
fn before_wall(prj: &Project, ri: usize, n: u16, off: f32) -> [f32; 2] {
    let e = &prj.layout.enclosures[ri];
    let w = panel::side(e, Face::Wall(n)).unwrap();
    let mid = [(w.a[0] + w.b[0]) / 2.0 + w.normal[0] * off, (w.a[1] + w.b[1]) / 2.0 + w.normal[1] * off];
    let q = panel::site_poses(prj)[ri].apply([mid[0], 0.0, mid[1]]);
    [q[0], q[2]]
}

/// The protective device of the service socket of the electrical room.
fn f2(prj: &Project) -> String {
    breakers(prj, &Netlist::build(prj, true)).into_iter().find(|b| b.tag.ends_with("-F2")).unwrap().tag
}

/// The problems (not infos) of the check that name one of `tags`.
fn problems_of(prj: &Project, tags: &[&String]) -> Vec<String> {
    let an = openecraft_analysis::checked_analysis(prj);
    an.issues.iter().filter(|i| i.severity != Severity::Info).map(|i| i.message()).filter(|m| tags.iter().any(|t| m.contains(t.as_str()))).collect()
}

#[test]
fn an_intermediate_switch_at_the_end_keeps_its_travellers_open() {
    let (mut prj, ri) = room();
    let f2 = f2(&prj);
    let a = { let q = before_wall(&prj, ri, 2, 200.0); add_device(&mut prj, &f2, "GEN.SW-2WAY-UP", ri, q, &Options::default()) }.unwrap();
    let opts = Options { from: Some(a.clone()), ..Default::default() };
    let k = { let q = before_wall(&prj, ri, 3, 200.0); add_device(&mut prj, &f2, "GEN.SW-INTER-UP", ri, q, &opts) }.unwrap();
    let s = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.tag == k).unwrap();
    assert!(!s.values.contains_key(openecraft_core::netlist::UNUSED_PINS));
    assert!(problems_of(&prj, &[&k]).iter().any(|m| m.contains("Open connection point")));
}
