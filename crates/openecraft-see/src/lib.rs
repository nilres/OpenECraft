//! Projects of SEE Electrical (`.sep`): a Jet database with the devices, connection points and connections, and a
//! drawing in each page. What is known of the format comes from example projects their authors published.

mod cables;
mod devices;
pub mod drawing;
mod graphics;
mod pages;
mod tables;
mod wiring;

use openecraft_import::model::{Loss, LossKind, Source};
use std::collections::BTreeSet;

/// How many places a report names.
const PLACES: usize = 30;

/// Reads a project. `name`: that of its file.
pub fn read(data: &[u8], name: &str) -> Result<Source, String> {
    let tables = tables::Tables::read(data)?;
    let mut pages = pages::read(&tables, name);
    wiring::wire(&tables, &mut pages);
    devices::devices(&tables, &mut pages);
    let mut out = pages.out;
    for (table, count) in &tables.unread {
        out.losses.push(Loss { kind: LossKind::Missing, text: "row of a table that could not be read".into(), count: *count, place: table.clone() });
    }
    for (kind, text, places) in pages.report {
        let mut seen = BTreeSet::new();
        let different: Vec<&str> = places.iter().map(String::as_str).filter(|p| seen.insert(*p)).collect();
        let mut place = different[..different.len().min(PLACES)].join("; ");
        if different.len() > PLACES {
            place.push_str("; …");
        }
        out.losses.push(Loss { kind, text: text.into(), count: places.len(), place });
    }
    Ok(out)
}
