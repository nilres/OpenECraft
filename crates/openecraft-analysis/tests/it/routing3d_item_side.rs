//! Wires to a device on the side of an item (F16.4).

use openecraft_core::analysis::Analysis;
use openecraft_core::model::panel::Side;
use openecraft_core::panel::{self, item_surfaces, ItemKind, PanelItem};
use openecraft_core::parts::vec3::dist;
use openecraft_core::sample::demo_project;

/// The wires between the plate and a contactor on each side of a box: they end at its connection points, and their length is
/// the way through the cable ducts, the way up to both ends and the reserve.
#[test]
fn a_wire_runs_to_a_device_on_the_side_of_an_item() {
    for side in Side::ALL {
        let mut prj = demo_project();
        let host = prj.new_id();
        let carrier = PanelItem { id: host, kind: ItemKind::Accessory, x: 330.0, y: 560.0, w: 120.0, h: 120.0, d: 120.0, ..Default::default() };
        prj.layout.enclosures[0].items.push(carrier);
        let on = item_surfaces::add_surface(&mut prj, 0, host, side).unwrap();
        let device = prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-K1").unwrap();
        (device.face, device.x, device.y, device.seated_on_rail) = (on, 10.0, 10.0, false);
        let id = device.id;
        // The route of the wire -Q1:6 – -K1:5 with its length, checked at both ends.
        let laid = |prj: &openecraft_core::model::Project| {
            let an = Analysis::build(prj);
            let e = &prj.layout.enclosures[0];
            let (lo, hi) = panel::item_box(e, e.item(id).unwrap());
            let ends: Vec<_> = an.wiring.iter().filter(|w| w.items.0 == id || w.items.1 == id).collect();
            assert!(ends.len() >= 5, "{side:?}: {}", ends.len());
            for w in &ends {
                let at = if w.items.1 == id { w.terminals.1 } else { w.terminals.0 }.unwrap();
                assert!((0..3).all(|k| (lo[k] - 0.1..=hi[k] + 0.1).contains(&at[k])), "{side:?} {} – {}: {at:?} not in {lo:?} {hi:?}", w.from, w.to);
            }
            let w = ends.iter().find(|w| w.from == "-Q1:6" && w.to == "-K1:5").unwrap();
            let (a, b) = (w.terminals.0.unwrap(), w.terminals.1.unwrap());
            let more = w.length - w.route.plate_length;
            assert!(w.route.via_ducts && w.length > dist(a, b), "{side:?}: {}", w.length);
            // Up to its connection points and the reserve; nowhere around the cabinet.
            assert!(more >= (a[2] - b[2]).abs() && more < 2.0 * e.depth && w.length < 2.0 * (e.width + e.height), "{side:?}: {} on a way of {}", w.length, w.route.plate_length);
            let it = an.routing.item("-Q1:6|-K1:5").unwrap();
            assert!(it.routed() && (it.length - w.length).abs() < 0.1, "{side:?}: {:?}", it.status);
            b
        };
        let before = laid(&prj);
        // The box moved to the left takes the device and the end of the wire along.
        prj.layout.enclosures[0].items.iter_mut().find(|i| i.id == host).unwrap().x -= 40.0;
        let after = laid(&prj);
        assert!((before[0] - after[0] - 40.0).abs() < 0.1 && (before[1] - after[1]).abs() < 0.1, "{side:?}: {before:?} {after:?}");
    }
}
