//! Benchmark projects of the speed budgets (`docs/architecture.md`, `benches/speed.rs`):
//! a plant of any number of pages, generated the same way for the same seed.

use super::*;

/// Pages of the two benchmark projects.
pub const BENCH_SIZES: [usize; 2] = [1_000, 5_000];

/// Reports among the pages: one every this many pages.
const REPORT_EVERY: usize = 50;

/// Small linear congruential generator: the benchmark must not depend on a crate or the machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// A project of `pages` pages: a cover sheet, a report every [`REPORT_EVERY`] pages and
/// schematic pages in between, each with a fuse, two or three push button / contactor /
/// lamp branches, a PLC input and output and, on every fourth, a terminal and a cable.
/// All tags are unique; `seed` varies the number of branches.
pub fn bench_project(pages: usize, seed: u64) -> Project {
    let mut prj = Project { pages: Vec::new(), ..Default::default() };
    prj.info = ProjectInfo { name: format!("Benchmark {pages} pages"), company: "OpenECraft".into(), creator: "OpenECraft".into(), date: "2026-11-30".into(), revision: "A".into(), ..Default::default() };
    prj.apply_preset(crate::potentials::Preset::Iec60204);
    prj.wire_colors = true;
    let db = PartsDb::default();
    let mut rng = Rng(seed);
    let mut parts: Vec<(String, &'static str)> = Vec::new();
    let mut cables = Vec::new();
    add_page(&mut prj, "1", "Cover sheet", PageKind::Cover);
    for n in 2..=pages {
        let name = n.to_string();
        if n % REPORT_EVERY == 0 {
            let kind = [ReportKind::DeviceList, ReportKind::BillOfMaterials, ReportKind::CableOverview][n / REPORT_EVERY % 3];
            add_page(&mut prj, &name, "Report", PageKind::Report(kind.into()));
            continue;
        }
        let page = add_page(&mut prj, &name, &format!("Feeder {n}"), PageKind::Schematic);
        let mut g = Pg { prj: &mut prj, page };
        g.sym("pot_24", 20.0, 24.0, 3, "", "+24V", "").w(24.0, 24.0, 400.0, 24.0);
        g.sym("pot_0v", 20.0, 236.0, 3, "", "0V", "").w(24.0, 236.0, 400.0, 236.0);
        let fuse = format!("-F{n}");
        g.sym("cb1", 60.0, 48.0, 0, &fuse, "", "Control voltage").w(60.0, 24.0, 60.0, 44.0);
        parts.push((fuse, "GEN.MCB-1P-C6"));
        let branches = 2 + rng.below(2) as usize;
        let mut bus = vec![(60.0, 52.0), (60.0, 64.0)];
        for j in 0..branches {
            let x = 60.0 + 80.0 * j as f32;
            let (sw, k, lamp) = (format!("-S{n}{j}"), format!("-K{n}{j}"), format!("-P{n}{j}"));
            bus.extend([(x, 64.0), (x + 40.0, 64.0)]);
            g.sym("pb_no", x, 100.0, 0, &sw, "", "Start").w(x, 64.0, x, 96.0);
            g.sym("coil", x, 150.0, 0, &k, "", "Contactor").w(x, 104.0, x, 146.0).w(x, 154.0, x, 236.0);
            g.sym("no", x + 40.0, 100.0, 0, &k, "", "").pins(&["13", "14"]).w(x + 40.0, 64.0, x + 40.0, 96.0);
            g.sym("lamp", x + 40.0, 180.0, 0, &lamp, "", "Running").w(x + 40.0, 104.0, x + 40.0, 176.0).w(x + 40.0, 184.0, x + 40.0, 236.0);
            parts.extend([(sw, "GEN.PB-GN-1NO"), (k, "GEN.CT-9A-24DC"), (lamp, "GEN.LMP-GN-24")]);
        }
        g.path(&bus);
        let (prox, input, output, valve) = (format!("-B{n}"), format!("-A{n}"), format!("-U{n}"), format!("-Y{n}"));
        g.sym("prox", 330.0, 60.0, 0, &prox, "", "Part present").w(330.0, 24.0, 330.0, 56.0).w(330.0, 64.0, 330.0, 80.0);
        g.sym("plc_in", 330.0, 84.0, 0, &input, &format!("I{}.{}", n / 8, n % 8), "Part present");
        g.sym("plc_out", 370.0, 120.0, 0, &output, &format!("Q{}.{}", n / 8, n % 8), "Valve").w(370.0, 124.0, 370.0, 156.0);
        g.sym("valve", 370.0, 160.0, 0, &valve, "", "Valve").w(370.0, 164.0, 370.0, 236.0);
        parts.extend([(prox, "GEN.PROX-M12-PNP"), (input, "GEN.PLC-DI16"), (output, "GEN.PLC-DO16"), (valve, "GEN.SV-24DC")]);
        if n % 4 == 0 {
            let (strip, cable, load) = (format!("-X{n}"), format!("-W{n}"), format!("-P{n}9"));
            g.sym("term", 260.0, 100.0, 0, &strip, "1", "").w(260.0, 24.0, 260.0, 96.0);
            g.sym("lamp", 260.0, 180.0, 0, &load, "", "Remote").w(260.0, 184.0, 260.0, 236.0);
            g.w(260.0, 104.0, 260.0, 176.0);
            parts.extend([(strip, "GEN.TB-2.5"), (load, "GEN.LMP-GN-24")]);
            cables.push((page, cable));
        }
    }
    for (tag, part) in &parts {
        prj.devices.insert(tag.clone(), DeviceData { parts: vec![PartRef { number: part.to_string(), count: 1, total: false }], ..Default::default() });
    }
    let mut used: Vec<&str> = parts.iter().map(|p| p.1).collect();
    used.sort_unstable();
    used.dedup();
    for part in used.into_iter().chain(["GEN.CBL-4G1.5"]) {
        crate::parts::ensure_in_project(&mut prj, &db, part);
    }
    let part = db.get("GEN.CBL-4G1.5").expect("cable part");
    for (page, tag) in cables {
        let id = prj.new_id();
        prj.cables.push(Cable {
            id,
            tag: tag.clone(),
            cable_type: part.type_number.clone(),
            cores: part.tech_value("Cores").unwrap_or_default().into(),
            cross_section: part.tech_value("Cross-section").unwrap_or_default().into(),
            length: 2.0,
            part: part.number.clone(),
            ..Default::default()
        });
        let wires = prj.pages[page].wires.iter().filter(|w| w.a == p(260.0, 104.0) && w.b == p(260.0, 176.0)).map(|w| w.id).collect();
        crate::ops::assign_cores(&mut prj, page, &wires, &tag);
    }
    number_wires(&mut prj);
    prj
}

#[cfg(test)]
mod tests;
