//! The document of a compressed project (`.qetz`). Its parts are files of their own, and from format 4 on the data of
//! the folios, conductors and elements are in a database. Both go back to where the uncompressed file has them.

use openecraft_i18n::{tr, tr_fmt};
use base64::Engine;
use openecraft_core::xml::{parse, Element};
use openecraft_core::zip::read_zip;
use openecraft_import::sqlite::{Database, Value};
use serde_json::Value as Json;
use std::collections::{BTreeMap, HashMap};

/// A part may hold others.
const LEVELS: usize = 4;
/// Bytes of all parts put in, each as often as it is named: a few files that name each other often would fill the memory.
const MAX_PARTS: usize = 64 << 20;

type Row = HashMap<String, String>;

/// As XML has it, a line ends with a line feed only.
pub(crate) fn xml(bytes: &[u8]) -> Result<Element, String> {
    parse(&String::from_utf8_lossy(bytes).replace("\r\n", "\n"))
}

pub(crate) fn document(bytes: &[u8]) -> Result<Element, String> {
    if !bytes.starts_with(b"PK") {
        return xml(bytes);
    }
    let files: HashMap<String, Vec<u8>> = read_zip(bytes)?.into_iter().collect();
    let project = files.get("project.xml").ok_or(tr("the archive holds no project.xml"))?;
    let mut root = xml(project)?;
    let mut left = MAX_PARTS;
    for _ in 0..LEVELS {
        if !put_parts(&mut root, &files, &mut left)? {
            break;
        }
    }
    put_images(&mut root, &files);
    if let Some(file) = files.get("project.sqlite") {
        Tables::read(file)?.put(&mut root);
    }
    Ok(root)
}

/// Puts the files in the place of what stands for them, up to `left` bytes; whether there was any.
fn put_parts(node: &mut Element, files: &HashMap<String, Vec<u8>>, left: &mut usize) -> Result<bool, String> {
    let mut found = false;
    for child in &mut node.children {
        if child.name == "qetz-part" {
            let name = child.attr("file").unwrap_or_default();
            let part = files.get(name).ok_or_else(|| tr_fmt!("the archive lacks {}", name))?;
            *left = left.checked_sub(part.len()).ok_or_else(|| tr_fmt!("the parts of the project take more than {} MB", MAX_PARTS >> 20))?;
            *child = xml(part)?;
            found = true;
        } else {
            found |= put_parts(child, files, left)?;
        }
    }
    Ok(found)
}

fn put_images(node: &mut Element, files: &HashMap<String, Vec<u8>>) {
    for child in &mut node.children {
        if let Some(data) = child.attr("qetz-file").filter(|_| child.name == "image").and_then(|name| files.get(name)) {
            child.text = base64::engine::general_purpose::STANDARD.encode(data);
        }
        put_images(child, files);
    }
}

/// Adds an attribute the element does not have.
fn set(node: &mut Element, key: &str, value: Option<&String>) {
    if let (Some(value), None) = (value, node.attr(key)) {
        node.attrs.push((key.into(), value.clone()));
    }
}

fn element(name: &str, attrs: &[(&str, &str)], text: &str) -> Element {
    Element { name: name.into(), attrs: attrs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), text: text.into(), ..Default::default() }
}

fn get<'r>(row: &'r Row, key: &str) -> &'r str {
    row.get(key).map_or("", |v| v)
}

fn number(row: &Row, key: &str) -> i64 {
    get(row, key).parse().unwrap_or(0)
}

/// The rows of the database by the object they belong to. A row names it by its uuid, in format 2 by a key.
#[derive(Default)]
struct Tables {
    folios: HashMap<String, Row>,
    conductors: HashMap<String, Row>,
    elements: HashMap<String, Row>,
    infos: HashMap<String, Vec<Row>>,
    links: HashMap<String, Vec<Row>>,
    shown: HashMap<String, String>,
    properties: Option<Vec<Row>>,
    strips: Option<Vec<Element>>,
}

fn rows(db: &Database, table: &str) -> Result<Option<Vec<Row>>, String> {
    let Some(t) = db.table(table)? else { return Ok(None) };
    let text = |v: Value| match v {
        Value::Null => None,
        Value::Integer(i) => Some(i.to_string()),
        Value::Real(r) => Some(r.to_string()),
        Value::Text(b) | Value::Blob(b) => Some(String::from_utf8_lossy(&b).into_owned()),
    };
    Ok(Some(t.rows.into_iter().map(|r| t.columns.iter().cloned().zip(r).filter_map(|(k, v)| Some((k, text(v)?))).collect()).collect()))
}

fn by(rows: Vec<Row>, keys: [&str; 2]) -> HashMap<String, Row> {
    let mut out = HashMap::new();
    for row in rows {
        for key in keys {
            if let Some(id) = row.get(key).filter(|id| !id.is_empty()) {
                out.insert(id.clone(), row.clone());
            }
        }
    }
    out
}

/// The rows of each element in their order.
fn lists(rows: Vec<Row>) -> HashMap<String, Vec<Row>> {
    let mut out: HashMap<String, Vec<Row>> = HashMap::new();
    for row in rows {
        let of = ["element_uuid", "element_key"].into_iter().map(|k| get(&row, k)).find(|v| !v.is_empty()).unwrap_or_default().to_owned();
        out.entry(of).or_default().push(row);
    }
    out.values_mut().for_each(|rows| rows.sort_by_key(|r| number(r, "ord")));
    out
}

