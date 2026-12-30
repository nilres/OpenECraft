use openecraft_core::model::{Project, ReportKind};
use openecraft_core::testkit::Kit;

/// The ways of the report: name and the connection points of each step.
fn ways(prj: &Project) -> Vec<(String, Vec<String>)> {
    let t = openecraft_analysis::builtin_analysis(prj).report(prj, ReportKind::ConnectionTracking).unwrap();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for r in &t.rows {
        match out.last_mut().filter(|w| w.0 == r[0]) {
            Some(w) => w.1.push(format!("{} {} {}", r[1], r[2], r[3])),
            None => out.push((r[0].clone(), vec![format!("{} {} {}", r[1], r[2], r[3])])),
        }
    }
    out
}

/// Breaker, terminal, contactor and lamp in a line; gives their ids.
fn line(k: &mut Kit) -> [u64; 4] {
    let (q, x) = (k.sym("cb1", 40.0, 40.0, "-Q1", ""), k.sym("term", 40.0, 80.0, "-X1", "1"));
    let (c, h) = (k.sym("no", 40.0, 120.0, "-K1", ""), k.sym("lamp", 40.0, 160.0, "-H1", ""));
    for (a, b) in [(q, x), (x, c), (c, h)] {
        k.wire_at((a, 1), (b, 0));
    }
    [q, x, c, h]
}

#[test]
fn a_way_goes_through_a_terminal_and_a_contact_to_the_last_device() {
    let mut k = Kit::new();
    line(&mut k);
    let ways = ways(&k.prj);
    let [(name, steps)] = ways.as_slice() else { panic!("{ways:?}") };
    assert_eq!(steps.len(), 3, "{ways:?}");
    assert!(name.contains("-Q1") && name.contains("-H1"), "{name}");
    let order = ["-Q1", "-X1", "-K1", "-H1"];
    let forward = steps.iter().zip(order.windows(2)).all(|(s, o)| s.find(o[0]).zip(s.find(o[1])).is_some_and(|(a, b)| a < b));
    let steps_back: Vec<_> = order.iter().rev().copied().collect();
    let backward = steps.iter().zip(steps_back.windows(2)).all(|(s, o)| s.find(o[0]).zip(s.find(o[1])).is_some_and(|(a, b)| a < b));
    assert!(forward || backward, "each step starts where the one before ended: {steps:?}");
}

#[test]
fn a_branch_is_a_way_of_its_own_and_no_connection_comes_twice() {
    let mut k = Kit::new();
    let [_, x, ..] = line(&mut k);
    let h = k.sym("lamp", 100.0, 160.0, "-H2", "");
    k.wire_at((x, 1), (h, 0));
    let found = ways(&k.prj);
    assert_eq!(found.len(), 2, "{found:?}");
    let an = openecraft_analysis::builtin_analysis(&k.prj);
    assert_eq!(found.iter().map(|w| w.1.len()).sum::<usize>(), an.connections.len());
}

#[test]
fn a_loop_ends_where_it_closes() {
    let mut k = Kit::new();
    let (a, b) = (k.sym("no", 40.0, 40.0, "-K1", ""), k.sym("no", 100.0, 40.0, "-K2", ""));
    k.wire_at((a, 1), (b, 1));
    k.wire_at((b, 0), (a, 0));
    let found = ways(&k.prj);
    assert_eq!(found.iter().map(|w| w.1.len()).collect::<Vec<_>>(), [2], "{found:?}");
}

#[test]
fn every_connection_of_the_examples_is_on_one_way() {
    let mut projects = vec![openecraft_core::sample::demo_project()];
    projects.extend(openecraft_core::sample::EXAMPLES.iter().take(6).map(|e| (e.build)()));
    for prj in projects {
        let an = openecraft_analysis::builtin_analysis(&prj);
        let mut on: Vec<usize> = openecraft_core::tracking::tracks(&prj, &an.netlist, &an.connections).into_iter().flatten().map(|s| s.connection).collect();
        on.sort_unstable();
        assert_eq!(on, (0..an.connections.len()).collect::<Vec<_>>(), "{}", prj.info.name);
    }
}

#[test]
fn a_way_goes_through_a_plug_and_a_push_button_and_ends_at_a_load() {
    let mut k = Kit::new();
    // Pin and socket of one designation mate.
    let (f, m) = (k.sym("cb1", 100.0, 40.0, "-F1", ""), k.sym("plug_m", 100.0, 80.0, "-X10", "1"));
    k.wire_at((f, 1), (m, 0));
    let (x, b) = (k.sym("plug_f", 40.0, 40.0, "-X10", "1"), k.sym("pb_no", 40.0, 80.0, "-S1", ""));
    let (h, q) = (k.sym("lamp", 40.0, 120.0, "-H1", ""), k.sym("lamp", 40.0, 160.0, "-H2", ""));
    k.wire_at((x, 0), (b, 0));
    k.wire_at((b, 1), (h, 0));
    k.wire_at((h, 1), (q, 0));
    let found = ways(&k.prj);
    assert_eq!(found.iter().map(|w| w.1.len()).collect::<Vec<_>>(), [3, 1], "nothing goes on through a lamp: {found:?}");
}

#[test]
fn a_way_goes_through_a_splice_and_along_a_busbar() {
    let mut k = Kit::new();
    let (f, x, h) = (k.sym("cb1", 40.0, 40.0, "-F1", ""), k.sym("splice", 40.0, 80.0, "-X1", ""), k.sym("lamp", 40.0, 120.0, "-H1", ""));
    k.wire_at((f, 1), (x, 0));
    k.wire_at((x, 1), (h, 0));
    // The busbar is drawn at two places.
    let (g, a) = (k.sym("cb1", 100.0, 40.0, "-F2", ""), k.sym("busbar_point", 100.0, 80.0, "-WB1", ""));
    let (b, j) = (k.sym("busbar_point", 160.0, 80.0, "-WB1", ""), k.sym("lamp", 160.0, 120.0, "-H2", ""));
    k.wire_at((g, 1), (a, 0));
    k.wire_at((b, 0), (j, 0));
    let found = ways(&k.prj);
    assert_eq!(found.iter().map(|w| w.1.len()).collect::<Vec<_>>(), [2, 2], "{found:?}");
}
