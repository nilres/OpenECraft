//! Pages generated from a design specification (roadmap 6.9): the project data and a
//! list of motor loads, each with its tag, starter and rated power ([`DesignSpec`]), become
//! a whole project: cover sheet, a supply page with the mains and the 24 V DC of the
//! control circuits, the power and control pages of each load under its own function
//! (`=M1`), drawn by the motor starter templates and sized from the power, and the
//! report pages. A person or an agent writes the specification; the project it yields
//! passes the checks.

use crate::model::*;
use crate::sample::{add_page, number_wires, Pg};
use crate::structure::{Aspect, Dt};
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How a motor is started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Starter {
    #[default]
    DirectOnLine,
    StarDelta,
    Reversing,
}

impl Starter {
    /// The built-in project template that draws it.
    pub fn template(self) -> &'static str {
        match self {
            Starter::DirectOnLine => "Motor starter direct on line",
            Starter::StarDelta => "Motor starter star-delta",
            Starter::Reversing => "Motor starter reversing",
        }
    }
}

/// A motor of the specification.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Load {
    /// The function its pages and devices get (`M1` → `=M1-Q1`): letters and digits.
    pub tag: String,
    /// What it drives; empty: the tag.
    pub description: String,
    pub starter: Starter,
    /// Rated power, kW (up to [`MAX_KW`]).
    pub power_kw: f32,
}

/// A design specification.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DesignSpec {
    pub name: String,
    pub description: String,
    pub company: String,
    /// Date of the project (`2026-12-19`).
    pub date: String,
    pub loads: Vec<Load>,
}

/// The largest motor the starter templates size parts for, kW.
pub const MAX_KW: f32 = 15.0;

/// The function of the supply page.
const SUPPLY: &str = "SUP";

/// The sample specification of the tests and the documentation.
pub const SAMPLE: &str = include_str!("design_spec/sample.json");

impl DesignSpec {
    pub fn from_json(text: &str) -> Result<DesignSpec, String> {
        serde_json::from_str(text).map_err(|e| tr_fmt!("Not a valid design specification: {}", e))
    }

    /// The mistakes of the specification, one message each.
    pub fn problems(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.loads.is_empty() {
            v.push(tr("The specification has no loads").to_string());
        }
        let mut seen = BTreeSet::new();
        for l in &self.loads {
            if l.tag.is_empty() || !l.tag.chars().all(|c| c.is_ascii_alphanumeric()) || l.tag.eq_ignore_ascii_case(SUPPLY) {
                v.push(tr_fmt!("Load tag '{}': letters and digits, not SUP", l.tag));
            } else if !seen.insert(l.tag.to_ascii_uppercase()) {
                v.push(tr_fmt!("Load tag {} is used twice", l.tag));
            }
            if !(l.power_kw > 0.0 && l.power_kw <= MAX_KW) {
                v.push(tr_fmt!("Load {}: power {} kW is not above 0 and up to {} kW", l.tag, l.power_kw, MAX_KW));
            }
        }
        v
    }
}

/// The project the specification yields; fails with its mistakes.
pub fn build(spec: &DesignSpec) -> Result<Project, String> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let mut prj = Project { pages: Vec::new(), ..Default::default() };
    prj.info = ProjectInfo {
        name: spec.name.clone(),
        description: spec.description.clone(),
        company: spec.company.clone(),
        date: spec.date.clone(),
        revision: "A".into(),
        ..Default::default()
    };
    prj.apply_preset(crate::potentials::Preset::Iec60204);
    prj.wire_colors = true;
    prj.structures.define(Aspect::Function, SUPPLY, tr("Supply"));
    add_page(&mut prj, "1", tr("Cover sheet"), PageKind::Cover);
    supply(&mut prj);
    for l in &spec.loads {
        let description = if l.description.trim().is_empty() { l.tag.clone() } else { l.description.clone() };
        prj.structures.define(Aspect::Function, &l.tag, &description);
        feeder(&mut prj, l, &description)?;
    }
    for k in [ReportKind::TerminalDiagram, ReportKind::DeviceList, ReportKind::BillOfMaterials] {
        let name = (prj.pages.len() + 1).to_string();
        add_page(&mut prj, &name, k.title(), PageKind::Report(k.into()));
    }
    number_wires(&mut prj);
    Ok(prj)
}

