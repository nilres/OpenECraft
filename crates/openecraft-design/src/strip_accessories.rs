//! Entering accessories on a terminal strip (roadmap F08.4): adding one beside a terminal, moving
//! it to another place and taking it off ([`StripData::accessories`]).
//!
//! [`StripData::accessories`]: crate::model::StripData::accessories

use crate::model::{Project, StripAccessory};
use crate::strips;
use openecraft_i18n::tr_fmt;

/// Where an accessory stands: beside the terminal with this key, or of none at an end of the strip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place<'a> {
    pub terminal: Option<&'a str>,
    /// Before the terminal; without one at the start of the strip.
    pub before: bool,
}

/// The id of the terminal `place` names, 0 for none.
fn terminal_at(prj: &Project, strip: &str, place: Place) -> Result<u64, String> {
    let Some(key) = place.terminal else { return Ok(0) };
    let list = strips::all_terminals(prj, strip);
    let found = list.iter().find(|t| t.key == key).or_else(|| list.iter().find(|t| t.label == key));
    found.map(|t| t.id).ok_or_else(|| tr_fmt!("No terminal {} on strip {}", key, strip))
}

fn missing(strip: &str, index: usize) -> String {
    tr_fmt!("Strip {} has no entered accessory {}", strip, index + 1)
}

/// Enters the part `part` at `place` of `strip`, after those that stand there already.
pub fn add(prj: &mut Project, strip: &str, part: &str, place: Place) -> Result<(), String> {
    let found = crate::panel::part_by_number(prj, part).ok_or_else(|| tr_fmt!("Unknown part: {}", part))?;
    if strips::is_terminal_part(&found) {
        return Err(tr_fmt!("{} is a terminal, not an accessory", part));
    }
    let accessory = StripAccessory { part: found.number.clone(), terminal: terminal_at(prj, strip, place)?, before: place.before };
    // One of the catalog is kept in the project, as the parts of the devices are.
    crate::parts::ensure_in_project(prj, &crate::parts::PartsDb::default(), &accessory.part);
    prj.strips.entry(strip.to_string()).or_default().accessories.push(accessory);
    Ok(())
}

/// Puts the entered accessory `index` of `strip` to `place`, after those that stand there already.
pub fn move_to(prj: &mut Project, strip: &str, index: usize, place: Place) -> Result<(), String> {
    let terminal = terminal_at(prj, strip, place)?;
    let list = prj.strips.get_mut(strip).map(|d| &mut d.accessories).filter(|l| index < l.len()).ok_or_else(|| missing(strip, index))?;
    let moved = StripAccessory { terminal, before: place.before, ..list.remove(index) };
    list.push(moved);
    Ok(())
}

/// Takes the entered accessory `index` off `strip`; gives its part number.
pub fn remove(prj: &mut Project, strip: &str, index: usize) -> Result<String, String> {
    let list = prj.strips.get_mut(strip).map(|d| &mut d.accessories).filter(|l| index < l.len()).ok_or_else(|| missing(strip, index))?;
    Ok(list.remove(index).part)
}

/// Where the entered accessory `a` of `strip` stands, for a list.
pub fn place_title(prj: &Project, strip: &str, a: &StripAccessory) -> String {
    match strips::all_terminals(prj, strip).into_iter().find(|t| t.id == a.terminal) {
        Some(t) if a.before => tr_fmt!("before terminal {}", t.key),
        Some(t) => tr_fmt!("after terminal {}", t.key),
        None if a.terminal == 0 && a.before => openecraft_i18n::tr("at the start of the strip").into(),
        None if a.terminal == 0 => openecraft_i18n::tr("at the end of the strip").into(),
        None => openecraft_i18n::tr("its terminal is gone: at the end of the strip").into(),
    }
}
