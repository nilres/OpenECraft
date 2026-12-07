use openecraft_core::cross_select::probe::*;
use openecraft_integration::integration;
use openecraft_core::sample;

use openecraft_core::analysis::Analysis;
use openecraft_integration::integration::BomLine;
use openecraft_core::model::Project;
use openecraft_core::plc;
use std::collections::BTreeSet;

struct Views {
    prj: Project,
    an: Analysis,
    bom: Vec<BomLine>,
    points: Vec<plc::Point>,
}

fn views() -> Views {
    let prj = sample::demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let bom = integration::bom(&prj, &an);
    let points = plc::points(&prj, &an.netlist);
    Views { prj, an, bom, points }
}

impl Views {
    fn shown(&self, p: &Probe) -> Shown {
        p.shown(&self.prj, &self.an, &self.bom, &self.points)
    }

    /// A device that is in every view, with exact links: the first device of one line of
    /// the bill of materials, and the card of a PLC point.
    fn everywhere(&self) -> String {
        let mut tags: Vec<&String> = self.bom.iter().flat_map(|l| &l.devices).collect();
        tags.dedup();
        tags.into_iter()
            .find(|t| {
                let s = self.shown(&Probe { tag: Some((*t).clone()) });
                !s.layout.items.is_empty()
                    && !s.schematic.is_empty()
                    && s.bom.iter().any(|&i| self.bom[i].devices.first() == Some(*t))
                    && self.points.iter().any(|p| &p.card == *t)
            })
            .expect("the demo has a device in every view")
            .clone()
    }

    /// The line of the bill of materials that starts with `tag`.
    fn bom_row(&self, tag: &str) -> usize {
        self.bom.iter().position(|l| l.devices.first().is_some_and(|d| d == tag)).unwrap()
    }

    /// A point on the card `tag`.
    fn plc_point(&self, tag: &str) -> &plc::Point {
        self.points.iter().find(|p| p.card == tag).unwrap()
    }

    /// The selection of the schematic of `tag`: its first symbol.
    fn on_page(&self, tag: &str) -> (usize, BTreeSet<u64>) {
        let s = self.shown(&Probe { tag: Some(tag.into()) });
        (s.schematic[0].0, s.schematic.iter().take(1).map(|f| f.1).collect())
    }
}

fn probed(tag: &str) -> Probe {
    Probe { tag: Some(tag.into()) }
}

/// Every view that is not `from` shows the device.
fn in_all(v: &Views, p: &Probe, tag: &str, skip: &str) {
    assert_eq!(p.tag.as_deref(), Some(tag), "probed from {skip}");
    let s = v.shown(p);
    if skip != "schematic" {
        assert!(s.schematic.iter().any(|&(pi, id)| v.prj.pages[pi].symbols.iter().any(|x| x.id == id && x.tag == tag)), "schematic from {skip}");
    }
    if skip != "3d" {
        assert!(!s.layout.items.is_empty(), "3D view from {skip}");
    }
    if skip != "bom" {
        assert!(s.bom.iter().all(|&i| v.bom[i].devices.iter().any(|d| d == tag)) && !s.bom.is_empty(), "bill of materials from {skip}");
    }
    if skip != "plc" {
        assert!(!s.plc.is_empty(), "PLC overview from {skip}");
    }
}

/// Every view as the source selects the device in all the others.
#[test]
fn a_device_selected_in_any_view_is_selected_in_the_others() {
    let v = views();
    let tag = v.everywhere();
    let shown = v.shown(&probed(&tag));

    let mut p = Probe::default();
    let (page, sel) = v.on_page(&tag);
    p.from_schematic(&v.prj, page, &sel);
    in_all(&v, &p, &tag, "schematic");

    let mut p = Probe::default();
    p.from_layout(&v.prj, &shown.layout);
    in_all(&v, &p, &tag, "3d");

    let mut p = Probe::default();
    p.from_bom(&v.bom, v.bom_row(&tag));
    in_all(&v, &p, &tag, "bom");
    assert!(v.shown(&p).bom.contains(&v.bom_row(&tag)));

    let mut p = Probe::default();
    let point = v.plc_point(&tag);
    p.from_plc(point);
    in_all(&v, &p, &tag, "plc");
    assert!(v.shown(&p).plc.contains(&(point.page, point.id)));
}

#[test]
fn bom_and_plc() {
    let v = views();
    let tag = v.everywhere();
    let row = v.bom_row(&tag);
    let point = v.plc_point(&tag);
    let mut p = Probe::default();
    p.from_bom(&v.bom, row);
    assert!(v.shown(&p).plc.contains(&(point.page, point.id)));
    let mut back = Probe::default();
    back.from_plc(point);
    assert_eq!(back.tag, Some(tag));
    assert!(v.shown(&back).bom.contains(&row));
}

#[test]
fn schematic_and_3d() {
    let v = views();
    let tag = v.everywhere();
    let (page, sel) = v.on_page(&tag);
    let mut p = Probe::default();
    p.from_schematic(&v.prj, page, &sel);
    let layout = v.shown(&p).layout;
    let mut back = Probe::default();
    back.from_layout(&v.prj, &layout);
    assert_eq!(back.tag, Some(tag));
    assert!(v.shown(&back).schematic.contains(&(page, *sel.iter().next().unwrap())));
}

#[test]
fn schematic_and_bom() {
    let v = views();
    let tag = v.everywhere();
    let (page, sel) = v.on_page(&tag);
    let mut p = Probe::default();
    p.from_schematic(&v.prj, page, &sel);
    let row = v.bom_row(&tag);
    assert!(v.shown(&p).bom.contains(&row));
    let mut back = Probe::default();
    back.from_bom(&v.bom, row);
    assert_eq!(back.tag, Some(tag));
    assert!(v.shown(&back).schematic.contains(&(page, *sel.iter().next().unwrap())));
}

#[test]
fn schematic_and_plc() {
    let v = views();
    let tag = v.everywhere();
    let (page, sel) = v.on_page(&tag);
    let mut p = Probe::default();
    p.from_schematic(&v.prj, page, &sel);
    let point = v.plc_point(&tag);
    assert!(v.shown(&p).plc.contains(&(point.page, point.id)));
    let mut back = Probe::default();
    back.from_plc(point);
    assert_eq!(back.tag, Some(tag));
    assert!(v.shown(&back).schematic.contains(&(page, *sel.iter().next().unwrap())));
}

#[test]
fn three_d_and_bom() {
    let v = views();
    let tag = v.everywhere();
    let layout = v.shown(&probed(&tag)).layout;
    let mut p = Probe::default();
    p.from_layout(&v.prj, &layout);
    let row = v.bom_row(&tag);
    assert!(v.shown(&p).bom.contains(&row));
    let mut back = Probe::default();
    back.from_bom(&v.bom, row);
    assert_eq!(back.tag, Some(tag));
    assert_eq!(v.shown(&back).layout, layout);
}

#[test]
fn three_d_and_plc() {
    let v = views();
    let tag = v.everywhere();
    let layout = v.shown(&probed(&tag)).layout;
    let mut p = Probe::default();
    p.from_layout(&v.prj, &layout);
    let point = v.plc_point(&tag);
    assert!(v.shown(&p).plc.contains(&(point.page, point.id)));
    let mut back = Probe::default();
    back.from_plc(point);
    assert_eq!(back.tag, Some(tag));
    assert_eq!(v.shown(&back).layout, layout);
}
