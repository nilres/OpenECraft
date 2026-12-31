//! Which structure aspects name the devices of a kind (roadmap F03.1): each identifies them, only
//! describes them or is not available for them. A stored tag holds the aspects that identify its device,
//! so everything that joins by the tag needs no scheme; a describing aspect is that of the place of the device
//! ([`crate::device_kinds`]).

use super::{Aspect, Dt, Structures};
use openecraft_i18n::{tr, tr_const};
use serde::{Deserialize, Serialize};

/// The kinds of device with a scheme of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    General,
    TerminalStrip,
    Cable,
    DeviceBox,
}

impl DeviceKind {
    pub const ALL: [DeviceKind; 4] = [DeviceKind::General, DeviceKind::TerminalStrip, DeviceKind::Cable, DeviceKind::DeviceBox];

    pub fn key(self) -> &'static str {
        match self {
            DeviceKind::General => "general",
            DeviceKind::TerminalStrip => "terminal_strip",
            DeviceKind::Cable => "cable",
            DeviceKind::DeviceBox => "device_box",
        }
    }

    pub fn from_key(s: &str) -> Option<DeviceKind> {
        DeviceKind::ALL.into_iter().find(|k| k.key() == s.trim())
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            DeviceKind::General => tr_const!("General devices"),
            DeviceKind::TerminalStrip => tr_const!("Terminal strips"),
            DeviceKind::Cable => tr_const!("Cables"),
            DeviceKind::DeviceBox => tr_const!("Device boxes"),
        })
    }
}

/// What an aspect does for the devices of a kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Naming {
    /// Part of the tag.
    #[default]
    Identifying,
    /// Not part of the tag: the device has that of its place.
    Describing,
    /// The device has none.
    Unavailable,
}

impl Naming {
    pub const ALL: [Naming; 3] = [Naming::Identifying, Naming::Describing, Naming::Unavailable];

    pub fn title(self) -> &'static str {
        tr(match self {
            Naming::Identifying => tr_const!("Identifying"),
            Naming::Describing => tr_const!("Describing"),
            Naming::Unavailable => tr_const!("Not available"),
        })
    }
}

/// The aspects that do not identify the devices of a kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceScheme {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub describing: Vec<Aspect>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<Aspect>,
}

impl DeviceScheme {
    pub fn is_default(&self) -> bool {
        self.describing.is_empty() && self.unavailable.is_empty()
    }

    pub fn naming(&self, a: Aspect) -> Naming {
        if self.unavailable.contains(&a) {
            Naming::Unavailable
        } else if self.describing.contains(&a) {
            Naming::Describing
        } else {
            Naming::Identifying
        }
    }

    pub fn set(&mut self, a: Aspect, naming: Naming) {
        for (list, of) in [(&mut self.describing, Naming::Describing), (&mut self.unavailable, Naming::Unavailable)] {
            list.retain(|x| *x != a);
            if naming == of {
                list.push(a);
                list.sort();
            }
        }
    }

    /// `dt` with only the aspects that identify.
    pub fn identifying(&self, mut dt: Dt) -> Dt {
        for a in self.describing.iter().chain(&self.unavailable) {
            dt.get_mut(*a).clear();
        }
        dt
    }
}

impl Structures {
    pub fn naming(&self, kind: DeviceKind, a: Aspect) -> Naming {
        self.device_schemes.get(&kind).map_or(Naming::Identifying, |s| s.naming(a))
    }

    /// `dt` with only the aspects that identify devices of the kind.
    pub fn identifying(&self, kind: DeviceKind, dt: Dt) -> Dt {
        match self.device_schemes.get(&kind) {
            Some(s) => s.identifying(dt),
            None => dt,
        }
    }

    /// The tag with only the aspects that identify devices of the kind.
    pub fn identity(&self, kind: DeviceKind, tag: &str) -> String {
        let dt = Dt::parse(tag);
        let named = self.identifying(kind, dt.clone());
        if named == dt { tag.to_string() } else { named.tag() }
    }

    /// The aspects of the tag that do not identify devices of the kind.
    pub fn foreign_aspects(&self, kind: DeviceKind, tag: &str) -> Vec<Aspect> {
        let dt = Dt::parse(tag);
        Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty() && self.naming(kind, *a) != Naming::Identifying).collect()
    }
}

#[cfg(test)]
mod tests;
