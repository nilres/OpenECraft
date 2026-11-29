//! Import of the projects of the freeware program *Elektroplanung* (`.epr`): a file
//! becomes a project of its own. The plants are the functions (`=`) of the pages, a
//! sheet is a page, and every symbol of the file becomes a project symbol with its
//! drawing and connection points, so that nothing depends on the library of the old
//! program. `docs/epr-format.md` describes the file format.

mod chunk;
mod convert;
mod file;
mod plan;
mod symbol;

use crate::model::Project;
use openecraft_i18n::tr_fmt;

/// A project read from a file of another program.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub project: Project,
    /// What the file holds and the project does not: one sentence each, for the user.
    pub left_out: Vec<String>,
}

/// What an import is told to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    /// A sheet whose drawing is larger than the drawing area of its page is scaled
    /// down to fit.
    pub fit: bool,
    /// The floor plans among the sheets become buildings of the layout: a level with
    /// the rooms, doors and devices of each, and its page the installation plan of
    /// that level.
    pub rooms: bool,
    /// Scale of the floor plans, 1 : n; 0 takes what a text of the sheet names
    /// (`M 1:50`), else 1 : 50.
    pub plan_scale: f32,
}

/// Whether the bytes are a project of Elektroplanung.
pub fn is_epr(bytes: &[u8]) -> bool {
    chunk::is_epr(bytes)
}

/// The project of an `.epr` file.
pub fn import(bytes: &[u8]) -> Result<Import, String> {
    import_with(bytes, Options::default())
}

pub fn import_with(bytes: &[u8], options: Options) -> Result<Import, String> {
    let root = chunk::read(bytes)?;
    Ok(convert::convert_with(&file::File::read(&root), options))
}

/// What to know about an `.epr` file before it is imported, in sentences, each with
/// lines of details below it: how many sheets do not fit the drawing area of their
/// page (each of them with how far it reaches over the area in percent of it), and
/// the floor plans the parameter `rooms` builds in the layout with their rooms, doors
/// and devices.
pub fn notes(bytes: &[u8]) -> Result<Vec<String>, String> {
    let root = chunk::read(bytes)?;
    let file = file::File::read(&root);
    let (sheets, over) = convert::oversized(&file);
    let percent = |part: f32| ((part * 100.0).round() as i32).max(1);
    let mut out = Vec::new();
    match over.iter().map(|o| percent(o.over)).max() {
        Some(most) => {
            let mut note = tr_fmt!("{} of {} sheets do not fit the drawing area of their page: they reach over it by up to {} %", over.len(), sheets, most);
            for o in &over {
                note.push_str(&format!("\n{}: {} %", o.sheet, percent(o.over)));
            }
            out.push(note);
        }
        None if sheets > 0 => out.push(tr_fmt!("{} of {} sheets do not fit the drawing area of their page", 0, sheets)),
        None => {}
    }
    let plans = convert::floor_plans(&file);
    if !plans.is_empty() {
        let sum = |of: fn(&convert::Seen) -> usize| plans.iter().map(of).sum::<usize>();
        let mut note = tr_fmt!("{} sheets are floor plans with {} rooms, {} doors and {} devices in them", plans.len(), sum(|p| p.rooms), sum(|p| p.doors), sum(|p| p.devices));
        for p in &plans {
            note.push('\n');
            note.push_str(&tr_fmt!("{}: {} rooms, {} doors, {} devices", p.sheet, p.rooms, p.doors, p.devices));
        }
        out.push(note);
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
