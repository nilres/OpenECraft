//! The rows of the roots of the inspection and test report: its circuits, its sources of SELV, PELV and separated
//! circuits and the items of its summary.

use super::electrical::number;
use super::{number_value, text_value, DerivedRows};
use openecraft_core::format_lang::Value;
use openecraft_core::inspection;
use openecraft_core::model::Project;
use openecraft_core::netlist::{Connection, Netlist};
use openecraft_core::properties::DerivedKind;

/// The circuits, each leading to its protective device: the cells of the report (the measured values as numbers where
/// they are entered so), then the highest loop impedance and the rated current as numbers, the residual current device
/// and the `verdict`, the same in every language.
pub(super) fn circuits(prj: &Project, nl: &Netlist, conns: &[Connection]) -> DerivedRows {
    let rows = inspection::circuits(prj, nl, conns)
        .iter()
        .map(|c| {
            let mut values: Vec<Value> = c.cells().iter().map(|v| number_value(v)).collect();
            values.extend([number(c.zs_max), number(c.rated), text_value(c.rcd.as_ref().map_or("", |d| &d.device)), text_value(c.verdict.key())]);
            (values, Some(c.target))
        })
        .collect();
    DerivedRows::new(DerivedKind::InspectionCircuit, rows)
}

/// The sources, each leading to its symbol: the cells of the report, then the output voltage as a number, the protective
/// measure as it is stored (`selv`, `pelv`, …) and the `verdict`, the same in every language.
pub(super) fn sources(prj: &Project) -> DerivedRows {
    let rows = inspection::sources(prj)
        .iter()
        .map(|s| {
            let mut values: Vec<Value> = s.cells().iter().map(|v| number_value(v)).collect();
            values.extend([number(s.voltage), text_value(&s.result.measure), text_value(s.verdict.key())]);
            (values, Some(s.target))
        })
        .collect();
    DerivedRows::new(DerivedKind::InspectionSource, rows)
}

/// The rows of the summary with their `kind` ([`inspection::summary_rows`]).
pub(super) fn items(prj: &Project, nl: &Netlist, conns: &[Connection]) -> DerivedRows {
    let rows = inspection::summary_rows(&inspection::Report::of(prj, nl, conns))
        .into_iter()
        .map(|(kind, cells)| {
            let mut values: Vec<Value> = cells.iter().map(|v| text_value(v)).collect();
            values.push(text_value(kind));
            (values, None)
        })
        .collect();
    DerivedRows::new(DerivedKind::InspectionItem, rows)
}
