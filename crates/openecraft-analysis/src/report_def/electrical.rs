//! The rows of the roots of the electrical calculations and their verification: the safety functions, the rule checks,
//! the loads, the load budget of the power supplies and the assembly ratings.

use super::{text_value, DerivedRows};
use crate::reports::electrical_reports::num;
use openecraft_core::issue::IssueText;
use openecraft_core::format_lang::Value;
use openecraft_core::model::Project;
use openecraft_core::netlist::{Connection, Netlist};
use openecraft_core::properties::DerivedKind;
use openecraft_core::safety::{evaluate, pl_text};
use openecraft_i18n::{tr, tr_fmt};

/// A calculated value as a number with the digits an `f32` has; empty without one.
pub(super) fn number(x: Option<f32>) -> Value {
    x.and_then(|x| x.to_string().parse::<f64>().ok()).filter(|x| x.is_finite()).map_or(Value::Empty, Value::Num)
}

/// The subsystems of each safety function, then a row of the function: its name, the subsystem (`Safety function` on
/// the row of the function) and what it is as `kind` (`subsystem` or `function`, the same in every language), category,
/// DCavg, MTTFd and PFHd as numbers and as the safety functions show them (`dc_text`, `mttfd_text`, `pfh_text`), the PL,
/// then on the row of the function the required PL, the result and whether it is `met`; on every row the data that is
/// `missing` and the `verdict` (`pass`, `fail` or `not_verified`).
pub(super) fn safety(prj: &Project) -> DerivedRows {
    let pfh = |p: Option<f32>| p.map(|p| format!("{p:.2e}")).unwrap_or_else(|| "–".into());
    let missing = |list: &[&IssueText]| text_value(&list.iter().map(|t| t.text()).collect::<Vec<_>>().join("; "));
    let mut rows = Vec::new();
    for f in &prj.electrical.safety {
        let e = evaluate(prj, f);
        for (s, r) in f.subsystems.iter().zip(&e.subsystems) {
            let values = vec![
                text_value(&f.name),
                text_value(&s.name),
                text_value("subsystem"),
                text_value(s.category.map_or("–", |c| c.title())),
                number(Some(r.dc)),
                text_value(&num(r.dc, 0)),
                number(r.mttfd),
                text_value(&r.mttfd.map(|m| num(m, 1)).unwrap_or_else(|| "–".into())),
                number(r.pfh),
                text_value(&pfh(r.pfh)),
                text_value(&r.pl_text()),
                Value::Empty,
                Value::Empty,
                Value::Empty,
                missing(&r.missing.iter().collect::<Vec<_>>()),
                text_value(r.verdict().key()),
            ];
            rows.push((values, None));
        }
        let values = vec![
            text_value(&f.name),
            text_value(tr("Safety function")),
            text_value("function"),
            Value::Empty,
            Value::Empty,
            Value::Empty,
            Value::Empty,
            Value::Empty,
            number(e.pfh),
            text_value(&pfh(e.pfh)),
            text_value(&e.pl_text()),
            text_value(&pl_text(Some(f.required))),
            text_value(e.verdict().title()),
            Value::Bool(e.is_met()),
            Value::Empty,
            text_value(e.verdict().key()),
        ];
        rows.push((values, None));
    }
    DerivedRows::new(DerivedKind::Safety, rows)
}

/// The rules of the active rule sets, each leading to the first violation with a place: its set, its message, how
/// many items it `checked`, how many are `violations` and the first eight of them (`items`, `…` after them).
pub(super) fn rule_checks(prj: &Project, conns: &[Connection]) -> DerivedRows {
    let rows = openecraft_core::rules::verify(prj, conns)
        .into_iter()
        .map(|r| {
            let mut items: Vec<String> = r.failed.iter().take(8).map(|i| i.label.clone()).collect();
            if r.failed.len() > 8 {
                items.push("…".into());
            }
            let target = r.failed.iter().find_map(|i| i.target.filter(|t| t.1 != 0));
            let values = vec![text_value(&r.set), text_value(&r.check.message), Value::Num(r.checked as f64), Value::Num(r.failed.len() as f64), text_value(&items.join(", "))];
            (values, target)
        })
        .collect();
    DerivedRows::new(DerivedKind::RuleCheck, rows)
}

