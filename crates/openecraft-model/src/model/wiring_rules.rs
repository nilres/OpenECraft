//! The rules that say how the software wires the nets whose targets are not drawn (roadmap F06.13, decision D-H8). Part of
//! the wire settings, so that they go along with them to other projects and into settings schemes.

use super::potentials::PotentialKind;
use serde::{Deserialize, Serialize};

/// A rule: the nets it is for ([`WiringRule::is_for`]) are wired as it says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WiringRule {
    /// For nets of this type of potential only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<PotentialKind>,
    /// For nets of these potentials only: names separated by commas, `*` stands for any characters, `?` for one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub potential: String,
    pub shape: Shape,
    /// The device whose connection point comes first, tags as in [`WiringRule::potential`], with or without the structure;
    /// empty: the software chooses.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub first: String,
    /// The devices of an enclosure one after the other, so that as few wires as can be leave it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_enclosure: bool,
}

/// How a rule joins the connection points of a net.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// One after the other, with the shortest wires: at most two at a connection point.
    #[default]
    Chain,
    /// All from the first.
    Star,
    /// In the order of the drawing, which the software leaves alone.
    Drawn,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Chain, Shape::Star, Shape::Drawn];

    pub fn key(self) -> &'static str {
        match self {
            Shape::Chain => "chain",
            Shape::Star => "star",
            Shape::Drawn => "drawn",
        }
    }

    pub fn from_key(key: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.key() == key.trim().to_ascii_lowercase())
    }
}

impl WiringRule {
    /// Whether the rule is for a net of the potential `name` and its type.
    pub fn is_for(&self, name: &str, kind: PotentialKind) -> bool {
        self.kind.is_none_or(|k| k == kind) && (self.potential.trim().is_empty() || names(&self.potential, name))
    }

    /// Whether the device `tag` is one the rule puts first: by its complete tag or by the part after its structure, so
    /// that `-X1` is also `=A1+C1-X1`.
    pub fn puts_first(&self, tag: &str) -> bool {
        names(&self.first, tag) || tag.find('-').is_some_and(|i| names(&self.first, &tag[i..]))
    }
}

/// Whether one of the names in `list`, separated by commas, is `name` ([`openecraft_parts::wildcard`]).
fn names(list: &str, name: &str) -> bool {
    list.split(',').map(str::trim).filter(|p| !p.is_empty()).any(|p| openecraft_parts::wildcard(p, name))
}

/// The rules of a project in their order: the first that is for a net counts; none: the shortest chain.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WiringRules(pub Vec<WiringRule>);

impl WiringRules {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of(&self, name: &str, kind: PotentialKind) -> Option<&WiringRule> {
        self.0.iter().find(|r| r.is_for(name, kind))
    }
}

#[cfg(test)]
mod tests;
