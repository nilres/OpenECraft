use super::*;
use crate::{cells, rows_in, shipped, target, tree, ViewParams, ViewRows};
use openecraft_core::forms::{ReportColumn, ViewDef};
use openecraft_core::harness::{End, ExtraPart, Fixing, Place, Protection};
use openecraft_core::sample::demo_project;

fn view() -> ViewDef {
    let mut def = shipped().into_iter().find(|v| v.name == "harness_items").unwrap();
    def.columns = HARNESS_NAMES.iter().map(|n| ReportColumn { format: n.to_string(), ..Default::default() }).collect();
    def
}

fn rows(prj: &Project) -> ViewRows {
    let found = rows_in(prj, &Index::build(prj), Some(&Analysis::build(prj)), &view()).unwrap();
    assert_eq!(found.error, None);
    found
}

fn of(rows: &ViewRows, kind: HarnessKind) -> Vec<&HarnessItem> {
    rows.rows.iter().filter_map(|r| r.harness_item()).filter(|h| h.kind == kind).collect()
}

/// The demo with a protection on every segment, a fixing on the first one and an accessory of its harness.
fn fitted() -> Project {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let topology = an.harness_topology(&prj, &prj.harnesses[0]);
    let (segment, node) = (topology.segments[0].name.clone(), topology.nodes[0].name.clone());
    let h = &mut prj.harnesses[0];
    h.protections = vec![Protection { id: 1, name: "P1".into(), part: "GEN.TAPE".into(), end: 1.0, ..Default::default() }];
    h.fixings = vec![Fixing { id: 2, name: "F1".into(), segment: Place::Name(segment), ..Default::default() }];
    h.parts = vec![ExtraPart { part: "GEN.BAG".into(), count: 2, node: Place::Name(node), ..Default::default() }];
    h.ends = vec![End::default()];
    prj
}

#[test]
fn a_harness_lists_its_wires_connectors_and_parts() {
    let prj = fitted();
    let an = Analysis::build(&prj);
    let found = rows(&prj);
    let tag = &prj.harnesses[0].tag;
    let wires = an.harness_wires(&prj, &prj.harnesses[0]);
    assert!(!wires.is_empty());
    assert_eq!(of(&found, HarnessKind::Harness).iter().map(|h| (&h.name, h.count)).collect::<Vec<_>>(), [(tag, wires.len())]);
    let listed: Vec<String> = of(&found, HarnessKind::Wire).iter().map(|h| h.name.clone()).collect();
    assert_eq!(listed, wires.iter().map(|w| format!("{} – {}", harness::joined(&w.from), harness::joined(&w.to))).collect::<Vec<_>>());
    let connectors: Vec<String> = of(&found, HarnessKind::Connector).iter().map(|h| h.name.clone()).collect();
    assert_eq!(connectors, harness::connectors(&wires).into_iter().map(|c| c.device).collect::<Vec<_>>());
    let part = of(&found, HarnessKind::Part)[0];
    assert_eq!((part.title().starts_with("2  ×  GEN.BAG"), part.count), (true, 2));

    // Every row has a key of its own and is in its group.
    let keys: BTreeSet<String> = found.rows.iter().map(|r| format!("{:?}", r.object)).collect();
    assert_eq!(keys.len(), found.rows.len());
    let groups = tree(&prj, &view(), &found, &ViewParams::default()).unwrap();
    assert_eq!((groups.children.len(), groups.count), (1, found.rows.len()));
    assert_eq!(groups.children[0].children.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["connector", "fixing", "harness", "part", "protection", "wire"]);
    let fixing = found.rows.iter().find(|r| r.harness_item().unwrap().kind == HarnessKind::Fixing).unwrap();
    assert_eq!(cells(&prj, &view(), fixing)[..3], [tag.clone(), "fixing".into(), "F1".into()]);
}

/// A wire leads to what is drawn of its connection, a protection of the whole harness to all of them.
#[test]
fn the_rows_lead_to_the_pages() {
    let prj = fitted();
    let (an, idx) = (Analysis::build(&prj), Index::build(&prj));
    let found = rows(&prj);
    for (item, w) in of(&found, HarnessKind::Wire).iter().zip(an.harness_wires(&prj, &prj.harnesses[0]).iter()) {
        let c = an.connections.iter().find(|c| c.key == w.key).unwrap();
        assert!(!item.places.is_empty());
        if !c.wires.is_empty() {
            assert_eq!(item.places.iter().collect::<BTreeSet<_>>(), c.wires.iter().collect::<BTreeSet<_>>());
        }
    }
    for c in of(&found, HarnessKind::Connector) {
        assert!(c.places.iter().all(|&(p, id)| prj.pages[p].symbols.iter().any(|s| s.id == id && s.tag == c.name)), "{}", c.name);
    }
    let all = &of(&found, HarnessKind::Harness)[0].places;
    assert_eq!(&of(&found, HarnessKind::Protection)[0].places, all);
    assert!(of(&found, HarnessKind::Fixing)[0].places.iter().all(|p| all.contains(p)));
    let first = found.rows.iter().find(|r| r.harness_item().unwrap().kind == HarnessKind::Wire).unwrap();
    assert_eq!(target(&idx, &crate::CableWires::new(), first), first.harness_item().unwrap().places.first().copied());
}

/// Two cores between the same connection points have one key, but each its own wires.
#[test]
fn parallel_cores_lead_to_their_own_wires() {
    let prj = demo_project();
    let mut an = Analysis::build(&prj);
    let mut connections = an.connections.to_vec();
    let i = connections.iter().position(|c| c.harness == prj.harnesses[0].tag).unwrap();
    let mut second = connections[i].clone();
    (connections[i].cable, connections[i].core, connections[i].wires) = ("-W99".into(), "1".into(), vec![(0, 9001)].into());
    (second.cable, second.core, second.wires) = ("-W99".into(), "2".into(), vec![(0, 9002)].into());
    connections.push(second);
    an.connections = std::sync::Arc::new(connections);
    let items = harness_items(&prj, &Index::build(&prj), &an);
    let places = |core: &str| items.iter().find(|h| h.kind == HarnessKind::Wire && h.text == core).unwrap().places.clone();
    assert_eq!((places("-W99:1"), places("-W99:2")), (vec![(0, 9001)], vec![(0, 9002)]));
}

#[test]
fn a_project_without_harnesses_has_no_row_and_the_view_needs_the_analysis() {
    let mut prj = demo_project();
    assert!(rows_in(&prj, &Index::build(&prj), None, &view()).is_err());
    prj.harnesses.clear();
    assert!(rows(&prj).rows.is_empty());
}