impl Tables {
    fn read(file: &[u8]) -> Result<Tables, String> {
        let db = Database::open(file, None)?;
        let all = |table: &str| Ok::<_, String>(rows(&db, table)?.unwrap_or_default());
        let mut out = Tables {
            folios: by(all("folio")?, ["uuid", "id"]),
            conductors: by(all("conductor")?, ["uuid", "key"]),
            elements: by(all("element")?, ["key", "uuid"]),
            infos: lists(all("element_info")?),
            links: lists(all("link")?),
            properties: rows(&db, "project_property")?,
            ..Default::default()
        };
        if let Some(properties) = &mut out.properties {
            properties.sort_by_key(|r| number(r, "ord"));
        }
        for row in all("element_value")?.iter().filter(|r| get(r, "section") == "element" && get(r, "name") == "pairOf") {
            out.shown.insert(get(row, "element_uuid").into(), get(row, "value").into());
        }
        if let Some(mut strips) = rows(&db, "terminal_strip")? {
            strips.sort_by_key(|r| number(r, "ord"));
            let mut terminals = all("strip_terminal")?;
            terminals.sort_by_key(|r| (number(r, "pos"), number(r, "level")));
            let mut bridges = all("strip_bridge")?;
            bridges.sort_by_key(|r| number(r, "ord"));
            let mut ends = all("strip_bridge_terminal")?;
            ends.sort_by_key(|r| number(r, "ord"));
            out.strips = Some(strips.iter().map(|s| strip(s, &terminals, &bridges, &ends)).collect());
        }
        Ok(out)
    }

    fn put(&self, node: &mut Element) {
        let id = |node: &Element, names: [&str; 2]| names.map(|n| node.attr(n).unwrap_or_default().to_owned());
        match node.name.as_str() {
            "diagram" => {
                if let Some(row) = id(node, ["uuid", "qetz-folio"]).iter().find_map(|k| self.folios.get(k)) {
                    for k in ["title", "author", "date", "folio", "indexrev", "filename", "locmach", "plant", "auto_page_num"] {
                        set(node, k, row.get(k));
                    }
                }
            }
            "conductor" => {
                if let Some(row) = id(node, ["uuid", "qetz-key"]).iter().find_map(|k| self.conductors.get(k)) {
                    for (k, v) in row.iter().collect::<BTreeMap<_, _>>() {
                        if !matches!(k.as_str(), "key" | "folio_id") {
                            set(node, k, Some(v));
                        }
                    }
                }
            }
            "element" => {
                if let Some(row) = node.attr("qetz-key").and_then(|k| self.elements.get(k)).cloned() {
                    for k in ["uuid", "type", "prefix", "freezeLabel"] {
                        set(node, k, row.get(k));
                    }
                }
                let shown = node.attr("uuid").and_then(|k| self.shown.get(k)).cloned();
                set(node, "pairOf", shown.as_ref());
            }
            _ => {}
        }
        let own = id(node, ["uuid", "qetz-key"]);
        for child in &mut node.children {
            if child.name == "qetz-db" {
                if let Some(block) = self.block(child.attr("block").unwrap_or_default(), &own) {
                    *child = block;
                }
            } else {
                self.put(child);
            }
        }
    }

    fn block(&self, name: &str, of: &[String; 2]) -> Option<Element> {
        let list = |from: &HashMap<String, Vec<Row>>| of.iter().filter(|k| !k.is_empty()).find_map(|k| from.get(k)).cloned().unwrap_or_default();
        let mut out = element(name, &[], "");
        out.children = match name {
            "elementInformations" => list(&self.infos).iter().map(|r| element("elementInformation", &[("name", get(r, "name"))], get(r, "value"))).collect(),
            "links_uuids" => list(&self.links).iter().map(|r| {
                let mut link = element("link_uuid", &[("uuid", get(r, "linked_uuid"))], "");
                // The group of contacts or the channel of the master.
                if let Ok(Json::Object(more)) = serde_json::from_str(get(r, "attrs")) {
                    link.attrs.extend(more.into_iter().map(|(k, v)| (k, v.as_str().map_or_else(|| v.to_string(), str::to_owned))));
                }
                link
            }).collect(),
            "properties" => self.properties.as_ref()?.iter().map(|r| element("property", &[("name", get(r, "name"))], get(r, "value"))).collect(),
            "terminal_strips" => self.strips.clone()?,
            _ => return None,
        };
        Some(out)
    }
}

fn strip(row: &Row, terminals: &[Row], bridges: &[Row], ends: &[Row]) -> Element {
    let uuid = get(row, "uuid");
    let end = |t: &Row| element("real_terminal", &[("element_uuid", get(t, "element_uuid"))], "");
    let mut data = element("terminal_strip_data", &[("uuid", uuid)], "");
    let mut informations = element("informations", &[], "");
    informations.children = ["installation", "location", "name", "comment", "description"].iter().map(|k| element("information", &[("name", k)], get(row, k))).collect();
    data.children.push(informations);
    let mut layout = element("layout", &[], "");
    let mut last = None;
    for t in terminals.iter().filter(|t| get(t, "strip_uuid") == uuid) {
        if last != Some(number(t, "pos")) {
            last = Some(number(t, "pos"));
            layout.children.push(element("physical_terminal", &[], ""));
        }
        if let Some(physical) = layout.children.last_mut() {
            physical.children.push(end(t));
        }
    }
    for b in bridges.iter().filter(|b| get(b, "strip_uuid") == uuid) {
        let mut bridge = element("bridge", &[], "");
        bridge.children = ends.iter().filter(|t| get(t, "bridge_uuid") == get(b, "uuid")).map(end).collect();
        layout.children.push(bridge);
    }
    Element { children: vec![data, layout], ..element("terminal_strip", &[], "") }
}

#[cfg(test)]
mod tests;
