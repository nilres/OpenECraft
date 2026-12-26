//! The property gallery: premade formats that ship with the program. An entry is no part of a
//! project, in none of its lists and never computed, until it is added; then it is a property
//! of the user like any other, who can change its format, rename it or remove it.

use crate::block_format;
use crate::format_lang::Value;
use crate::model::properties::{DataType, FormatDef, Group, ObjectClass, PropDef};
use crate::model::Project;
use crate::properties::{self, Object};
use crate::schema::path;
use openecraft_i18n::{tr, tr_const, tr_fmt};

/// A premade format.
pub struct Entry {
    /// Its name in commands, and the end of the key it gets in a project.
    pub key: &'static str,
    name: &'static str,
    description: &'static str,
    pub class: ObjectClass,
    pub format: &'static str,
}

impl Entry {
    pub fn title(&self) -> &'static str {
        tr(self.name)
    }

    pub fn description(&self) -> &'static str {
        tr(self.description)
    }

    /// Whether its name, description or key has the text.
    pub fn matches(&self, filter: &str) -> bool {
        let f = filter.trim().to_lowercase();
        f.is_empty() || self.key.contains(&f) || self.title().to_lowercase().contains(&f) || self.description().to_lowercase().contains(&f)
    }
}

/// The entries by object class; their keys stay as they are.
pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "plc_io_table",
        name: tr_const!("PLC I/O table"),
        description: tr_const!("One text with a line for each I/O point of a card: address, function text and linked location in columns"),
        class: ObjectClass::Device,
        format: "join(\"\\n\", map(sort(device_functions[plc.address <> \"\"], plc.address),\n  style(plc.address, bold: true) & tab(3) & function.automatic_text & tab(3) & link(function.position, function)))",
    },
    Entry {
        key: "plc_io_list",
        name: tr_const!("PLC I/O list"),
        description: tr_const!("The address, the function text and the linked location of each I/O point of a card as texts of their own"),
        class: ObjectClass::Device,
        format: "each point in sort(device_functions[plc.address <> \"\"], plc.address)\naddress:      point.plc.address\ndescription:  point.function.automatic_text\nlocation:     link(point.function.position, point)",
    },
    Entry {
        key: "plc_channel_list",
        name: tr_const!("PLC channel list"),
        description: tr_const!("The channels of a module that has all of them on one symbol; a free channel keeps its row"),
        class: ObjectClass::Device,
        format: "each channel in channels\nname:     channel.name\naddress:  channel.address\nsymbol:   channel.symbol\ncomment:  channel.comment",
    },
    Entry {
        key: "device_function_list",
        name: tr_const!("Functions of a device"),
        description: tr_const!("Each function of a device, such as the contacts of a relay, with its connection points and linked location"),
        class: ObjectClass::Device,
        format: "each part in device_functions\npoints:    part.function.pins\nsymbol:    part.function.symbol\nlocation:  link(part.function.position, part)",
    },
    Entry {
        key: "wiring_list",
        name: tr_const!("Wiring of a device"),
        description: tr_const!("Each connection point of a device by its designation, with everything it is wired to"),
        class: ObjectClass::Device,
        format: "each point in connection_points[name <> \"\"]\neach end in point.target\nkey:       point.name\npoint:     point.name\ntarget:    link(end.device.tag, end)\nlocation:  link(end.function.position, end)",
    },
    Entry {
        key: "connected_devices",
        name: tr_const!("Connected devices"),
        description: tr_const!("The tags of the devices the signal of a function leads to, through terminals, plugs and interruption points"),
        class: ObjectClass::Function,
        format: "join(\", \", distinct(map(connection_points.signal_target, device.tag)))",
    },
    Entry {
        key: "connected_text",
        name: tr_const!("Text of the connected device"),
        description: tr_const!("The function text of the first device the signal of a function leads to, else its tag; also a format of the automatic function text"),
        class: ObjectClass::Function,
        format: "first(map(connection_points.signal_target, coalesce(function.function_text, device.shown_function_text, device.tag)))",
    },
];

pub fn entry(key: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.key == key)
}

/// What an entry gives at an object; nothing where it is empty or fails.
pub fn shown_at(prj: &Project, e: &Entry, obj: &Object) -> Option<String> {
    let c = block_format::evaluate_text(prj, obj, e.format).ok()?;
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
        key: key.clone(), name: e.title().into(), description: e.description().into(), class: e.class, group: Group::User, ty,
        format: FormatDef { text: e.format.into(), ..Default::default() }, ..Default::default()
    })?;
    Ok(key)
}
