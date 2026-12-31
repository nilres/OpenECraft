//! Functions of a device generated from a numbering pattern (roadmap F11.3): the pattern gives connection point
//! designations, which the connection points of the symbol divide into functions. They are on no page yet
//! ([`Project::unplaced_functions`]); each is placed later and stays the same function.

use crate::model::Project;
use crate::placement_ops;
use crate::terminal_gen::{counted, number};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::HashSet;

/// As many designations are generated at once at most.
pub const MAX_DESIGNATIONS: usize = 1000;

/// The designations of a pattern: a list separated by commas, semicolons or blanks (`13, 14`). A range at its end goes
/// on with the ones before it: `1-6`, `1a, 1b, 2a-8b`, `13, 14, 23-44` (by tens, as 23 follows 13).
pub fn designations(pattern: &str) -> Result<Vec<String>, String> {
    let list: Vec<&str> = pattern.split([',', ';', ' ']).map(str::trim).filter(|d| !d.is_empty()).collect();
    let Some((last, before)) = list.split_last() else { return Err(tr("Give the connection point designations, e.g. 13, 14 or 1-6").into()) };
    let range = last.match_indices('-').find_map(|(at, _)| repeats(before, &last[..at], &last[at + 1..]));
    // The first ones, how far the number goes on each time, and how often.
    let (first, step, more) = match range {
        Some((step, more)) if before.is_empty() => (vec![last.split_once('-').map_or(*last, |r| r.0)], step, more),
        Some((step, more)) => (before.to_vec(), step, more),
        None => (list.clone(), 0, 0),
    };
    if first.len().saturating_mul(more as usize + 1) > MAX_DESIGNATIONS {
        return Err(tr_fmt!("At most {} designations can be generated at once", MAX_DESIGNATIONS));
    }
    (0..=more).flat_map(|n| first.iter().map(move |d| counted(d, n * step))).collect()
}

/// Whether the range `from`-`to` goes on with `before`: by how much each time and how often.
fn repeats(before: &[&str], from: &str, to: &str) -> Option<(u32, u32)> {
    let is = |d: &str, n: u32, wanted: &str| counted(d, n).is_ok_and(|c| c == wanted);
    let (first, last) = match before {
        // The range alone: every number of it.
        [] => {
            let more = number(to)?.checked_sub(number(from)?).filter(|n| *n > 0)?;
            return is(from, more, to).then_some((1, more));
        }
        list => (list[0], list[list.len() - 1]),
    };
    let step = number(from)?.checked_sub(number(first)?).filter(|n| *n > 0)?;
    let way = number(to)?.checked_sub(number(last)?).filter(|n| *n > 0 && n % step == 0)?;
    (is(first, step, from) && is(last, way, to)).then_some((step, way / step))
}

/// The connection points of each function [`generate`] would make, or why it would not.
pub fn plan(prj: &Project, tag: &str, sym: &str, pattern: &str) -> Result<Vec<Vec<String>>, String> {
    let points = placement_ops::unplaced_symbol(prj, tag, sym, &[])?.pins.len();
    if points == 0 {
        return Err(tr_fmt!("The symbol {} has no connection points to number", sym));
    }
    let all = designations(pattern)?;
    if all.len() % points != 0 {
        return Err(tr_fmt!("{} designations cannot be divided into functions with {} connection points", all.len(), points));
    }
    let on_pages = prj.pages.iter().flat_map(|p| &p.symbols);
    let mut taken: HashSet<&str> = on_pages.chain(prj.unplaced_functions()).filter(|s| s.tag == tag).flat_map(|s| s.pins.iter().map(String::as_str)).collect();
    if let Some(twice) = all.iter().find(|d| !taken.insert(d.as_str())) {
        return Err(tr_fmt!("{}: connection point {} would be there twice", tag, twice));
    }
    Ok(all.chunks(points).map(<[String]>::to_vec).collect())
}

/// Generates the functions of `pattern`, drawn by the symbol `sym`, for the device `tag` without placing them; the
/// device is made when it is missing. Gives the id and the connection points of each.
pub fn generate(prj: &mut Project, tag: &str, sym: &str, pattern: &str) -> Result<Vec<(u64, Vec<String>)>, String> {
    plan(prj, tag, sym, pattern)?.into_iter().map(|pins| Ok((placement_ops::create_unplaced(prj, tag, sym, &pins, "")?, pins))).collect()
}

#[cfg(test)]
mod tests;