/// Mains rails out to the feeders and the 24 V DC of their control circuits.
fn supply(prj: &mut Project) {
    let page = add_page(prj, "2", tr("Supply"), PageKind::Schematic);
    prj.pages[page].function = SUPPLY.into();
    let mut g = Pg { prj, page };
    for ((y, key), name) in [(24.0, "pot_l1"), (32.0, "pot_l2"), (40.0, "pot_l3"), (48.0, "pot_n"), (56.0, "pot_pe")].into_iter().zip(["L1", "L2", "L3", "N", "PE"]) {
        g.sym(key, 20.0, y, 3, "", "", "").w(24.0, y, 400.0, y).sym("intr", 400.0, y, 3, "", name, "");
    }
    g.sym("cb1", 60.0, 80.0, 0, "-F1", "", "").w(60.0, 24.0, 60.0, 76.0).w(60.0, 84.0, 60.0, 92.0);
    g.sym("psu", 60.0, 96.0, 0, "-T1", "", "24 V DC");
    g.w(68.0, 48.0, 68.0, 92.0).w(76.0, 56.0, 76.0, 92.0);
    g.path(&[(60.0, 112.0), (60.0, 128.0)]).sym("intr", 60.0, 128.0, 0, "", "+24V", "");
    g.path(&[(68.0, 112.0), (68.0, 120.0), (84.0, 120.0), (84.0, 128.0)]).sym("intr", 84.0, 128.0, 0, "", "0V", "");
    // Their cross references, to a page of each load, run down below them: beside each other
    // they would run into the next point.
    let n = g.prj.pages[page].symbols.len();
    for s in &mut g.prj.pages[page].symbols[n - 2..] {
        s.xref_place = Some(TextPlace { offset: crate::geom::p(2.5, 7.0), anchor: crate::symbols::Anchor::Left, angle: 270.0 });
    }
    g.text(160.0, 100.0, &tr_fmt!("Supply {} V / 50 Hz, TN-S", 400), 3.0);
    let db = crate::parts::PartsDb::default();
    for (tag, part) in [("=SUP-F1", "GEN.MCB-1P-C6"), ("=SUP-T1", "GEN.PS-24DC-5A")] {
        crate::parts::ensure_in_project(prj, &db, part);
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: part.into(), count: 1, total: false }], ..Default::default() });
    }
}

/// The power and control pages of a load, drawn by its starter template under the
/// function of its tag.
fn feeder(prj: &mut Project, l: &Load, description: &str) -> Result<(), String> {
    let template = crate::project_templates::starter_feeder(l.starter.template()).ok_or_else(|| tr_fmt!("No template {}", l.starter.template()))?;
    let given = BTreeMap::from([("MOTOR".to_string(), description.to_string()), ("POWER_KW".to_string(), l.power_kw.to_string()), ("REPORTS".to_string(), "no".to_string())]);
    let mut one = crate::project_templates::instantiate(&template, "", "", &given)?;
    let structure = Dt::parse_structure(&format!("={}", l.tag));
    let pages: Vec<usize> = (0..one.pages.len()).filter(|&i| one.pages[i].kind == PageKind::Schematic).collect();
    for &i in &pages {
        crate::ops::set_page_structure(&mut one, i, &structure, true);
    }
    let at = prj.pages.len();
    crate::transfer::copy_pages_at(&one, &pages, prj, at, Some(crate::transfer::Folders::default()))?;
    Ok(())
}

#[cfg(test)]
mod tests;
