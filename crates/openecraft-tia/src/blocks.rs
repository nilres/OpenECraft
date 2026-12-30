//! The blocks of a SimaticML file with their interface and networks.

use crate::{text, translated};
use openecraft_base::xml::Element;

#[derive(Debug)]
pub struct Member {
    /// `Pump.Run`; an array has the name of all its elements.
    pub path: String,
    /// That of an element of an array.
    pub data_type: String,
    pub section: String,
    pub top: bool,
    pub start: String,
}

#[derive(Debug)]
pub struct Network<'a> {
    pub language: String,
    pub title: String,
    pub comment: String,
    /// The LAD or FBD; `None` for another language.
    pub graph: Option<&'a Element>,
    pub empty: bool,
}

#[derive(Debug)]
pub struct Block<'a> {
    /// `FC`, `FB`, `OB`.
    pub kind: String,
    pub name: String,
    pub title: String,
    pub comment: String,
    pub members: Vec<Member>,
    pub networks: Vec<Network<'a>>,
}

impl Block<'_> {
    pub fn label(&self) -> String {
        format!("{} {}", self.kind, self.name)
    }
}

fn members(e: &Element, before: &str, section: &str, out: &mut Vec<Member>) {
    for m in e.children("Member") {
        let (Some(name), Some(data_type)) = (m.attr("Name"), m.attr("Datatype")) else { continue };
        // A function without a value has a `Ret_Val` of type Void.
        if data_type.trim_matches('"').eq_ignore_ascii_case("void") {
            continue;
        }
        let path = if before.is_empty() { name.to_owned() } else { format!("{before}.{name}") };
        let element = data_type.strip_prefix("Array[").and_then(|t| t.split_once("] of ")).map_or(data_type, |t| t.1);
        out.push(Member { path: path.clone(), data_type: element.into(), section: section.into(), top: before.is_empty() && element == data_type, start: text(Some(m), "StartValue").into() });
        members(m, &path, section, out);
        // The members of a type are in sections again.
        for s in m.children("Sections").flat_map(|s| s.children("Section")) {
            members(s, &path, section, out);
        }
    }
}

/// The blocks of the file.
pub fn read(root: &Element) -> Vec<Block<'_>> {
    let mut found = Vec::new();
    let mut open = vec![root];
    while let Some(e) = open.pop() {
        match e.name.strip_prefix("SW.Blocks.").filter(|k| *k != "CompileUnit") {
            Some(kind) => found.push(block(e, kind)),
            None => open.extend(e.children.iter().rev()),
        }
    }
    found
}

fn block<'a>(e: &'a Element, kind: &str) -> Block<'a> {
    let attributes = e.child("AttributeList");
    let mut all = Vec::new();
    for s in attributes.and_then(|a| a.child("Interface")).and_then(|i| i.child("Sections")).into_iter().flat_map(|s| s.children("Section")) {
        members(s, "", s.attr("Name").unwrap_or_default(), &mut all);
    }
    let networks = e.descendants("SW.Blocks.CompileUnit").into_iter().map(|unit| {
        let attributes = unit.child("AttributeList");
        let source = attributes.and_then(|a| a.child("NetworkSource"));
        let graph = source.and_then(|s| s.child("FlgNet"));
        let parts = graph.and_then(|g| g.child("Parts"));
        Network {
            language: text(attributes, "ProgrammingLanguage").into(),
            title: translated(unit, "Title").into(),
            comment: translated(unit, "Comment").into(),
            graph,
            empty: if graph.is_some() { !parts.is_some_and(|p| p.children.iter().any(|c| c.name != "Access")) } else { source.is_none_or(|s| s.children.is_empty()) },
        }
    }).collect();
    Block { kind: kind.into(), name: text(attributes, "Name").into(), title: translated(e, "Title").into(), comment: translated(e, "Comment").into(), members: all, networks }
}
