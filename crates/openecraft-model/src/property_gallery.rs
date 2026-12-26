//! The property gallery: premade formats that ship with the program or come from plugins (`Registry::gallery`). An entry is no part of a
//! project, in none of its lists and never computed, until it is added; then it is a property
//! of the user like any other, who can change its format, rename it or remove it.

use crate::block_format;
use crate::format_lang::Value;
use crate::model::properties::{DataType, FormatDef, Group, ObjectClass, PropDef};
use crate::model::Project;
use crate::properties::{self, Object};
use crate::schema::path;
use openecraft_i18n::{tr_const, tr_fmt};
use serde::Deserialize;
use std::borrow::Cow;

/// A premade format.
#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    /// Its name in commands, and the end of the key it gets in a project.
    pub key: Cow<'static, str>,
    /// English for one of the program, translated where it is shown.
    pub name: Cow<'static, str>,
    #[serde(default)]
    pub description: Cow<'static, str>,
    /// By its key, `device`.
    #[serde(deserialize_with = "class")]
    pub class: ObjectClass,
    pub format: Cow<'static, str>,
}

fn class<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ObjectClass, D::Error> {
    let key = String::deserialize(d)?;
    ObjectClass::from_key(&key).ok_or_else(|| serde::de::Error::custom(tr_fmt!("Unknown object class: {}", key)))
}

/// An entry of the program.
const fn shipped(key: &'static str, name: &'static str, description: &'static str, class: ObjectClass, format: &'static str) -> Entry {
    Entry { key: Cow::Borrowed(key), name: Cow::Borrowed(name), description: Cow::Borrowed(description), class, format: Cow::Borrowed(format) }
}

/// A text of the program in the language chosen, one of a plugin as it is.
fn shown(text: &str) -> String {
    openecraft_i18n::translation(text, openecraft_i18n::lang()).map_or_else(|| text.to_string(), String::from)
}

impl Entry {
    pub fn title(&self) -> String {
        shown(&self.name)
    }

    pub fn description(&self) -> String {
        shown(&self.description)
    }

    /// Why a project could not take it: a key that is no name, no name, a class without own properties, a format that
    /// does not parse.
    pub fn check(&self) -> Result<(), String> {
        properties::check_user_key(&format!("user.{}", self.key))?;
        if self.name.trim().is_empty() {
            return Err(tr_fmt!("The gallery entry {} has no name", self.key));
        }
        if self.class == ObjectClass::Part {
            return Err(tr_fmt!("The gallery entry {} is for parts, which have no properties of the user", self.key));
        }
        block_format::check_syntax(&self.format)
    }

    /// Whether its name, description or key has the text.
    pub fn matches(&self, filter: &str) -> bool {
        let f = filter.trim().to_lowercase();
        f.is_empty() || self.key.contains(&f) || self.title().to_lowercase().contains(&f) || self.description().to_lowercase().contains(&f)
    }
}

/// The entries of the program by object class; their keys stay as they are.
const ENTRIES: &[Entry] = &[
    shipped(
        "plc_io_table",
        tr_const!("PLC I/O table"),
        tr_const!("One text with a line for each I/O point of a card: address, function text and linked location in columns"),
        ObjectClass::Device,
        "join(\"\\n\", map(sort(device_functions[plc.address <> \"\"], plc.address),\n  style(plc.address, bold: true) & tab(3) & function.automatic_text & tab(3) & link(function.short_position, function)))",
    ),
    shipped(
        "plc_io_list",
        tr_const!("PLC I/O list"),
        tr_const!("The address, the function text and the linked location of each I/O point of a card as texts of their own"),
        ObjectClass::Device,
        "each point in sort(device_functions[plc.address <> \"\"], plc.address)\naddress:      point.plc.address\ndescription:  point.function.automatic_text\nlocation:     link(point.function.short_position, point)",
    ),
    shipped(
        "plc_channel_list",
        tr_const!("PLC channel list"),
        tr_const!("The channels of a module that has all of them on one symbol; a free channel keeps its row"),
        ObjectClass::Device,
        "each channel in channels\nname:     channel.name\naddress:  channel.address\nsymbol:   channel.symbol\ncomment:  channel.comment",
    ),
    shipped(
        "device_function_list",
        tr_const!("Functions of a device"),
        tr_const!("Each function of a device, such as the contacts of a relay, with its connection points and linked location"),
        ObjectClass::Device,
        "each part in device_functions\npoints:    part.function.pins\nsymbol:    part.function.symbol\nlocation:  link(part.function.short_position, part)",
    ),
    shipped(
        "wiring_list",
        tr_const!("Wiring of a device"),
        tr_const!("Each connection point of a device by its designation, with everything it is wired to"),
        ObjectClass::Device,
        "each point in connection_points[name <> \"\"]\neach end in point.target\nkey:       point.name\npoint:     point.name\ntarget:    link(end.device.tag, end)\nlocation:  link(end.function.short_position, end)",
    ),
    shipped(
        "connected_devices",
        tr_const!("Connected devices"),
        tr_const!("The tags of the devices the signal of a function leads to, through terminals, plugs and interruption points"),
        ObjectClass::Function,
        "join(\", \", distinct(map(connection_points.signal_target, device.tag)))",
    ),
    shipped(
        "connected_text",
        tr_const!("Text of the connected device"),
        tr_const!("The function text of the first device the signal of a function leads to, else its tag; also a format of the automatic function text"),
        ObjectClass::Function,
        "first(map(connection_points.signal_target, coalesce(function.function_text, device.shown_function_text, device.tag)))",
    ),
];

/// The entries of the program.
pub fn builtin() -> Vec<Entry> {
    ENTRIES.to_vec()
}

/// What an entry gives at an object; nothing where it is empty or fails.
pub fn shown_at(prj: &Project, e: &Entry, obj: &Object) -> Option<String> {
    let c = block_format::evaluate_text(prj, obj, &e.format).ok()?;
    Some(c.value).filter(|v| !matches!(v, Value::Error(_))).map(|v| v.text()).filter(|t| !t.trim().is_empty())
}

/// The first object of the project the entry gives something at, with that text.
pub fn preview(prj: &Project, e: &Entry) -> Option<(Object, String)> {
    let _kept = properties::keep_device_symbols(prj);
    path::objects(prj, e.class).into_iter().find_map(|o| shown_at(prj, e, &o).map(|t| (o, t)))
}

/// Adds an entry to the project as a property of the user, `key` or the first free one of its name. Returns its key.
pub fn add(prj: &mut Project, e: &Entry, key: Option<&str>) -> Result<String, String> {
    let free = |k: &str| properties::def(prj, k).is_none();
    let key = match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) if !free(k) => return Err(tr_fmt!("{} is already defined", k)),
        Some(k) => k.to_string(),
        None => {
            let first = format!("user.{}", e.key);
            if free(&first) { first } else { (2..).map(|n| format!("{first}_{n}")).find(|k| free(k)).expect("a free key") }
        }
    };
    let ty = if e.format.contains("\\n") { DataType::MultiLine } else { DataType::Text };
    properties::define(prj, PropDef {
        key: key.clone(), name: e.title(), description: e.description(), class: e.class, group: Group::User, ty,
        format: FormatDef { text: e.format.to_string(), ..Default::default() }, ..Default::default()
    })?;
    Ok(key)
}
