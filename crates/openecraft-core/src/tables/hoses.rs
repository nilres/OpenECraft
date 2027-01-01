//! The table of hoses, tubes and pipes (roadmap F17.15): one row per line of the fluid netlist with what it is, set
//! or from the defaults of its medium, as the hose lists have it.

use super::*;
use crate::fluid::{self, HoseConfig, LineKind, LineType, Medium};
use openecraft_i18n::{with_lang, Lang};

pub(super) const COLUMNS: [Column; 15] = [
    col(tr_const!("From"), false),
    col(tr_const!("To"), false),
    col(tr_const!("Line"), true),
    col(tr_const!("Hose number"), true),
    col(tr_const!("Type"), true),
    col(tr_const!("Medium"), true),
    col(tr_const!("Nominal size"), true),
    col(tr_const!("Colour"), true),
    col(tr_const!("Length (m)"), true),
    col(tr_const!("Part"), true),
    col(tr_const!("Fitting at the start"), true),
    col(tr_const!("Fitting at the end"), true),
    col(tr_const!("Max. pressure (bar)"), true),
    col(tr_const!("Min. bend radius (mm)"), true),
    col(tr_const!("Pages"), false),
];

/// The number of a cell; none set: empty.
fn number(value: f32) -> String {
    if value > 0.0 { value.to_string() } else { String::new() }
}

pub(super) fn rows(prj: &Project, open: &Netlist) -> Vec<Row> {
    fluid::fluid_nets(prj, open).into_iter().map(|line| row(prj, &open.nets[line.index], &line)).collect()
}

fn row(prj: &Project, net: &Net, line: &fluid::FluidNet) -> Row {
    let (_, _, color, length) = fluid::props_of(prj, net);
    let c = fluid::config_of(prj, net);
    let mut ends = line.ports.iter().map(|p| p.designation.clone());
    Row {
        key: net_key(net),
        cells: vec![
            ends.next().unwrap_or_default(),
            ends.collect::<Vec<_>>().join(", "),
            line.line.title().into(),
            line.number.clone(),
            c.line().title().into(),
            line.medium.title().into(),
            line.size.clone(),
            color,
            number(length),
            c.part,
            c.fitting_a,
            c.fitting_b,
            number(c.pressure),
            number(c.bend_radius),
            pages_text(prj, net.wires.iter().map(|w| w.0)),
        ],
        target: net.wires.iter().min_by_key(|w| w.1).copied(),
        locked: net.wires.iter().any(|w| prj.pages[w.0].locked),
    }
}

/// The entry of `all` a cell names: by its code or by its title in any language, as a file may have been written in
/// another one than it is read in.
fn named<T: Copy>(all: &[T], value: &str, code: fn(T) -> &'static str, title: fn(T) -> &'static str) -> Option<T> {
    let is = |text: &str| text.to_lowercase() == value.to_lowercase();
    all.iter().copied().find(|t| is(code(*t)) || is(title(*t))).or_else(|| all.iter().copied().find(|t| Lang::ALL.into_iter().any(|l| with_lang(l, || is(title(*t))))))
}

/// Changes one cell of the line with the wire `key`. An empty kind of line, type or medium goes back to the default.
pub(super) fn set(prj: &mut Project, open: &Netlist, key: &str, column: usize, value: &str) -> Result<bool, String> {
    let none = || tr_fmt!("No hose {}", key);
    let id: u64 = key.parse().map_err(|_| none())?;
    let net = open.net_of_wire(id).filter(|n| n.fluid && !n.mixed).ok_or_else(none)?;
    if net.wires.iter().any(|w| prj.pages[w.0].locked) {
        return Err(locked_error(prj, net.wires.iter().map(|w| prj.pages[w.0].id)));
    }
    let (_, size, color, _) = fluid::props_of(prj, net);
    match column {
        3 => return super::set(prj, open, TableKind::Connections, key, 3, value),
        // What the row shows already, its own or a default, is no change.
        6 if size == value => return Ok(false),
        7 if color == value => return Ok(false),
        6 => return super::set(prj, open, TableKind::Connections, key, 5, value),
        7 => return super::set(prj, open, TableKind::Connections, key, 4, value),
        _ => {}
    }
    let mut config = fluid::own_config(prj, net);
    let name = COLUMNS[column].name;
    let (mut medium, mut length) = (None, None);
    match column {
        2 if value.is_empty() => config.kind = None,
        2 => {
            let kind = named(&LineKind::ALL, value, LineKind::code, LineKind::title).ok_or_else(|| tr_fmt!("Unknown kind of line: {}", value))?;
            if fluid::kind_of_line(prj, net) == kind {
                return Ok(false);
            }
            config.kind = Some(kind);
        }
        4 if value.is_empty() => config.line = None,
        4 => {
            let line = named(&LineType::ALL, value, LineType::code, LineType::title).ok_or_else(|| tr_fmt!("Unknown line type: {}", value))?;
            if fluid::config_of(prj, net).line() == line {
                return Ok(false);
            }
            config.line = Some(line);
        }
        5 if value.is_empty() => medium = Some(None),
        5 => {
            let m = named(&Medium::ALL, value, Medium::code, Medium::title).ok_or_else(|| tr_fmt!("Unknown medium: {}", value))?;
            if fluid::props_of(prj, net).0 == m {
                return Ok(false);
            }
            medium = Some(Some(m));
        }
        8 => length = Some(amount(name, value)?),
        9 => config.part = value.into(),
        10 => config.fitting_a = value.into(),
        11 => config.fitting_b = value.into(),
        12 => config.pressure = amount(name, value)?,
        13 => config.bend_radius = amount(name, value)?,
        _ => return Err(tr_fmt!("Unknown column: {}", column)),
    }
    // Only what the column is of: a line whose wires differ elsewhere stays as it is there.
    let hose: Option<Option<HoseConfig>> = (medium.is_none() && length.is_none()).then(|| (!config.is_default()).then_some(config));
    let mut changed = false;
    for &(page, id) in &net.wires {
        let Some(w) = prj.pages[page].wires.iter_mut().find(|w| w.id == id) else { continue };
        let next = (medium.unwrap_or(w.medium), length.unwrap_or(w.length), hose.clone().unwrap_or_else(|| w.hose.clone()));
        if (w.medium, w.length, &w.hose) != (next.0, next.1, &next.2) {
            (w.medium, w.length, w.hose) = next;
            changed = true;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests;
