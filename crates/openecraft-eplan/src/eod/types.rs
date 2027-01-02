//! The kinds of the properties: the files do not state them.

use super::stream::Kind;
use std::collections::HashMap;

/// The kinds of properties by their number.
pub type Kinds = HashMap<u16, Kind>;

/// Kinds that hold for one class of a table.
#[derive(Clone, Debug, Default)]
pub struct Class {
    /// Kinds that are certain in this class.
    pub known: Kinds,
    /// Kinds tried when the usual ones do not fit.
    pub kinds: Kinds,
    /// Only these hold and none is guessed: with the usual ones the records are read, but wrongly.
    pub strict: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Types {
    /// The kind a property has in most records.
    pub usual: Kinds,
    /// Kinds checked in the bytes of the files.
    pub certain: Kinds,
    /// By the lower-case name of the table and the class.
    classes: HashMap<(String, u16), Class>,
}

impl Types {
    pub fn bundled() -> Types {
        let mut types = Types::default();
        for line in include_str!("types.tsv").lines().filter(|l| !l.starts_with('#')) {
            let cells: Vec<&str> = line.split('\t').collect();
            let property = |id: &str| u16::from_str_radix(id, 16).ok();
            match cells[..] {
                ["usual", id, kind] => types.usual.extend(property(id).zip(Kind::named(kind))),
                ["certain", id, kind] => types.certain.extend(property(id).zip(Kind::named(kind))),
                ["class", table, class, id, kind] => {
                    let class = types.classes.entry((table.to_string(), class.parse().unwrap_or_default())).or_default();
                    class.kinds.extend(property(id).zip(Kind::named(kind)));
                }
                ["known", table, class, id, kind] => {
                    let class = types.classes.entry((table.to_string(), class.parse().unwrap_or_default())).or_default();
                    class.known.extend(property(id).zip(Kind::named(kind)));
                }
                ["strict", table, class] => types.classes.entry((table.to_string(), class.parse().unwrap_or_default())).or_default().strict = true,
                _ => {}
            }
        }
        types
    }

    pub fn class(&self, table: &str, class: u16) -> Option<&Class> {
        self.classes.get(&(table.to_string(), class))
    }
}
