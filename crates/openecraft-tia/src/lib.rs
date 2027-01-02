//! Import of TIA Portal exports: tables of PLC tags (`.xlsx`, SimaticML) and blocks in LAD and FBD (SimaticML), one file
//! or a ZIP file of several.
//!
//! They have no devices and no nets. The tags become declarations and the networks statements of the PLC program that
//! the simulation of the project runs; sheets list both.

mod blocks;
mod network;
pub mod source;
mod tags;
mod variables;

use openecraft_base::xml::Element;

/// The text of the child `name` of `e`.
fn text<'a>(e: Option<&'a Element>, name: &str) -> &'a str {
    e.and_then(|e| e.child(name)).map_or("", |c| c.text.trim())
}

/// A text in several languages: the German one, else the first.
fn translated<'a>(owner: &'a Element, kind: &str) -> &'a str {
    let all = owner.child("ObjectList").into_iter().flat_map(|l| l.children("MultilingualText")).filter(|t| t.attr("CompositionName") == Some(kind));
    let texts: Vec<(&str, &str)> = all.flat_map(|t| t.descendants("MultilingualTextItem")).map(|i| {
        let a = i.child("AttributeList");
        (text(a, "Culture"), text(a, "Text"))
    }).filter(|t| !t.1.is_empty()).collect();
    texts.iter().find(|t| t.0.starts_with("de")).or(texts.first()).map_or("", |t| t.1)
}