/// The rows of the load calculation: the loads of the mains and the load of each protective device, each leading to its
/// symbol, then the sums. `kind` is what a row is, the same in every language: `load`, `feeder`, `installed`, `demand`,
/// `phase` or `unbalance`. The cells (`type` is the column Kind), then the values behind them as numbers: `rated` the
/// rated current of a protective device, `loads` how many are behind it.
pub(super) fn loads(prj: &Project, nl: &Netlist) -> DerivedRows {
    let c = openecraft_core::loads::calculate(prj, nl);
    let row = |cells: [String; 7], kind: &str, [power, apparent, current, rated]: [Option<f32>; 4], loads: Value| -> Vec<Value> {
        let mut values: Vec<Value> = cells.iter().map(|v| text_value(v)).collect();
        values.extend([text_value(kind), number(power), number(apparent), number(current), number(rated), loads]);
        values
    };
    let none = String::new;
    let mut rows = Vec::new();
    for l in &c.loads {
        let phases = l.phases.iter().cloned().collect::<Vec<_>>().join(" ");
        let cells = [l.device.clone(), l.kind.title().into(), l.feeder.clone(), phases, num(l.power, 2), num(l.apparent, 2), num(l.current, 2)];
        rows.push((row(cells, "load", [Some(l.power), Some(l.apparent), Some(l.current), None], Value::Empty), Some(l.target)));
    }
    for f in &c.feeders {
        // The rated current stands in the column of the apparent power.
        let cells = [f.device.clone(), if f.diversity < 1.0 { tr_fmt!("Loads behind it: {} (diversity factor {})", f.loads, num(f.diversity, 2)) } else { tr_fmt!("Loads behind it: {}", f.loads) }, none(), none(), none(), num(f.rated, 1), num(f.current, 2)];
        rows.push((row(cells, "feeder", [None, None, Some(f.current), Some(f.rated)], Value::Num(f.loads as f64)), Some(f.target)));
    }
    let mut sum = |label: String, [kw, kva, a]: [String; 3], kind: &str, [power, apparent, current]: [Option<f32>; 3]| {
        rows.push((row([label, none(), none(), none(), kw, kva, a], kind, [power, apparent, current, None], Value::Empty), None));
    };
    sum(tr("Installed").into(), [num(c.installed.0, 2), num(c.installed.1, 2), none()], "installed", [Some(c.installed.0), Some(c.installed.1), None]);
    let demand = tr_fmt!("Demand (diversity factor {})", num(c.diversity, 2));
    sum(demand, [none(), num(c.demand, 2), num(c.demand_current, 1)], "demand", [None, Some(c.demand), Some(c.demand_current)]);
    for (p, i) in &c.phases {
        sum(tr_fmt!("Phase {}", p), [none(), none(), num(*i, 2)], "phase", [None, None, Some(*i)]);
    }
    if c.phases.len() >= 3 {
        sum(tr_fmt!("Unbalance {} %", num(c.unbalance, 0)), [none(), none(), none()], "unbalance", [None; 3]);
    }
    DerivedRows::new(DerivedKind::Load, rows)
}

/// The devices each power supply feeds, then the supply itself: `kind` is `load`, `unknown` for a device without
/// consumption data or `total` for the supply. All lead to the supply.
pub(super) fn power_supply_loads(prj: &Project, nl: &Netlist) -> DerivedRows {
    let mut rows = Vec::new();
    for b in openecraft_core::loads::calculate(prj, nl).budgets {
        let mut push = |[device, current, rated, utilisation]: [String; 4], kind: &str, numbers: [Option<f32>; 3]| {
            let mut values = [&b.device, &device, &current, &rated, &utilisation].map(|v| text_value(v)).to_vec();
            values.push(text_value(kind));
            values.extend(numbers.map(number));
            rows.push((values, Some(b.target)));
        };
        for (tag, i) in &b.loads {
            push([tag.clone(), num(*i, 3), String::new(), String::new()], "load", [Some(*i), None, None]);
        }
        for tag in &b.without_data {
            push([tag.clone(), "?".into(), String::new(), String::new()], "unknown", [None; 3]);
        }
        let used = b.current / b.rated.max(0.01) * 100.0;
        push([tr("Total").into(), num(b.current, 2), num(b.rated, 1), num(used, 0)], "total", [Some(b.current), Some(b.rated), Some(used)]);
    }
    DerivedRows::new(DerivedKind::PowerSupplyLoad, rows)
}

