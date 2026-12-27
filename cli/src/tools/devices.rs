//! Device tools: assign parts, also from the parts server.

use super::{edit_copy, Args, Tool};
use crate::session::Session;
use openecraft_api::builtin::devices;
use openecraft_api::output::ASSIGN_PART;
use openecraft_core::parts::Part;
use serde_json::Value;

pub static TOOLS: &[Tool] = &[Tool { name: ASSIGN_PART.name, help: ASSIGN_PART.help, params: ASSIGN_PART.params, needs_project: true, run: assign_part }];

/// The part of the project or the built-in catalog, else of the parts server; the
/// assignment is shared with the editor (`openecraft_api::builtin::devices`).
fn assign_part(s: &mut Session, a: &Args) -> Result<Value, String> {
    let number = a.req("number");
    let prj = s.project()?;
    devices::check_tag(prj, a.req("tag"))?;
    let part = match devices::find_part(prj, number) {
        Some(p) => vec![p],
        None => match s.server.get(number) {
            Ok(Some(p)) => with_required(s, p),
            found => return Err(devices::unknown_part(s.project().ok(), number, found.err())),
        },
    };
    edit_copy(s, "assign_part", |prj| devices::assign_part(prj, part, a))
}

/// The part of the parts server with the accessories it requires, those of its accessory lists too: a device it is
/// assigned to gets them. One the server does not have stays a number.
fn with_required(s: &Session, part: Part) -> Vec<Part> {
    let mut wanted = part.required_accessories.clone();
    let mut found = vec![part];
    while let Some(number) = wanted.pop() {
        if found.iter().any(|p| p.number == number) {
            continue;
        }
        if let Ok(Some(p)) = s.server.get(&number) {
            if p.is_accessory_list() {
                wanted.extend(p.components.iter().map(|c| c.number.clone()));
            }
            found.push(p);
        }
    }
    found
}

#[cfg(test)]
mod tests;
