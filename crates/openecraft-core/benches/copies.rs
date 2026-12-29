//! What a copy of a project costs, table by table: the history, every snapshot and the query inputs take one
//! (`docs/roadmap/plans/2-4-incremental-queries.md`, PR E5).
//!
//!     cargo bench -p openecraft-core --bench copies               # 2,000 pages
//!     cargo bench -p openecraft-core --bench copies -- 500        # another size
//!
//! Prints for the whole project and for each table over 0.01 ms: the copy, the drop of the copy, the comparison with an
//! equal copy, and one edit right after the copy with the comparison after it. Once with the devices of the schematic only and once with all of them in
//! a panel layout. No benchmark crate: each time is the median of 15 runs.

use openecraft_core::model::Project;
use openecraft_core::sample::{bench_project, layout_bench_project, BENCH_SEED};
use std::hint::black_box;
use std::time::Instant;

const RUNS: usize = 15;

fn ms(at: Instant) -> f64 {
    at.elapsed().as_secs_f64() * 1000.0
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// The times of a copy, its drop and its comparison.
fn times<T: Clone + PartialEq>(value: &T) -> [f64; 3] {
    let (mut copied, mut dropped, mut compared) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..RUNS {
        let at = Instant::now();
        let copy = black_box(value.clone());
        copied.push(ms(at));
        let at = Instant::now();
        assert!(black_box(&copy) == value);
        compared.push(ms(at));
        let at = Instant::now();
        drop(copy);
        dropped.push(ms(at));
    }
    [median(copied), median(dropped), median(compared)]
}

fn line(name: &str, [copied, dropped, compared]: [f64; 3], records: usize) {
    println!("{name:<20} copy {copied:>7.3} ms  drop {dropped:>7.3} ms  compare {compared:>7.3} ms  records {records}");
}

/// One edit of a copy: what is shared is copied then.
fn edit(name: &str, prj: &Project, mut change: impl FnMut(&mut Project)) {
    let times = (0..RUNS).map(|_| {
        let mut copy = prj.clone();
        let at = Instant::now();
        change(&mut copy);
        ms(at)
    });
    let edited = median(times.collect());
    let mut other = prj.clone();
    change(&mut other);
    let compared = (0..RUNS).map(|_| {
        let at = Instant::now();
        assert!(black_box(&other) != prj);
        ms(at)
    });
    println!("{name:<20} edit {edited:>7.3} ms  compare {:>7.3} ms", median(compared.collect()));
}

/// `prj` as a session holds it: every device has its hidden id and a row in the table of names.
fn measure(name: &str, mut prj: Project) {
    prj.sync_device_ids();
    let prj = &prj;
    println!("# {name}: {} pages, {} devices", prj.pages.len(), prj.devices.len());
    line("project", times(prj), 1);
    let mut rows: Vec<(&str, [f64; 3], usize)> = Vec::new();
    macro_rules! tables {
        ($($table:ident),*) => { $(rows.push((stringify!($table), times(&prj.$table), prj.$table.len()));)* };
    }
    macro_rules! groups {
        ($($group:ident),*) => { $(rows.push((stringify!($group), times(&prj.$group), 1));)* };
    }
    tables!(pages, sections, names, parts, import_sources, devices, cables, potentials, connection_classes, strips, plugs, plc_cards, revisions, harnesses, symbols, report_blocks, pct_loops, wiring_marks, mounting_marks, page_templates, page_types, scripts, record_kinds, records, layers, line_types);
    groups!(info, foreign_keys, layout, plc, forms, configuration, marking, fluid, languages, preplanning, structures, review, inspection, electrical, grid, clients, property_rows, property_db, library_ids, standards, field, subprojects, model_options, check_settings, protection, integration, simulation, numbering, workflow, template, xref);
    let sum: f64 = rows.iter().map(|r| r.1[0]).sum();
    rows.sort_by(|a, b| b.1[0].total_cmp(&a.1[0]));
    for (name, times, records) in rows.iter().filter(|r| r.1.iter().any(|t| *t > 0.01)) {
        line(name, *times, *records);
    }
    println!("sum of the copies of the tables {sum:.3} ms");
    let tag = prj.devices.keys().next().expect("a device").clone();
    edit("one device", prj, |p| p.devices.get_mut(&tag).expect("the device").parts.clear());
    edit("one cable", prj, |p| p.cables[0].length += 1.0);
    if !prj.layout.enclosures.is_empty() {
        edit("one enclosure", prj, |p| p.layout.enclosures[0].name.push('x'));
    }
}

fn main() {
    let pages = std::env::args().skip(1).find_map(|a| a.parse().ok()).unwrap_or(2000);
    measure("schematic", bench_project(pages, BENCH_SEED));
    measure("with a panel layout", layout_bench_project(pages, BENCH_SEED));
}
