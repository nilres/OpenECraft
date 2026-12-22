use openecraft_core::sample::*;
use openecraft_core::index::Index;
use openecraft_core::analysis::Analysis;

use openecraft_core::model::*;

fn checked(key: &str) -> (Project, Analysis) {
    let prj = example(key).unwrap_or_else(|| panic!("example {key}"));
    let an = openecraft_analysis::checked_analysis(&prj);
    (prj, an)
}

#[test]
fn building_services_route_from_room_to_room() {
    use openecraft_core::model::panel::Opening;
    use openecraft_core::routing3d::RouteKind;
    let (prj, an) = checked("building_services");
    let l = &prj.layout;
    let room = |name: &str| l.enclosures.iter().position(|e| e.is_room() && e.name == name).expect(name);
    let (hr, tr) = (room("+HR"), room("+TR"));
    // Manufacturer parts from the catalogs of the parts server.
    for part in ["HAG.LT0057", "HAG.LT056", "HAG.LT253", "HAG.ECR300C", "VIC.PMP482505010", "VIC.PIN482601000", "VIC.BPP900450100", "PYL.US5000", "DEH.952515"] {
        assert!(prj.parts.iter().any(|p| p.number == part), "{part}");
    }
    // The residual current device carries its signal contact beside it on the rail;
    // its NC contact switches the trip lamp.
    let f10 = "=ESS+ACD-F10";
    assert_eq!(openecraft_core::parts::attached_to(&prj, None, f10, "HAG.CZ001").map(|p| p.number.clone()).as_deref(), Some("HAG.CDA440D"));
    let (ei, it) = openecraft_core::panel::locate(&prj, f10).expect("-F10 placed");
    assert_eq!((l.enclosures[ei].name.as_str(), it.w), ("+ACD", 79.0));
    assert!(openecraft_core::panel::device_points(&prj, it).iter().any(|p| p.pin == "21" && p.pos[0] < it.x + 9.0));
    let f10s: Vec<_> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag.ends_with("-F10")).map(|s| (s.tag.clone(), s.sym.clone(), s.pins.clone())).collect();
    assert!(f10s.iter().any(|(_, sym, pins)| sym == "nc" && pins == &["21", "22"]), "{f10s:?}");
    // Sections in two levels, the pages numbered after them.
    assert!(prj.sections.iter().any(|s| s.parent != 0));
    assert!(prj.pages.iter().any(|p| p.name == "2.1.1") && prj.pages.iter().any(|p| p.name == "7.2.4"), "{:?}", prj.pages.iter().map(|p| &p.name).collect::<Vec<_>>());
    // Two building entries lead into the house connection room, wall penetrations on.
    let entries = l.enclosures[hr].items.iter().filter(|i| i.opening == Opening::Entry).count();
    assert_eq!(entries, 2);
    assert!(openecraft_core::panel::wall_links(&prj).iter().filter(|w| (w.from, w.to) == (hr, tr)).count() >= 2);
    // The house connection box is an enclosure with a hinged cover on the left wall of
    // the room, above the cable entry, the NH fuse base and the PEN terminal block in it.
    let hak = l.enclosures.iter().position(|e| e.name == "+HAK").expect("+HAK");
    assert_eq!(openecraft_core::panel::room_of(l, hak), Some(hr));
    assert_eq!(l.enclosures[hak].build.system, openecraft_core::parts::mechanics::HOUSE_CONNECTION_SYSTEM);
    assert!(openecraft_core::panel::components(&l.enclosures[hak]).iter().any(|c| c.role == openecraft_core::panel::Role::Door));
    for tag in ["=GRID+HAK-F1", "=GRID+HAK-X0"] {
        assert_eq!(openecraft_core::panel::locate(&prj, tag).map(|(k, _)| k), Some(hak), "{tag}");
    }
    // The supply cable comes in through its building entry, through the room and up
    // through the bottom of the box; the main cable leaves it through its top.
    let w1 = an.routing.item("=GRID-W1").expect("W1 routed");
    assert!(w1.routed() && w1.enclosures.contains(&hr) && w1.enclosures.contains(&hak), "{:?} {:?}", w1.status, w1.enclosures);
    assert!(w1.ends.iter().any(|e| e.item.is_some_and(|id| l.enclosures[hr].item(id).is_some_and(|i| i.opening == Opening::Entry))));
    let w2 = an.routing.item("=GRID-W2").expect("W2 routed");
    assert!(w2.routed() && w2.enclosures.contains(&hak), "{:?}", w2.status);
    let leaves = |c: &openecraft_core::routing3d::RoutedItem| c.legs.iter().find(|leg| leg.enclosure == hak).map(|leg| (leg.points[0][1], leg.points[leg.points.len() - 1][1]));
    let (bottom, top) = (l.enclosures[hak].height, 0.0);
    let pos = openecraft_core::panel::positions(l);
    let (a, b) = leaves(w1).expect("W1 in the box");
    assert!((a - pos[hak][1] - bottom).abs() < 20.0 || (b - pos[hak][1] - bottom).abs() < 20.0, "W1 through the bottom: {a} {b}");
    let (a, b) = leaves(w2).expect("W2 in the box");
    assert!((a - pos[hak][1] - top).abs() < 20.0 || (b - pos[hak][1] - top).abs() < 20.0, "W2 through the top: {a} {b}");
    // The main earthing busbar beside it: joined to the PE busbar of the main
    // distribution by the main bonding conductor, and to the lug of the foundation earth
    // electrode coming out of the wall right below it.
    let md = l.enclosures.iter().position(|e| e.name == "+MD").expect("+MD");
    let w3 = an.routing.item("=GRID-W3").expect("W3 routed");
    assert!(w3.routed() && w3.enclosures.contains(&md) && w3.enclosures.contains(&hr), "{:?} {:?}", w3.status, w3.enclosures);
    let (bar, lug) = (openecraft_core::panel::locate(&prj, "=GRID+HR-X1").expect("busbar"), openecraft_core::panel::locate(&prj, "=GRID+HR-E1").expect("lug"));
    assert!(bar.0 == hr && lug.0 == hr);
    let (bar, lug) = (bar.1, lug.1);
    assert!(lug.x >= bar.x && lug.x + lug.w <= bar.x + bar.w && lug.y >= bar.y + bar.h, "{lug:?} {bar:?}");
    assert_eq!(lug.y + lug.h, l.enclosures[hr].height, "out of the wall at the floor");
    assert!(an.routing.items.iter().any(|i| i.key == "=GRID+HR-X1:1|=GRID+HR-E1:1" && i.routed()));
    // The feeders of the main distribution and the water pipe pass into the technical room.
    for tag in ["=MD-W11", "=MD-W12", "=MD-W13"] {
        let c = an.routing.item(tag).expect(tag);
        assert!(c.routed() && c.enclosures.contains(&hr) && c.enclosures.contains(&tr), "{tag}: {:?} {:?}", c.status, c.enclosures);
    }
    // They pass their wall penetration side by side, a centimetre between them.
    let passes: Vec<(openecraft_core::parts::vec3::V3, f32)> = ["=MD-W11", "=MD-W12", "=MD-W13"].iter().map(|tag| an.routing.item(tag).expect(tag)).map(|c| (*c.legs[1].points.last().expect("through the room"), c.diameter)).collect();
    for (i, (q, d)) in passes.iter().enumerate() {
        assert!(passes[..i].iter().all(|(o, e)| openecraft_core::parts::vec3::dist(*q, *o) >= (d + e) / 2.0 + 9.0), "{passes:?}");
    }
    let pipes: Vec<_> = an.routing.items.iter().filter(|i| i.kind == RouteKind::Tube).collect();
    assert!(pipes.iter().all(|i| i.routed()), "{pipes:#?}");
    assert!(pipes.iter().any(|i| i.enclosures == [hr, tr]), "the pipe into the storage tank");
    // Compressed air, heating water and hot water in their own pipes, the compressor
    // and the heat pump fed from the pump cabinet.
    let media: std::collections::BTreeSet<_> = prj.pages.iter().flat_map(|p| &p.wires).filter_map(|w| w.medium).collect();
    use openecraft_core::model::fluid::Medium;
    assert!([Medium::Water, Medium::CompressedAir, Medium::HeatingWater, Medium::HotWater].iter().all(|m| media.contains(m)), "{media:?}");
    for tag in ["=AIR-W1", "=HEAT-W1", "=HEAT-W2", "=HEAT-W3"] {
        assert!(an.routing.item(tag).is_some_and(|c| c.routed() && c.enclosures.contains(&tr)), "{tag}");
    }
    assert!(pipes.len() > 30, "{}", pipes.len());
    // Batteries and network in the 19-inch rack.
    let rack = l.enclosures.iter().position(openecraft_core::panel::is_rack).expect("rack");
    assert_eq!(openecraft_core::panel::rack::occupied(&l.enclosures[rack]).len(), 9);
    // One more from the rear, on the rear rails.
    let rear = openecraft_core::panel::rack::occupied_on(&l.enclosures[rack], openecraft_core::panel::Face::Rear);
    assert_eq!(rear.iter().map(|o| (o.0, o.1)).collect::<Vec<_>>(), vec![(40, 1)]);
    // The BMS cable ends at the CAN port of the battery (a connection point of the
    // part, not the middle of the front); the battery cable carries + and - and parts at
    // both ends: to + and - of the battery, to the fuse F1 and the stud N1 of the
    // negative busbar of the Lynx distributor.
    let pos = openecraft_core::panel::positions(l);
    let point = |tag: &str, pin: &str| {
        let (ei, it) = openecraft_core::panel::locate(&prj, tag).expect(tag);
        let q = openecraft_core::panel::device_points(&prj, it).into_iter().find(|p| p.pin == pin).expect(pin).pos;
        openecraft_core::parts::vec3::add(openecraft_core::panel::face_point(&l.enclosures[ei], it.face, q), pos[ei])
    };
    let bms = an.routing.item("=ESS-W96").expect("=ESS-W96");
    assert!(bms.routed() && bms.ends.iter().any(|e| e.tag == "=ESS+RACK-G1" && e.point == Some(point("=ESS+RACK-G1", "CAN")) && e.cores.is_empty()));
    // So do the DC cables of the inverters.
    for (cable, tag, pins) in [
        ("=ESS-W71", "=ESS+RACK-G1", ["+", "-"]),
        ("=ESS-W71", "=ESS+TR-F1", ["F1", "N1"]),
        ("=ESS-W81", "=ESS+TR-F2", ["F1", "N1"]),
        ("=ESS-W81", "=ESS+TR-T1", ["DC+", "DC-"]),
        ("=ESS-W85", "=ESS+TR-F3", ["F1", "N1"]),
    ] {
        let c = an.routing.item(cable).expect(cable);
        assert!(c.routed(), "{cable}: {:?}", c.status);
        let end = c.ends.iter().find(|e| e.tag == tag).unwrap_or_else(|| panic!("{cable} {tag}: {:?}", c.ends));
        let cores: Vec<_> = pins.iter().map(|p| point(tag, p)).collect();
        assert_eq!(end.cores, cores, "{cable} {tag}");
        let middle = openecraft_core::parts::vec3::add(cores[0], cores[1]).map(|v| v / 2.0);
        assert!(end.point.is_some_and(|q| (0..3).all(|k| (q[k] - middle[k]).abs() < 0.01)), "{tag}: {:?}", end.point);
    }
    // The battery cables leave their battery at the front and run past the others, not
    // through them (a device is passable only where a route leaves it).
    let racked = &l.enclosures[rack];
    let batteries: Vec<_> = racked.items.iter().filter(|i| i.tag.contains("RACK-G")).map(|i| openecraft_core::panel::item_box(racked, i)).collect();
    for cable in ["=ESS-W71", "=ESS-W72", "=ESS-W73", "=ESS-W74"] {
        let c = an.routing.item(cable).expect(cable);
        let (_, points) = c.stretches().into_iter().find(|(leg, _)| *leg == Some(rack)).expect("rack leg");
        for seg in points[1..].windows(2) {
            let mid = [0, 1, 2].map(|k| (seg[0][k] + seg[1][k]) / 2.0 - pos[rack][k]);
            assert!(!batteries.iter().any(|(lo, hi)| (0..3).all(|k| mid[k] > lo[k] && mid[k] < hi[k])), "{cable}: {seg:?}");
        }
    }
    // Each of them through a cable gland of its own in the roof of the rack.
    let mut tops: Vec<[i32; 3]> = ["=ESS-W71", "=ESS-W72", "=ESS-W73", "=ESS-W74"]
        .iter()
        .map(|cable| {
            let (_, points) = an.routing.item(cable).unwrap().stretches().into_iter().find(|(leg, _)| *leg == Some(rack)).unwrap();
            let q = points.iter().min_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
            [0, 1, 2].map(|k| q[k].round() as i32)
        })
        .collect();
    tops.sort_unstable();
    tops.dedup();
    assert_eq!(tops.len(), 4, "{tops:?}");
    // The plate view of a cabinet shows the legs of its line-up only: the cable from
    // the main distribution to the PLC cabinet stays on the plate of each.
    let w11 = an.routing.item("=MD-W11").expect("=MD-W11");
    assert_eq!(w11.legs.len(), 4, "{:?}", w11.enclosures);
    for name in ["+MD", "+CC1"] {
        let ei = l.enclosures.iter().position(|e| e.name == name).expect(name);
        let lineup = openecraft_core::panel::lineup_of(l, ei);
        let x = (pos[lineup[0]][0], lineup.iter().map(|&k| pos[k][0] + l.enclosures[k].width).fold(0.0, f32::max));
        let points: Vec<_> = w11.stretches_in_lineup(l, ei).concat();
        assert!(!points.is_empty() && points.iter().all(|q| q[0] >= x.0 && q[0] <= x.1), "{name}: {points:?}");
    }
    // PLC cards and EtherCAT terminals, NH fuse switches of three sizes.
    let plc = an.report(&prj, ReportKind::PlcAssignment).unwrap();
    for addr in ["I0.0", "Q0.1", "IW66", "DI4", "DO2"] {
        assert!(plc.rows.iter().any(|r| r.contains(&addr.to_string())), "{addr}");
    }
    let idx = Index::build(&prj);
    let devices = openecraft_core::singleline::devices(&prj, &idx);
    assert!(devices.iter().filter(|d| d.status == openecraft_core::singleline::Status::Engineered).count() >= 12);
}