/// The rating plate of each switchgear assembly (IEC 61439-2, 6.1) with what it is built into, as the assembly ratings
/// show it, then its values as numbers (currents of the ratings and faults in kA as there); `load` is the current of the
/// outgoing circuits with the diversity factor. A value that is not declared shows as `–` and is empty as a number.
pub(super) fn assemblies(prj: &Project, nl: &Netlist, conns: &[Connection]) -> DerivedRows {
    let list = openecraft_core::assembly::assemblies(prj);
    let dash = || "–".to_string();
    let amps = |a: f32| format!("{a:.0}");
    let ka = |a: f32| format!("{:.1}", a / 1000.0);
    let shown = |v: f32, f: &dyn Fn(f32) -> String| if v > 0.0 { f(v) } else { dash() };
    let given = |v: f32| number(Some(v).filter(|v| *v > 0.0));
    let s = &prj.electrical.supply;
    let rows = list
        .iter()
        .zip(openecraft_core::assembly::verify(prj, nl, conns, &list))
        .map(|(a, v)| {
            let r = &a.ratings;
            let icc = |x: f32| if r.icc_protection > 0.0 { tr_fmt!("{} (protective device up to {} A)", format!("{x}"), amps(r.icc_protection)) } else { format!("{x}") };
            let incoming: Vec<String> = v.incoming.iter().map(|(tag, i)| format!("{tag} {} A", amps(*i))).collect();
            // The forms of separation of its sections (`panel::separation`).
            let mut forms = Vec::new();
            for f in a.enclosures.iter().filter_map(|&ei| prj.layout.enclosures[ei].separation) {
                if !forms.contains(&f) {
                    forms.push(f);
                }
            }
            let forms: Vec<String> = forms.into_iter().map(|f| f.title()).collect();
            let cells = [
                a.name.clone(),
                shown(s.voltage, &amps),
                shown(s.frequency, &amps),
                shown(r.current, &amps),
                if r.diversity > 0.0 { format!("{}", r.diversity) } else { tr("by table 101").to_string() },
                shown(r.icw, &|x| tr_fmt!("{} for {} s", format!("{x}"), format!("{}", r.icw_seconds()))),
                shown(r.ipk, &|x| format!("{x}")),
                shown(r.icc, &icc),
                if r.ip.trim().is_empty() { dash() } else { r.ip.trim().to_string() },
                if forms.is_empty() { dash() } else { forms.join(", ") },
                if incoming.is_empty() { dash() } else { incoming.join(", ") },
                if v.outgoing.is_empty() { dash() } else { tr_fmt!("{} × RDF {} = {}", amps(v.outgoing.iter().fold(0.0, |sum, o| sum + o.1)), format!("{}", v.diversity), amps(v.load)) },
                v.ik.map(|x| ka(x.0)).unwrap_or_else(dash),
                v.ik.map(|x| ka(x.1)).unwrap_or_else(dash),
            ];
            let mut values: Vec<Value> = cells.iter().map(|v| text_value(v)).collect();
            values.extend([s.voltage, s.frequency, r.current, r.diversity, r.icw, r.ipk, r.icc, v.load].map(given));
            values.extend([v.ik.map(|x| x.0 / 1000.0), v.ik.map(|x| x.1 / 1000.0)].map(number));
            (values, None)
        })
        .collect();
    DerivedRows::new(DerivedKind::Assembly, rows)
}
