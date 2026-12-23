//! Roadmap 2.23 (D-AG05): the content of a switched-off option stays on its page, and every check, report and exporter
//! gives what it gives for a project from which that content was deleted.

use openecraft_api::{Args, Plugins};
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::model::Project;
use openecraft_core::{options, sample};
use std::collections::BTreeSet;

/// An early page, and of every second page with symbols the first symbol, a wire and a text: content before what stays.
fn content(prj: &Project) -> BTreeSet<u64> {
    let mut ids: BTreeSet<u64> = prj.pages.iter().skip(1).take(usize::from(prj.pages.len() > 2)).map(|pg| pg.id).collect();
    for pg in prj.pages.iter().filter(|pg| pg.symbols.len() > 1).step_by(2) {
        ids.extend(pg.symbols.first().map(|s| s.id));
        ids.extend(pg.wires.first().map(|w| w.id));
        ids.extend(pg.texts.first().map(|t| t.id));
        ids.extend(pg.graphics().shapes().first().map(|s| s.id));
    }
    ids.remove(&0);
    ids
}

/// `prj` without the objects `ids`, deleted as an edit does; the number points of a wire go with it.
fn deleted(prj: &Project, ids: &BTreeSet<u64>, option: &str) -> Project {
    let mut prj = prj.clone();
    let mut numbers = BTreeSet::new();
    prj.pages.retain(|pg| !ids.contains(&pg.id));
    for pg in &mut prj.pages {
        numbers.extend(pg.wires.iter().filter(|w| ids.contains(&w.id)).map(|w| w.id));
        pg.symbols.retain(|s| !ids.contains(&s.id));
        pg.wires.retain(|w| !ids.contains(&w.id));
        pg.texts.retain(|t| !ids.contains(&t.id));
        if pg.graphics().shapes().iter().any(|s| ids.contains(&s.id)) {
            pg.graphics_mut().shapes_mut().retain(|s| !ids.contains(&s.id));
        }
        pg.conn_defs.retain(|d| !d.hidden || !numbers.contains(&d.line));
    }
    let o = prj.model_options.options.iter_mut().find(|o| o.name == option).unwrap();
    o.active = false;
    prj
}

/// What every check and report gives for `prj`.
fn tables(p: &Plugins, prj: &Project, an: &mut Analysis) -> Vec<(String, Vec<u8>)> {
    an.set_reports(p.reports_of(prj));
    let mut out = vec![("checks".to_string(), format!("{:#?}", p.check(prj, an)).into_bytes())];
    out.extend(p.reports_of(prj).iter().map(|r| (format!("report {}", r.name), format!("{:?}", (r.run)(prj, an)).into_bytes())));
    out
}

/// What every exporter gives for `prj`.
fn exports(p: &Plugins, prj: &Project, an: &mut Analysis) -> Vec<(String, Vec<u8>)> {
    an.set_reports(p.reports_of(prj));
    let none = serde_json::Map::new();
    p.exporters().map(|e| (format!("export {}", e.name), (e.run)(prj, an, &Args(&none)).map_or_else(String::into_bytes, |x| x.into_bytes()))).collect()
}

fn differ(what: &str, a: &[(String, Vec<u8>)], b: &[(String, Vec<u8>)]) -> Vec<String> {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(a, b)| a != b).map(|(a, _)| format!("{what}: {}", a.0)).collect()
}

#[test]
fn every_output_is_that_of_a_project_without_the_switched_off_content() {
    let p = Plugins::new(Vec::<String>::new());
    let (mut different, mut exported, mut pages) = (Vec::new(), 0, 0);
    for e in sample::EXAMPLES.iter().take(8) {
        let mut on = (e.build)();
        on.normalize();
        options::define(&mut on, "Off", "", "").unwrap();
        let ids = content(&on);
        if ids.is_empty() {
            continue;
        }
        options::assign(&mut on, "Off", &ids.iter().copied().collect::<Vec<_>>()).unwrap();
        let mut db = QueryDb::default();
        db.analyse(&on);
        let mut off = on.clone();
        options::set_active(&mut off, "Off", false).unwrap();
        let without = deleted(&on, &ids, "Off");
        let want = tables(&p, &without, &mut Analysis::build(&without));
        assert!(!differ(e.key, &want, &tables(&p, &on, &mut Analysis::build(&on))).is_empty(), "{}: the content shows while it is on", e.key);
        pages += on.pages.len() - off.pages.len();
        different.extend(differ(e.key, &want, &tables(&p, &off, &mut Analysis::build(&off))));
        different.extend(differ(&format!("{} (kept analysis)", e.key), &want, &tables(&p, &off, &mut db.analyse(&off))));
        // The exports draw every page: the simplest projects are enough for the exporters.
        if exported < 3 {
            exported += 1;
            let want = exports(&p, &without, &mut Analysis::build(&without));
            different.extend(differ(e.key, &want, &exports(&p, &off, &mut Analysis::build(&off))));
        }
    }
    assert!(exported == 3 && pages > 0);
    assert!(different.is_empty(), "{} differ:\n{}", different.len(), different.join("\n"));
}
