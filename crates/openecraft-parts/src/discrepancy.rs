//! Conflicting claims of several sources about a field of a part. The part keeps the
//! canonical value in its own field; [`Discrepancy`] records what each source said and
//! why that value was kept, so a catalog can report the contradiction without changing
//! the fields existing consumers already read.

use crate::{is_http_url, Part, MAX_LINK_LEN};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// Most discrepancies of a part, and most sources of one discrepancy.
pub const MAX_DISCREPANCIES: usize = 64;
pub const MAX_SOURCES: usize = 64;

/// One field whose sources disagree, with the reason the part keeps its value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discrepancy {
    /// The field, as its JSON key (`description`, `tech_data`, `mounting_data.hole_thread`).
    pub field: String,
    /// Why the part keeps the value it has.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// What each source says.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<PartSource>,
}

/// What one source says about a field of a part.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartSource {
    /// The value this source gives, as text.
    pub value: String,
    /// Where it was read ("Leviton product page, specs").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Address of the source (http, https).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Archived copy of [`Self::url`] (http, https).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_url: Option<String>,
    /// Day the source was read (`YYYY-MM-DD`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub retrieved: String,
}

impl PartSource {
    /// The archived copy, if one is given and not empty.
    pub fn archive(&self) -> Option<&str> {
        self.archive_url.as_deref().map(str::trim).filter(|u| !u.is_empty())
    }
}

/// JSON keys of a part, including those [`Part::default`] leaves out of its serialization.
pub fn part_json_keys() -> &'static BTreeSet<String> {
    static KEYS: OnceLock<BTreeSet<String>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let part = Part {
            links: vec![crate::PartLink::default()],
            mounting_data: crate::MountingData { hole_thread: "M".into(), ..Default::default() },
            symbol: "s".into(),
            plan_symbol: "s".into(),
            source_data: Some(crate::Shared::new(serde_json::json!({}))),
            eplan_macro: "m".into(),
            eplan_variants: vec![crate::Shared::new(serde_json::json!({}))],
            picture: "p".into(),
            required_accessories: vec!["a".into()],
            accessory: true,
            accessory_mount: crate::AccessoryMount::Left,
            fits: vec!["f".into()],
            components: vec![crate::Component::default()],
            model_2d: Some(crate::Shared::new(crate::Model2d::default())),
            model_3d: Some(crate::Shared::new(crate::Mesh3d::default())),
            photometry: Some(crate::Shared::new(crate::photometry::Photometry::default())),
            connection_points: vec![crate::ConnectionPoint::default()],
            catalog: "c".into(),
            lifecycle: crate::portal::Lifecycle::Discontinued,
            successor: "s".into(),
            variant_of: "v".into(),
            variant: "1".into(),
            attachments: vec![crate::portal::Attachment::default()],
            revision: 1,
            modified: 1,
            portal_id: "p".into(),
            licence: "l".into(),
            discrepancies: vec![Discrepancy { field: "description".into(), reason: "r".into(), sources: vec![PartSource { value: "v".into(), ..Default::default() }] }],
            ..Part::default()
        };
        match serde_json::to_value(part) {
            Ok(serde_json::Value::Object(map)) => map.keys().cloned().collect(),
            _ => BTreeSet::new(),
        }
    })
}

/// Whether `field` names a JSON key of [`Part`], possibly with a nested path.
pub fn is_part_field(field: &str) -> bool {
    let key = field.trim().split('.').next().unwrap_or_default();
    !key.is_empty() && part_json_keys().contains(key)
}

/// Whether `text` is a calendar day `YYYY-MM-DD`.
pub fn is_ymd(text: &str) -> bool {
    let text = text.trim();
    text.len() == 10 && crate::unix_from_date(text).is_some_and(|t| crate::date_from_unix(t) == text)
}

/// Whether a non-empty address is an http or https URL of at most [`MAX_LINK_LEN`].
pub fn is_source_url(url: &str) -> bool {
    let url = url.trim();
    url.is_empty() || (is_http_url(url) && url.chars().count() <= MAX_LINK_LEN)
}

#[cfg(test)]
mod tests;
