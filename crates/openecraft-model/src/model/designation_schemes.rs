//! The numbering schemes of wires and devices with the filters of a run (roadmap F25.3): a library kind whose items
//! the project keeps by a name. A project numbers by its own copy of a scheme ([`Project::wire_numbering`],
//! [`Project::device_tags`]), so a scheme changed later changes nothing until it is taken again. Which connections a
//! filter keeps is `crate::wirenum` of `openecraft-design`.

use super::allocation::DeviceTags;
use super::potentials::PotentialKind;
use super::{Project, WireNumbering};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde::{Deserialize, Serialize};

/// The library kind.
pub const KIND: &str = "designation_scheme";

/// A numbering scheme kept by its name; what it does not hold is none of its business.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignationScheme {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// How the wires are numbered: filter, what gets a number, the numbers and whether the pages show them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wires: Option<WireNumbering>,
    /// How new devices get their tags, with a format per identifying letter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devices: Option<DeviceTags>,
    /// The connections a run by the name of the scheme covers; none: those of `wires`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<ConnectionFilter>,
}

/// Which connections get a number. An empty list leaves nothing out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionFilter {
    /// Not the connections of potentials of these kinds (e.g. PE).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skip_kinds: Vec<PotentialKind>,
    /// Only those of these trades.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trades: Vec<Trade>,
    /// Only those at a function with one of these function definitions, by their keys.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<String>,
    /// Only those carried by these conductors; hoses and pipes have none and stay.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conductors: Vec<ConductorType>,
}

/// The trade of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trade {
    Electrical,
    /// Hoses and pipes.
    Fluid,
    /// Connections at a function of process engineering.
    Process,
}

impl Trade {
    pub const ALL: [Trade; 3] = [Trade::Electrical, Trade::Fluid, Trade::Process];

    pub const fn key(self) -> &'static str {
        match self {
            Trade::Electrical => "electrical",
            Trade::Fluid => "fluid",
            Trade::Process => "process",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Trade::Electrical => tr_const!("Electrical engineering"),
            Trade::Fluid => tr_const!("Fluid power"),
            Trade::Process => tr_const!("Process engineering"),
        })
    }
}

/// What carries a connection; of a connection with several the last one of this list counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConductorType {
    Wire,
    /// A core of a cable.
    Cable,
    /// A wire or a cable core of a harness.
    Bundle,
}

impl ConductorType {
    pub const ALL: [ConductorType; 3] = [ConductorType::Wire, ConductorType::Cable, ConductorType::Bundle];

    pub const fn key(self) -> &'static str {
        match self {
            ConductorType::Wire => "wire",
            ConductorType::Cable => "cable",
            ConductorType::Bundle => "bundle",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            ConductorType::Wire => tr_const!("Single wires"),
            ConductorType::Cable => tr_const!("Cable cores"),
            ConductorType::Bundle => tr_const!("Wires of harnesses"),
        })
    }
}

impl DesignationScheme {
    /// The filter of a run by its name.
    pub fn run_filter(&self) -> Option<&ConnectionFilter> {
        self.filter.as_ref().or(self.wires.as_ref().map(|w| &w.filter))
    }

    /// Whether the project numbers by what the scheme holds.
    pub fn in_use(&self, prj: &Project) -> bool {
        let held = self.wires.is_some() || self.devices.is_some();
        held && self.wires.as_ref().is_none_or(|w| *w == prj.wire_numbering) && self.devices.as_ref().is_none_or(|d| *d == prj.device_tags)
    }

    /// Why the project cannot keep or use it.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(tr("The numbering scheme needs a name").into());
        }
        if let Some(w) = &self.wires {
            if w.step == 0 {
                return Err(tr("The step must be 1 or more").into());
            }
            if w.digits > 9 {
                return Err(tr("The counter has at most 9 digits").into());
            }
        }
        self.devices.as_ref().map_or(Ok(()), DeviceTags::check)
    }
}

/// Adds the scheme to the project's own or replaces the one of its name.
pub fn set(prj: &mut Project, scheme: DesignationScheme) -> Result<(), String> {
    scheme.check()?;
    prj.refuse_shadowed(KIND, &scheme.name)?;
    match prj.designation_schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(own) => *own = scheme,
        None => prj.designation_schemes.push(scheme),
    }
    Ok(())
}

/// Removes the project's own scheme `name`.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.designation_schemes.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("The project has no numbering scheme {}", name))?;
    prj.designation_schemes.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}

/// The schemes of the project and its standards, by name.
pub fn all(prj: &Project) -> Vec<&DesignationScheme> {
    let mut all = prj.resolved_items(KIND, |s| s.designation_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// The project numbers by a copy of what the scheme holds. Nothing is renumbered.
pub fn take(prj: &mut Project, scheme: &DesignationScheme) -> Result<(), String> {
    scheme.check()?;
    if scheme.wires.is_none() && scheme.devices.is_none() {
        return Err(tr_fmt!("The scheme {} holds no settings of wires or devices, only a filter", scheme.name));
    }
    if let Some(w) = &scheme.wires {
        prj.wire_numbering = w.clone();
    }
    if let Some(d) = &scheme.devices {
        prj.device_tags = d.clone();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
