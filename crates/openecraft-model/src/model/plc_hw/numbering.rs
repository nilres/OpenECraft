//! Schemes that number the terminals, pins and devices at PLC points with the data of the point (roadmap F10.11).
//! Here are the data and the format; what a scheme numbers is `openecraft_design::plc_numbering`.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde::{Deserialize, Serialize};

/// The library kind.
pub const KIND: &str = "plc_numbering_scheme";

/// The property set at a function whose designation came from a PLC point.
pub const NUMBERED: &str = "function.plc_numbered";

/// Whether the designation of the function came from a PLC point.
pub fn is_numbered(prj: &crate::model::Project, s: &crate::model::SymbolInst) -> bool {
    s.own(prj, NUMBERED).is_some_and(|v| v.trim() == "true")
}

/// What a numbering with PLC data changes and how.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointNumbering {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    /// At most one of each kind; a kind without one keeps its designations.
    pub groups: Vec<Group>,
    /// What a net goes on behind, for the extent [`Extent::Net`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub beyond: Vec<Beyond>,
}

/// The designations of one kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub of: Numbered,
    pub extent: Extent,
    /// Text with placeholders ([`FIELDS`]); a part in square brackets is left out while a placeholder in it is empty.
    pub format: String,
}

macro_rules! keyed {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident => $key:literal, $title:expr;)* }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vm])* $v),* }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),*];
            pub const KEYS: &'static [&'static str] = &[$($key),*];

            pub fn key(self) -> &'static str {
                match self { $($name::$v => $key),* }
            }

            pub fn title(self) -> &'static str {
                match self { $($name::$v => tr($title)),* }
            }

            pub fn parse(key: &str) -> Option<$name> {
                Self::ALL.iter().copied().find(|v| v.key() == key.trim())
            }
        }
    };
}

keyed! {
    /// What a [`Group`] numbers.
    Numbered {
        #[default]
        Terminals => "terminals", tr_const!("Terminals");
        Pins => "pins", tr_const!("Pins");
        Devices => "devices", tr_const!("Devices");
    }
}

keyed! {
    /// How far from the PLC point a [`Group`] numbers.
    Extent {
        /// What the first connection of the point leads to.
        #[default]
        FirstTarget => "first_target", tr_const!("First target");
        /// All ends of the connections joined at the point.
        Net => "net", tr_const!("Net");
        /// The way to the nearest sensor of an input or actuator of an output.
        FirstSensor => "first_sensor", tr_const!("Up to the first sensor or actuator");
        /// Every way to a sensor or actuator.
        EachSensor => "each_sensor", tr_const!("Up to every sensor or actuator");
    }
}

keyed! {
    /// Functions a net can go on behind.
    Beyond {
        #[default]
        Terminals => "terminals", tr_const!("Terminals");
        Pins => "pins", tr_const!("Pins");
        /// Contacts and poles of devices.
        Contacts => "contacts", tr_const!("Contacts and poles");
    }
}

/// The placeholders of a format with their meaning; the last four only for devices.
pub const FIELDS: [(&str, &str); 20] = [
    ("address", tr_const!("Address of the PLC point")),
    ("bit", tr_const!("Last counter of the address")),
    ("byte", tr_const!("Second last counter of the address")),
    ("slot", tr_const!("Third last counter of the address")),
    ("participant", tr_const!("Fourth last counter of the address")),
    ("line", tr_const!("Fifth last counter of the address")),
    ("identifier", tr_const!("Text before the first counter of the address")),
    ("symbolic", tr_const!("Symbolic address")),
    ("card", tr_const!("Name of the PLC card")),
    ("channel", tr_const!("Channel designation")),
    ("point", tr_const!("Designation of the PLC connection point")),
    ("signal", tr_const!("Signal type")),
    ("text", tr_const!("Function text")),
    ("plc_page", tr_const!("Page of the PLC point")),
    ("plc_column", tr_const!("Column of the PLC point")),
    ("plc_row", tr_const!("Row of the PLC point")),
    ("letter", tr_const!("Identifying letters of the device")),
    ("page", tr_const!("Page of the device")),
    ("column", tr_const!("Column of the device")),
    ("row", tr_const!("Row of the device")),
];

