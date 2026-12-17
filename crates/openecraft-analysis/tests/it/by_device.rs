//! The tables by device (`ByDevice`, roadmap 2.2b PR 2): reports and exports come in the order of the tags,
//! however the rows were put in and whatever ids they sit under.

use openecraft_core::analysis::Analysis;
use openecraft_core::model::{ByDevice, Project};
use openecraft_core::sample::{example, EXAMPLES};
use openecraft_core::params::Args;

/// The four tables built again with their rows put in backwards, rotated, under other ids.
fn shuffled(prj: &Project) -> Project {
    fn again<T: Clone>(table: &ByDevice<T>, salt: u64) -> ByDevice<T> {
        let mut rows: Vec<(String, T)> = table.iter().map(|(tag, row)| (tag.clone(), row.clone())).collect();
        rows.reverse();
        let turn = rows.len() / 3;
        rows.rotate_left(turn);
        let mut out = ByDevice::new();
        for (n, (tag, row)) in rows.into_iter().enumerate() {
            out.insert_with_id(tag, salt + 7919 * (n as u64 + 1), row);
        }
        out
    }
    let mut out = prj.clone();
    out.devices = again(&prj.devices, 1 << 40);
    out.strips = again(&prj.strips, 1 << 41);
    out.plugs = again(&prj.plugs, 1 << 42);
    out.plc_cards = again(&prj.plc_cards, 1 << 43);
    out
}

/// Every report table and every export of the project, as text.
fn outputs(prj: &Project, exports: bool) -> Vec<String> {
    let an: Analysis = openecraft_analysis::builtin_analysis(prj);
    let mut out = Vec::new();
    for r in an.reports() {
        out.push(format!("{} {:?}", r.name, an.report(prj, openecraft_core::model::ReportId::new(&r.name)).map(|t| (t.rows.clone(), t.targets.clone()))));
    }
    let none = serde_json::Map::new();
    for e in openecraft_core::exporters::builtin().into_iter().filter(|_| exports) {
        let result = (e.run)(prj, &an, &Args(&none));
        out.push(format!("{} {:?}", e.name, result.map(openecraft_core::ext::Exported::into_bytes)));
    }
    out
}

#[test]
fn reports_and_exports_keep_their_order_whatever_the_rows_were_put_in() {
    keep_their_order(0..6);
}

/// The slow rest of the examples, reports and exports (a debug build needs minutes for them).
#[test]
fn reports_and_exports_keep_their_order_in_the_other_examples_too() {
    keep_their_order(6..EXAMPLES.len());
}

fn keep_their_order(examples: std::ops::Range<usize>) {
    for ex in EXAMPLES.iter().skip(examples.start).take(examples.len()) {
        let prj = example(ex.key).unwrap();
        let other = shuffled(&prj);
        assert!(prj == other, "{}: the tables are the same by tag", ex.key);
        let (a, b) = (outputs(&prj, true), outputs(&other, true));
        // An output that differs between runs of the same project (a date, the order of a hash map in the DXF) is left out.
        let again: Vec<Vec<String>> = if a == b { Vec::new() } else { (0..6).map(|_| outputs(&prj, true)).collect() };
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            if x != y && again.iter().all(|run| run.get(i) == Some(x)) {
                panic!("{}: {} differs", ex.key, x.split(' ').next().unwrap_or_default());
            }
        }
        assert_eq!(a.len(), b.len(), "{}", ex.key);
        assert_eq!(serde_json::to_string(&prj).unwrap(), serde_json::to_string(&other).unwrap(), "{}: the written form", ex.key);
    }
}

#[test]
fn every_row_of_every_example_sits_under_the_id_of_its_device() {
    for ex in EXAMPLES {
        let prj = example(ex.key).unwrap();
        assert!(prj.device_tables_agree(), "{}", ex.key);
        for tag in prj.devices.keys().chain(prj.strips.keys()).chain(prj.plugs.keys()).chain(prj.plc_cards.keys()) {
            assert!(prj.device_id(tag).is_some(), "{}: {tag} has an id", ex.key);
        }
        for tag in prj.devices.keys() {
            let id = prj.devices.id_of(tag).unwrap();
            assert!(!openecraft_core::model::by_device::is_pending(id), "{}: {tag}", ex.key);
            assert_eq!(Some(id), prj.device_id(tag), "{}: {tag}", ex.key);
        }
    }
}
