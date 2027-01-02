//! The property editors of the plugins as commands, and the built-in one: the mounting sites the project uses.

use super::{Editors, OBJECT};
use crate::params::{self, optional, param, Args, Kind};
use crate::{coded, ErrorKind, PropertyAsk, PropertyChoice, PropertyEditor, PropertyEditorKind, Registry};
use openecraft_core::model::Project;
use openecraft_core::properties::{self, Object};
use openecraft_core::schema::path;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const SITES: [&str; 2] = ["device.mounting_site", "function.mounting_site"];

pub(super) fn register(reg: &mut Registry, editors: &Editors) {
    reg.property_choices("used_mounting_sites", tr_const!("Mounting sites the project uses"), &SITES, used_sites);
    // Read when a command runs: those of other plugins may come later.
    let all = |e: &Editors| e.read().map(|e| e.clone()).unwrap_or_default();
    let e = editors.clone();
    reg.command_ctx(
        "list_property_editors",
        tr_const!("Lists the editors for the values of properties: the keys of their properties, and whether they have a dialog or offer values"),
        vec![optional("key", Kind::Str, tr_const!("Property key"))],
        move |_, a| {
            let key = a.str("key").filter(|k| !k.is_empty());
            let listed = all(&e).into_iter().filter(|e| key.is_none_or(|k| e.keys.iter().any(|own| own == properties::split_key(k).0)));
            Ok(listed.map(|e| json!({ "name": e.name, "title": params::text(&e.title), "keys": e.keys, "dialog": matches!(e.kind, PropertyEditorKind::Dialog { .. }) })).collect::<Vec<_>>().into())
        },
    );
    let e = editors.clone();
    reg.command_ctx(
        "get_property_editor",
        tr_const!("Asks a property editor about an object: the values it offers, the fields of its dialog, or the value of the fields given. It changes nothing: set_properties writes the value"),
        vec![
            param("editor", Kind::Str, tr_const!("Name of the editor, see list_property_editors")),
            OBJECT,
            param("key", Kind::Str, tr_const!("Property key")),
            optional("fields", Kind::Object, tr_const!("The fields of its dialog with their values")),
        ],
        move |c, a| ask(c.project(), a, &all(&e)),
    );
}

/// The mounting sites devices and functions have, each once: both share them, as both name the same places.
fn used_sites(q: &PropertyAsk) -> Result<Vec<PropertyChoice>, String> {
    let _kept = properties::keep_device_symbols(q.prj);
    let mut used = BTreeSet::new();
    for d in SITES.iter().filter_map(|key| properties::def(q.prj, key)) {
        for object in path::objects(q.prj, d.class) {
            used.extend(properties::stored(q.prj, &object, &d.key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()));
        }
    }
    Ok(used.into_iter().map(|value| PropertyChoice { value, ..Default::default() }).collect())
}

fn ask(prj: &Project, a: &Args, editors: &[PropertyEditor]) -> Result<Value, String> {
    let (name, object, key) = (a.req("editor"), a.req("object"), a.req("key"));
    let editor = editors.iter().find(|e| e.name == name).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No property editor {}", name)))?;
    let objects = [Object::parse(prj, object)?];
    let d = properties::def(prj, key).filter(|d| editor.edits(d) && objects[0].classes(prj).contains(&d.class));
    let d = d.ok_or_else(|| tr_fmt!("The property editor {} is not for {} of {}", name, key, object))?;
    let value = if d.field || d.setting { properties::get(prj, &objects[0], key) } else { properties::stored(prj, &objects[0], key).unwrap_or_default().into_owned() };
    let q = PropertyAsk { prj, objects: &objects, key, value: &value };
    let fields = a.value("fields").and_then(Value::as_object);
    match (&editor.kind, fields) {
        (PropertyEditorKind::Choices(run), _) => Ok(json!({ "choices": run(&q)? })),
        (PropertyEditorKind::Dialog { form, .. }, None) => {
            let form = form(&q)?;
            Ok(json!({ "title": params::text(&form.title), "fields": form.fields }))
        }
        (PropertyEditorKind::Dialog { form, value }, Some(fields)) => {
            params::check(&form(&q)?.fields, fields)?;
            Ok(json!({ "value": value(&q, &Args(fields))? }))
        }
    }
}

#[cfg(test)]
mod tests;
