//! The function texts of the functions of one device, to bring them into line (roadmap F04.7).

use crate::model::released::Refusal;
use crate::model::{Project, SymbolInst};
use crate::{frame, functions, properties, representation};
use openecraft_i18n::tr_fmt;

/// A function of the device with its function text.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionText {
    pub id: u64,
    /// The name of its function definition.
    pub definition: String,
    /// The key of its representation type; none: it is placed on no page.
    pub representation: Option<&'static str>,
    /// Its designation, that of a terminal or a PLC point.
    pub label: String,
    pub pins: Vec<String>,
    /// Where it is placed, as a cross reference with the whole page name; empty: on no page.
    pub position: String,
    /// The text entered.
    pub text: String,
    /// What the page shows without a text entered: the path function text of the column.
    pub inherited: String,
    /// It, or a further placement of it, is on a released page: its text stays.
    pub released: bool,
}

fn is_function(prj: &Project, s: &SymbolInst, tag: &str) -> bool {
    s.tag == tag && !s.is_placement() && !s.is_cable_symbol() && prj.symbol(&s.sym).is_some_and(|d| d.func.has_tag())
}

/// The released pages that show the function `id`.
fn refusal(prj: &Project, id: u64) -> Refusal {
    Refusal::of(prj, prj.pages.iter().filter(|p| p.locked && p.symbols.iter().any(|s| s.id == id || s.function == id)).map(|p| p.id))
}

/// The functions of the device `tag` in the order of the pages, then those placed on none. A further placement shows
/// the text of its function and has no row.
pub fn of_device(prj: &Project, tag: &str) -> Vec<FunctionText> {
    let row = |s: &SymbolInst, page: Option<usize>| FunctionText {
        id: s.id,
        definition: functions::of_symbol(prj, s).map(|d| d.title()).unwrap_or_default(),
        representation: page.map(|p| representation::placed_type(prj, p, s).key),
        label: s.label.clone(),
        pins: s.pins.iter().filter(|p| !p.is_empty()).cloned().collect(),
        position: page.map(|p| format!("{}{}", prj.page_designation(&prj.pages[p]), frame::cross_reference_named(prj, p, &prj.pages[p].name, s.pos, false))).unwrap_or_default(),
        text: prj.function_of(s).function_text.clone(),
        inherited: page.filter(|_| prj.function_of(s).function_text.is_empty()).map(|p| properties::shown_function_text(prj, p, s).to_string()).unwrap_or_default(),
        released: !refusal(prj, s.id).is_empty(),
    };
    let placed = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (s, Some(i))));
    let unplaced = prj.unplaced_functions().map(|s| (s, None));
    placed.chain(unplaced).filter(|(s, _)| is_function(prj, s, tag)).map(|(s, page)| row(s, page)).collect()
}

/// Enters function texts of functions of the device `tag` and gives the ids of those changed. Refused as a whole for a
/// function that is not one of the device, and for a change of one a released page shows.
pub fn set(prj: &mut Project, tag: &str, texts: &[(u64, String)]) -> Result<Vec<u64>, String> {
    let of_id = |prj: &Project, id: u64| properties::find_symbol(prj, id).map(|f| f.1).or_else(|| prj.unplaced_functions().find(|s| s.id == id)).filter(|s| is_function(prj, s, tag)).map(|s| prj.function_of(s).function_text.clone());
    let mut changes = Vec::new();
    let mut released = Refusal::default();
    for (id, text) in texts {
        let old = of_id(prj, *id).ok_or_else(|| tr_fmt!("{} is no function of {}", id, tag))?;
        if old != *text {
            released.merge(refusal(prj, *id));
            changes.push((*id, text));
        }
    }
    if !released.is_empty() {
        return Err(released.refuse());
    }
    for (id, text) in &changes {
        let placed = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == *id));
        let s = match placed {
            Some(p) => prj.pages[p].symbols.iter_mut().find(|s| s.id == *id),
            None => prj.unplaced_function_mut(*id),
        };
        s.expect("found above").function_text.clone_from(text);
    }
    Ok(changes.into_iter().map(|c| c.0).collect())
}

/// Gives every function of the device `tag` the function text `text`, apart from those a released page shows. Gives
/// the ids of the functions changed and of those left out.
pub fn set_all(prj: &mut Project, tag: &str, text: &str) -> Result<(Vec<u64>, Vec<u64>), String> {
    let (kept, open): (Vec<_>, Vec<_>) = of_device(prj, tag).into_iter().filter(|r| r.text != text).partition(|r| r.released);
    let texts: Vec<(u64, String)> = open.into_iter().map(|r| (r.id, text.to_string())).collect();
    Ok((set(prj, tag, &texts)?, kept.into_iter().map(|r| r.id).collect()))
}

#[cfg(test)]
mod tests;
