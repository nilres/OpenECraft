//! Part lifecycle: project parts that are phased out or discontinued (data portal),
//! as check, report and a command that changes devices over to the successors.

use crate::params::{optional, Args, Kind};
use crate::{Ctx, Registry, Table};
use crate::{Info, Plugin, Text};
use openecraft_core::ext::Check;
use openecraft_core::model::Project;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::report_queries::Area;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::parts::portal::Lifecycle;
use serde_json::{json, Value};

pub struct PartLifecycle;

impl Plugin for PartLifecycle {
    fn info(&self) -> Info {
        Info {
            id: "part_lifecycle".into(),
            name: Text::Borrowed(tr_const!("Part lifecycle")),
            version: env!("CARGO_PKG_VERSION").into(),
            description: Text::Borrowed(tr_const!("Devices with parts that are phased out or discontinued, and their change to the successors")),
        }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.checks.push(Check::declared("part_lifecycle", tr_const!("Part lifecycle"), affected, |found| issues(found)).explained(tr_const!("The maker phases out or no longer makes a part of the project, so it may not be available when the panel is built or repaired. Fix: replace the part by the successor the message names or by another one that is still made.")));
        reg.report("part_lifecycle", tr_const!("Parts phased out or discontinued"), |prj, _| Ok(report(prj)))
            .reads(&[Area::Rest], None, |rd| Ok(report(&rd.view(&[Area::Rest]))))
            .command_ctx(
                "use_successor_parts",
                tr_const!("Changes devices with phased out or discontinued parts over to the successor parts (the successors must be project parts)"),
                vec![optional("number", Kind::Str, tr_const!("Only this part number"))],
                use_successors,
            );
        Ok(())
    }
}

fn report(prj: &Project) -> Table {
    let mut table = Table::new([tr_const!("Part number"), tr_const!("Lifecycle"), tr_const!("Successor"), tr_const!("Devices")]);
    for (number, lifecycle, successor, devices) in affected(prj) {
        table.push(vec![number, tr(lifecycle.title()).to_string(), successor, devices.join(", ")], None);
    }
    table
}

/// A used part that is not active: part number, lifecycle, successor, device tags.
type Affected = (String, Lifecycle, String, Vec<String>);

fn affected(prj: &Project) -> Vec<Affected> {
    let mut out = Vec::new();
    for p in prj.parts.iter().filter(|p| !p.lifecycle.is_active()) {
        let devices: Vec<String> = prj.devices.iter().filter(|(_, d)| d.parts.iter().any(|r| r.number == p.number)).map(|(tag, _)| tag.clone()).collect();
        if !devices.is_empty() {
            out.push((p.number.clone(), p.lifecycle, p.successor.clone(), devices));
        }
    }
    out
}

fn issues(affected: &[Affected]) -> Vec<Issue> {
    let mut out = Vec::new();
    for (number, lifecycle, successor, devices) in affected {
        let severity = if *lifecycle == Lifecycle::Discontinued { Severity::Warning } else { Severity::Info };
        for tag in devices {
            let message = match (lifecycle, successor.is_empty()) {
                (Lifecycle::Discontinued, true) => tr_fmt!("{}: part {} is discontinued", tag, number),
                (Lifecycle::Discontinued, false) => tr_fmt!("{}: part {} is discontinued, successor {}", tag, number, successor),
                (_, true) => tr_fmt!("{}: part {} is being phased out", tag, number),
                (_, false) => tr_fmt!("{}: part {} is being phased out, successor {}", tag, number, successor),
            };
            out.push(Issue::plain(severity, message, None));
        }
    }
    out
}

fn use_successors(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let only = a.str("number");
        let mut changed = Vec::new();
        let mut missing = Vec::new();
        for (number, _, successor, devices) in affected(prj) {
            if only.is_some_and(|n| n != number) || successor.is_empty() {
                continue;
            }
            if !prj.parts.iter().any(|p| p.number == successor) {
                missing.push(successor);
                continue;
            }
            for tag in devices {
                if let Some(d) = prj.devices.get_mut(&tag) {
                    for r in d.parts.iter_mut().filter(|r| r.number == number) {
                        r.number = successor.clone();
                    }
                    changed.push(json!({ "device": tag, "old": number, "new": successor }));
                }
            }
        }
        missing.sort();
        missing.dedup();
        Ok(json!({ "changed": changed, "missing_successors": missing }))
    })
}

#[cfg(test)]
mod tests;
