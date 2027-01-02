use super::*;
use crate::harness_export::{processing_rows, rows_of, Source};
use crate::sample::demo_project;
use openecraft_parts::{ConnectionPoint, Exit};

/// Where the columns stand in a row of [`rows_of`].
const BUNDLE: usize = 18;
const TRACK: usize = 21;

#[test]
fn a_place_along_a_polyline() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0]];
    assert_eq!(place(&line, [30.0, 5.0, 9.0]), 30.0);
    assert_eq!(place(&line, [120.0, 20.0, 0.0]), 120.0);
    assert_eq!(place(&[], [1.0; 3]), 0.0);
}

#[test]
fn a_route_joins_a_path_it_runs_along_not_one_it_crosses() {
    let path = [[0.0, 100.0, 0.0], [400.0, 100.0, 0.0]];
    let along = [[50.0, 0.0, 0.0], [50.0, 105.0, 0.0], [300.0, 105.0, 0.0]];
    let at = joins(&along, &path, 20.0).unwrap();
    assert!((105.0..=115.0).contains(&at), "{at}");
    assert_eq!(joins(&[[50.0, 0.0, 0.0], [50.0, 300.0, 0.0]], &path, 20.0), None, "crosses it");
    assert_eq!(joins(&[[50.0, 200.0, 0.0], [300.0, 200.0, 0.0]], &path, 20.0), None, "too far away");
}

#[test]
fn a_track_names_the_ducts_the_wire_fills() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let ways = Ways::new(&prj, &an);
    let mut ducts = 0;
    for (i, w) in an.wiring.iter().enumerate().filter(|(_, w)| w.bundled.is_none() && w.cable.is_empty()) {
        let [_, _, _, track] = ways.of(i, false);
        let doors = [&w.door_routes.0, &w.door_routes.1].into_iter().flatten();
        let filled: std::collections::BTreeSet<u64> = w.stretches().map(|s| s.1).chain(doors).flat_map(|r| &r.runs).map(|r| r.duct).collect();
        let named: std::collections::BTreeSet<&str> = track.split(THEN).filter(|n| !n.is_empty()).collect();
        assert_eq!(named.len(), filled.len(), "{} {}: {track}", w.from, w.to);
        assert!(named.iter().all(|n| n.starts_with("duct ") && n.ends_with(&format!("({})", prj.layout.enclosures[w.enclosure].name))), "{track}");
        ducts += filled.len();
        // From the other end the other way round.
        let [_, _, _, back] = ways.of(i, true);
        assert_eq!(back.split(THEN).collect::<Vec<_>>(), track.split(THEN).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>());
    }
    assert!(ducts > 0);
}

#[test]
fn a_direction_is_given_only_where_the_part_says_it() {
    let mut prj = demo_project();
    let part = prj.parts.iter_mut().find(|p| p.number == "GEN.MCB-1P-C6").unwrap();
    part.connection_points = vec![
        ConnectionPoint { pin: "1".into(), pos: [9.0, 0.0, 10.0], exit: Exit::Up, ..Default::default() },
        ConnectionPoint { pin: "2".into(), pos: [9.0, 90.0, 10.0], exit: Exit::Down, ..Default::default() },
    ];
    let an = Analysis::build(&prj);
    let ways = Ways::new(&prj, &an);
    let mut known = 0;
    for (i, w) in an.wiring.iter().enumerate() {
        let [_, from, to, _] = ways.of(i, false);
        for (end, kind, direction) in [(&w.from, w.ends.0, from), (&w.to, w.ends.1, to)] {
            assert_eq!(direction.is_empty(), kind != EndKind::Exact, "{end}");
            match end.as_str() {
                "-F1:1" => assert_eq!(direction, "up"),
                "-F1:2" => assert_eq!(direction, "down"),
                _ => continue,
            }
            known += 1;
        }
    }
    assert!(known > 0);
}

#[test]
fn a_wire_without_ducts_is_in_the_bundles_of_the_routing() {
    let prj = crate::sample::example("pv_transformer_metering").unwrap();
    let an = Analysis::build(&prj);
    let ways = Ways::new(&prj, &an);
    let mut tied = 0;
    for (i, it) in an.routing.items.iter().enumerate() {
        let Some(wire) = it.wire else { continue };
        let [bundle, ..] = ways.of(wire, false);
        let of: Vec<String> = an.routing.bundles_of(i).iter().map(|b| format!("B{}", b + 1)).collect();
        assert_eq!(bundle, of.join(" "));
        tied += of.len();
    }
    assert!(tied > 0);
    // Until the routing is ready nothing is known.
    let mut an = an;
    an.routes_pending = true;
    let rows = rows_of(&prj, &an, Source::All).unwrap();
    assert!(rows.iter().all(|r| r[BUNDLE].is_empty()));
}

#[test]
fn a_routing_path_is_named_where_the_route_runs_along_it() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let at = panel::positions(&prj.layout);
    let long = |it: &RoutedItem| it.points.windows(2).position(|s| dist(s[0], s[1]) > 150.0);
    let (wire, a, b) = an.routing.items.iter().filter(|it| it.routed() && it.wire.is_some_and(|w| an.wiring[w].bundled.is_none() && an.wiring[w].cable.is_empty())).find_map(|it| it.wire.zip(long(it)).map(|(w, s)| (w, it.points[s], it.points[s + 1]))).expect("a wire with a long stretch");
    let e = an.wiring[wire].enclosure;
    let path = RoutingPath { id: 9001, name: "P1".into(), points: vec![sub(a, at[e]), sub(b, at[e])], width: 20.0, ..Default::default() };
    prj.layout.enclosures[e].paths.push(path);
    let name = format!("path P1 ({})", prj.layout.enclosures[e].name);
    let named = |prj: &Project| Ways::new(prj, &an).of(wire, false)[3].split(THEN).any(|n| n == name);
    assert!(named(&prj));
    // A closed one leads nothing.
    prj.layout.enclosures[e].paths[0].closed = true;
    assert!(!named(&prj));
}

#[test]
fn a_harness_with_its_own_topology_gives_its_segments() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    crate::harness::topology::store(&mut prj, &an, "-WH1").unwrap();
    let an = Analysis::build(&prj);
    let t = crate::harness::topology::of(&prj, &an, "-WH1").unwrap();
    let names: Vec<&str> = t.segments.iter().map(|s| s.name.as_str()).collect();
    let rows = processing_rows(&prj, &an, Some("-WH1")).unwrap();
    // (Without the ID.)
    let tracks: Vec<&str> = rows.iter().map(|r| r[TRACK - 1].as_str()).filter(|t| !t.is_empty()).collect();
    assert!(!tracks.is_empty());
    assert!(tracks.iter().flat_map(|t| t.split(THEN)).all(|s| names.contains(&s)), "{tracks:?}");
}