/// The fields from here on are those of the device itself.
const OF_DEVICE: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Element {
    Text(String),
    /// The field with the fewest characters, filled with zeros in front.
    Field(&'static str, usize),
    Optional(Vec<Element>),
}

/// A format read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format(Vec<Element>);

impl Format {
    /// Reads the format of a group of kind `of`: known placeholders, at least one with data of the PLC point.
    pub fn parse(text: &str, of: Numbered) -> Result<Format, String> {
        let mut out = Vec::new();
        let mut optional: Option<Vec<Element>> = None;
        let mut rest = text.trim();
        let mut of_point = false;
        while let Some(c) = rest.chars().next() {
            match c {
                '{' => {
                    let end = rest.find('}').ok_or_else(|| tr_fmt!("The format {} has a bracket that is not closed", text))?;
                    let inner = &rest[1..end];
                    let (name, digits) = inner.split_once(':').unwrap_or((inner, "0"));
                    let i = FIELDS.iter().position(|f| f.0 == name.trim()).ok_or_else(|| tr_fmt!("Unknown placeholder {} in the format", format!("{{{inner}}}")))?;
                    if i >= OF_DEVICE && of != Numbered::Devices {
                        return Err(tr_fmt!("The placeholder {} is only for devices", format!("{{{inner}}}")));
                    }
                    let digits: usize = digits.trim().parse().ok().filter(|d| *d <= 20).ok_or_else(|| tr_fmt!("Unknown placeholder {} in the format", format!("{{{inner}}}")))?;
                    of_point |= i < OF_DEVICE;
                    optional.as_mut().unwrap_or(&mut out).push(Element::Field(FIELDS[i].0, digits));
                    rest = &rest[end + 1..];
                    continue;
                }
                '[' if optional.is_none() => optional = Some(Vec::new()),
                ']' if optional.is_some() => out.push(Element::Optional(optional.take().unwrap_or_default())),
                '[' | ']' | '}' => return Err(tr_fmt!("The format {} has a bracket that is not closed", text)),
                c => {
                    let list = optional.as_mut().unwrap_or(&mut out);
                    match list.last_mut() {
                        Some(Element::Text(t)) => t.push(c),
                        _ => list.push(Element::Text(c.to_string())),
                    }
                }
            }
            rest = &rest[c.len_utf8()..];
        }
        if optional.is_some() {
            return Err(tr_fmt!("The format {} has a bracket that is not closed", text));
        }
        if !of_point {
            return Err(tr_fmt!("The format {} has no data of the PLC point", text));
        }
        Ok(Format(out))
    }

    /// The text with the values `value` gives the fields.
    pub fn fill(&self, value: &dyn Fn(&str) -> String) -> String {
        fn one(list: &[Element], value: &dyn Fn(&str) -> String) -> (String, bool) {
            let (mut text, mut all) = (String::new(), true);
            for e in list {
                match e {
                    Element::Text(t) => text.push_str(t),
                    Element::Field(name, digits) => {
                        let v = value(name);
                        all &= !v.is_empty();
                        if !v.is_empty() {
                            text.push_str(&"0".repeat(digits.saturating_sub(v.chars().count())));
                        }
                        text.push_str(&v);
                    }
                    Element::Optional(inner) => {
                        if let (t, true) = one(inner, value) {
                            text.push_str(&t);
                        }
                    }
                }
            }
            (text, all)
        }
        one(&self.0, value).0.trim().to_string()
    }
}

/// The counters of an address from the last to the first, and the text before the first of them: `%IX12.5` gives
/// 5, 12 and `%IX`.
pub fn components(address: &str) -> (Vec<&str>, &str) {
    let mut counters = Vec::new();
    let mut end = address.len();
    while let Some(last) = address[..end].rfind(|c: char| c.is_ascii_digit()) {
        let start = address[..last].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + address[i..].chars().next().map_or(1, char::len_utf8));
        counters.push(&address[start..=last]);
        end = start;
    }
    (counters, address[..end].trim())
}

impl PointNumbering {
    pub fn group(&self, of: Numbered) -> Option<&Group> {
        self.groups.iter().find(|g| g.of == of)
    }

    /// What keeps the scheme from numbering.
    pub fn problem(&self) -> Option<String> {
        if self.groups.is_empty() {
            return Some(tr_fmt!("The numbering scheme {} has no format", self.name));
        }
        self.groups.iter().find_map(|g| Format::parse(&g.format, g.of).err())
    }
}

#[cfg(test)]
mod tests;
