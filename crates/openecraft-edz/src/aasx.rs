//! Asset Administration Shell packages (`.aasx`, IEC 63278): an OPC package (ZIP) whose relationships lead to the shell
//! (XML or JSON, metamodel 2.0 or 3.0) and its files. The submodels are read by the names of their elements, not by a
//! schema: both versions and both notations give the same leaves. The nameplate (IDTA 02006, also by its ECLASS and IEC
//! 61360 properties) names the part, every other value is a line of its technical data, and the documents, drawings and
//! 3D models are its files.

use crate::archive::{file_name, Edz, EdzFile};
use crate::drawing::Drawing;
use crate::package::StepReader;
use crate::portal::{is_address, tech_line};
use openecraft_core::xml::{self, Element};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::portal::AttachmentKind;
use openecraft_parts::{LinkKind, Part, PartLink, MAX_LINKS, MAX_LINK_LEN, MAX_LINK_TITLE_LEN};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A value of a submodel.
#[derive(Clone, Debug, Default, PartialEq)]
struct Leaf {
    name: String,
    /// Its collections and its name, between slashes.
    path: String,
    value: String,
    /// The identifier of its meaning (ECLASS, IEC 61360).
    meaning: String,
    media: String,
    file: bool,
    blob: bool,
}

#[derive(Clone, Debug, Default)]
struct Submodel {
    name: String,
    leaves: Vec<Leaf>,
}

/// The name of a file in the package by a reference to it (`/aasx/a.pdf`, `file:///aasx/a.pdf`).
fn entry(reference: &str) -> String {
    reference.replace("file://", "").replace('\\', "/").trim_start_matches('/').to_string()
}

/// A file of the package itself, not of the shell.
fn is_own(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".rels") || name.contains("[content_types]") || name.contains("aasx-origin") || name.ends_with('/')
}

/// The archive with these files is a shell package.
pub(crate) fn is_package<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|n| file_name(n).to_lowercase().starts_with("aasx-origin"))
}

/// One text of several languages: German or English as the program speaks, else English, else the first.
fn one(texts: &[(String, String)]) -> String {
    let of = |lang: &str| texts.iter().find(|(l, t)| l.to_lowercase().starts_with(lang) && !t.trim().is_empty());
    of(openecraft_i18n::lang().code()).or_else(|| of("en")).or_else(|| texts.iter().find(|(_, t)| !t.trim().is_empty())).map(|(_, t)| t.trim().to_string()).unwrap_or_default()
}

fn range(min: &str, max: &str) -> String {
    if min.is_empty() && max.is_empty() { String::new() } else { format!("{min} … {max}") }
}

fn text_of<'a>(e: &'a Element, name: &str) -> &'a str {
    e.child(name).map_or("", |c| c.text.trim())
}

fn joined(prefix: &str, name: &str) -> String {
    if name.is_empty() { prefix.to_string() } else { format!("{prefix}{name}/") }
}

/// The leaves below an element of a shell in XML.
fn walk_xml(e: &Element, prefix: &str, out: &mut Vec<Leaf>) {
    const DESCRIPTIVE: [&str; 17] = ["semanticId", "supplementalSemanticIds", "qualifiers", "qualifier", "description", "displayName", "embeddedDataSpecifications", "embeddedDataSpecification", "extensions", "idShort", "category", "kind", "administration", "identification", "id", "valueId", "valueType"];
    for c in &e.children {
        let kind = c.name.as_str();
        match kind {
            _ if DESCRIPTIVE.contains(&kind) => {}
            "property" | "multiLanguageProperty" | "range" | "file" | "blob" => {
                let value = c.child("value");
                let name = text_of(c, "idShort");
                let media = [text_of(c, "contentType"), text_of(c, "mimeType")].into_iter().find(|m| !m.is_empty()).unwrap_or_default();
                let key = c.child("semanticId").and_then(|s| s.child("keys")).and_then(|k| k.child("key"));
                out.push(Leaf {
                    name: name.to_string(),
                    path: format!("{prefix}{name}"),
                    value: match kind {
                        "multiLanguageProperty" => {
                            // Metamodel 2 writes the language as an attribute, 3 as an element.
                            let texts = value.map_or(&[][..], |v| &v.children);
                            one(&texts.iter().map(|t| match t.attr("lang") {
                                Some(lang) => (lang.to_string(), t.text.clone()),
                                None => (text_of(t, "language").to_string(), text_of(t, "text").to_string()),
                            }).collect::<Vec<_>>())
                        }
                        "range" => range(text_of(c, "min"), text_of(c, "max")),
                        _ => value.map_or("", |v| v.text.trim()).to_string(),
                    },
                    meaning: key.map(|k| k.child("value").unwrap_or(k).text.trim().to_string()).unwrap_or_default(),
                    media: media.to_string(),
                    file: kind == "file",
                    blob: kind == "blob",
                });
            }
            "submodelElementCollection" | "submodelElementList" | "entity" => {
                let prefix = joined(prefix, text_of(c, "idShort"));
                for part in ["value", "statements"].iter().filter_map(|n| c.child(n)) {
                    walk_xml(part, &prefix, out);
                }
            }
            // What only holds others: `submodelElements`, `submodelElement`.
            _ => walk_xml(c, prefix, out),
        }
    }
}

fn submodels_xml(e: &Element, out: &mut Vec<Submodel>) {
    for c in &e.children {
        match c.child("submodelElements").filter(|_| c.name == "submodel") {
            Some(elements) => {
                let mut leaves = Vec::new();
                walk_xml(elements, "", &mut leaves);
                out.push(Submodel { name: text_of(c, "idShort").to_string(), leaves });
            }
            None => submodels_xml(c, out),
        }
    }
}

fn string(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.trim().to_string(),
        Value::Null | Value::Array(_) | Value::Object(_) => String::new(),
        other => other.to_string(),
    }
}

/// The leaves of a list of elements of a shell in JSON.
fn walk_json(list: &Value, prefix: &str, out: &mut Vec<Leaf>) {
    for e in list.as_array().into_iter().flatten() {
        // Metamodel 2 wraps some.
        let e = e.get("submodelElement").unwrap_or(e);
        let name = string(e, "idShort");
        let kind = e["modelType"]["name"].as_str().or_else(|| e["modelType"].as_str()).unwrap_or_default();
        let value = match kind {
            "SubmodelElementCollection" | "SubmodelElementList" | "Entity" => {
                let prefix = joined(prefix, &name);
                walk_json(&e["value"], &prefix, out);
                walk_json(&e["statements"], &prefix, out);
                continue;
            }
            "MultiLanguageProperty" => {
                let texts = e["value"].as_array().or_else(|| e["value"]["langString"].as_array());
                one(&texts.into_iter().flatten().map(|t| (string(t, "language"), string(t, "text"))).collect::<Vec<_>>())
            }
            "Range" => range(&string(e, "min"), &string(e, "max")),
            "Property" | "File" | "Blob" => string(e, "value"),
            _ => continue,
        };
        let media = [string(e, "contentType"), string(e, "mimeType")].into_iter().find(|m| !m.is_empty()).unwrap_or_default();
        out.push(Leaf { path: format!("{prefix}{name}"), name, value, meaning: string(&e["semanticId"]["keys"][0], "value"), media, file: kind == "File", blob: kind == "Blob" });
    }
}

/// The shell of the package: the target of a relationship of that kind, else the first XML or JSON file.
fn shell(files: &BTreeMap<String, &[u8]>) -> Option<String> {
    for (name, data) in files.iter().filter(|(n, _)| n.ends_with(".rels")) {
        let Ok(root) = xml::parse(&crate::decode_text(data)) else { continue };
        for r in root.children.iter().filter(|r| r.attr("Type").is_some_and(|t| t.ends_with("aas-spec"))) {
            let target = r.attr("Target").unwrap_or_default();
            let path = if target.starts_with('/') {
                entry(target)
            } else {
                // Relative to the folder of the file the relationships are of: `aasx/_rels/x.rels` is in `aasx`.
                let mut folders: Vec<&str> = name.split('/').rev().skip(2).collect();
                folders.reverse();
                for step in target.split('/') {
                    match step {
                        "." | "" => {}
                        ".." => {
                            folders.pop();
                        }
                        step => folders.push(step),
                    }
                }
                folders.join("/")
            };
            if files.contains_key(&path) {
                return Some(path);
            }
        }
    }
    files.keys().find(|n| !is_own(n) && !n.starts_with("_rels") && [".xml", ".json"].iter().any(|e| n.to_lowercase().ends_with(e))).cloned()
}

/// A fact of the nameplate: names and meanings of the elements that state it, in the order of preference.
type Fact = &'static [(&'static [&'static str], &'static [&'static str])];

const MANUFACTURER: Fact = &[(&["ManufacturerName", "Manufacturer"], &["0173-1#02-AAO677", "61360_7#CBA031"])];
const ORDER_NUMBER: Fact = &[
    (&["OrderCodeOfManufacturer", "ManufacturerOrderCode", "OrderCodeOfProduct"], &["0173-1#02-AAO227", "61360_7#CBA041"]),
    (&["ProductArticleNumberOfManufacturer", "ManufacturerArticleNumber", "ArticleNumber", "ProductNumber"], &["0173-1#02-AAO676", "61360_7#CBA042"]),
];
const TYPE_NUMBER: Fact = &[
    (&["ManufacturerProductType", "ModelNameOfProduct"], &["0173-1#02-AAO057", "61360_7#CBA039"]),
    (&["ProductArticleNumberOfManufacturer", "ManufacturerArticleNumber", "ArticleNumber", "CodeOfProduct", "ProductNumber"], &["0173-1#02-AAM552", "0173-1#02-AAO676", "61360_7#CBA042"]),
];
const DESIGNATION: Fact = &[
    (&["ManufacturerProductDesignation", "Manufacturer's product designation"], &["0173-1#02-AAO682", "61360_7#CBA037"]),
    (&["TypeNameOfProduct"], &[]),
    (&["ManufacturerProductFamily", "FamilyNameOfProduct"], &["0173-1#02-AAU731", "61360_7#CBA038"]),
];
const FAMILY: Fact = &[(&["ManufacturerProductFamily", "FamilyNameOfProduct"], &["0173-1#02-AAU731", "61360_7#CBA038"])];
const OTHER_PART: Fact = &[(&["Manufacturer product number", "ManufacturerArticleNumber", "ProductArticleNumberOfManufacturer", "OrderCodeOfManufacturer"], &["0173-1#02-AAO676", "0173-1#02-AAO227"])];

/// The leaf states something about another part: ECLASS lists the accessories as associated parts.
fn of_other_part(path: &str) -> bool {
    let path = path.to_lowercase().replace('_', " ");
    ["associated part", "part relation", "accessor", "zubehör"].iter().any(|w| path.contains(w))
}

fn states((names, meanings): &(&[&str], &[&str]), leaf: &Leaf) -> bool {
    let meaning = leaf.meaning.replace("0173-1---02-", "0173-1#02-");
    names.iter().any(|n| n.eq_ignore_ascii_case(&leaf.name)) || meanings.iter().any(|m| meaning.contains(m))
}

/// The value of a fact: in the nameplate, else anywhere; the least nested one, as those deeper belong to other parts.
fn fact(submodels: &[Submodel], fact: Fact) -> String {
    for step in fact {
        for nameplate in [true, false] {
            let leaves = submodels.iter().filter(|s| !nameplate || s.name.to_lowercase().contains("nameplate")).flat_map(|s| &s.leaves);
            let best = leaves.filter(|l| !l.value.is_empty() && !l.file && !l.blob && !of_other_part(&l.path) && states(step, l)).min_by_key(|l| l.path.matches('/').count());
            if let Some(leaf) = best {
                return leaf.value.clone();
            }
        }
    }
    String::new()
}

/// Names the values by their element, and those of the same name by as many of their collections as tell them apart.
fn named(leaves: &[&Leaf]) -> Vec<String> {
    let steps: Vec<Vec<&str>> = leaves.iter().map(|l| l.path.split('/').filter(|s| !s.is_empty()).collect()).collect();
    let of = |k: usize, n: usize| match &steps[k][..] {
        [] => leaves[k].name.clone(),
        steps => steps[steps.len().saturating_sub(n)..].join("/"),
    };
    let mut names: Vec<String> = (0..leaves.len()).map(|k| of(k, 1)).collect();
    let deepest = steps.iter().map(Vec::len).max().unwrap_or(0).min(xml::MAX_DEPTH);
    for n in 2..=deepest {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for name in &names {
            *count.entry(name).or_default() += 1;
        }
        let twice: Vec<usize> = (0..names.len()).filter(|k| count[names[*k].as_str()] > 1).collect();
        for k in twice {
            names[k] = of(k, n);
        }
    }
    let mut used: HashMap<String, usize> = HashMap::new();
    for name in &mut names {
        let n = used.entry(name.clone()).or_default();
        *n += 1;
        if *n > 1 {
            *name = format!("{name} #{n}");
        }
    }
    names
}

/// The kind of a file by its name and its media type.
fn kind(name: &str, media: &str) -> AttachmentKind {
    let lower = file_name(name).to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    match AttachmentKind::guess(&lower) {
        AttachmentKind::Other | AttachmentKind::Datasheet if any(&["cert", "zert", "konform", "declaration"]) => AttachmentKind::Certificate,
        AttachmentKind::Other | AttachmentKind::Datasheet if any(&["manual", "handbuch", "anleitung", "instruction"]) => AttachmentKind::Manual,
        AttachmentKind::Other if media.contains("pdf") => AttachmentKind::Datasheet,
        kind => kind,
    }
}

fn link(leaf: &Leaf) -> PartLink {
    let kind = match kind(&leaf.value, &leaf.media) {
        AttachmentKind::Datasheet => LinkKind::Datasheet,
        AttachmentKind::Manual => LinkKind::Manual,
        AttachmentKind::Certificate => LinkKind::Certificate,
        AttachmentKind::Drawing => LinkKind::Drawing,
        AttachmentKind::Model3d => LinkKind::Model3d,
        _ if leaf.value.to_lowercase().ends_with(".edz") => LinkKind::Edz,
        _ => LinkKind::Other,
    };
    PartLink { kind, url: leaf.value.clone(), title: leaf.name.chars().take(MAX_LINK_TITLE_LEN / 4).collect(), ..PartLink::default() }
}

/// Width and height of the device by its properties.
fn dimensions(leaves: &[&Leaf]) -> Option<(f32, f32)> {
    let of = |name: &str| {
        let found = || leaves.iter().filter(|l| l.name.eq_ignore_ascii_case(name) && !of_other_part(&l.path));
        let value = |l: &&&Leaf| l.value.replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
        found().filter(|l| l.path.to_lowercase().contains("size")).find_map(|l| value(&l)).or_else(|| found().find_map(|l| value(&l)))
    };
    Some((of("width")?, of("height")?))
}

/// The front view of the first drawing that shows the device: those named as 2D drawings first.
fn front_view(part: &mut Part, files: &BTreeMap<String, &[u8]>, wanted: Option<(f32, f32)>) {
    let mut drawings: Vec<&String> = files.keys().filter(|n| n.to_lowercase().ends_with(".dxf")).collect();
    let flat = |n: &str| file_name(n).to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "2d");
    drawings.sort_by_key(|n| (!flat(n), (*n).clone()));
    for name in drawings {
        let mut failed = |error: String| part.eplan_variants.push(json!({"source": file_name(name), "error": error}).into());
        match Drawing::read(files[name]) {
            Err(error) => failed(error),
            Ok(d) => {
                // A dimension drawing shows several views: only the front of the device is one.
                let front = if d.is_sheet() { d.front(wanted).filter(|f| !f.is_sheet()) } else { Some(d) };
                match front.and_then(|f| f.model()) {
                    Some(model) => {
                        part.model_2d = Some(model.into());
                        return;
                    }
                    None => failed(tr("The drawing is a sheet without a view of the size of the device: it stays a file of the part").into()),
                }
            }
        }
    }
}

/// Reads a shell package; its STEP model with `step` (none: it is only kept as a file).
pub(crate) fn read(archive: &[(String, Vec<u8>)], step: Option<StepReader>) -> Result<Edz, String> {
    let files: BTreeMap<String, &[u8]> = archive.iter().map(|(n, d)| (entry(n), d.as_slice())).collect();
    let spec = shell(&files).ok_or_else(|| tr("The package has no administration shell").to_string())?;
    let mut submodels = Vec::new();
    let content = crate::decode_text(files[&spec]);
    if spec.to_lowercase().ends_with(".json") {
        let shell: Value = serde_json::from_str(content.trim_start_matches('\u{feff}')).map_err(|e| format!("{spec}: {e}"))?;
        for s in shell["submodels"].as_array().into_iter().flatten() {
            let mut leaves = Vec::new();
            walk_json(&s["submodelElements"], "", &mut leaves);
            submodels.push(Submodel { name: string(s, "idShort"), leaves });
        }
    } else {
        submodels_xml(&xml::parse(&content).map_err(|e| format!("{spec}: {e}"))?, &mut submodels);
    }
    let maker = fact(&submodels, MANUFACTURER);
    let (order, kind_number) = (fact(&submodels, ORDER_NUMBER), fact(&submodels, TYPE_NUMBER));
    let Some(number) = [&order, &kind_number].into_iter().find(|n| !n.is_empty()) else {
        return Err(tr("The nameplate of the administration shell names no order number and no type").into());
    };
    // The number as a BMEcat gives it: the first word of the manufacturer, then the order number.
    let prefix: String = maker.split_whitespace().next().unwrap_or_default().chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase();
    let full = |n: &str| if prefix.is_empty() { n.to_string() } else { format!("{prefix}.{n}") };
    let (description, family) = (fact(&submodels, DESIGNATION), fact(&submodels, FAMILY));
    let mut part = Part {
        number: full(number),
        type_number: kind_number.clone(),
        order_number: order.clone(),
        manufacturer: maker.clone(),
        note: if family == description { String::new() } else { family },
        description,
        ..Part::default()
    };
    let leaves = || submodels.iter().flat_map(|s| &s.leaves).filter(|l| !l.value.is_empty());
    let values: Vec<&Leaf> = leaves().filter(|l| !l.file && !l.blob).collect();
    part.tech_data = named(&values).iter().zip(&values).map(|(name, l)| tech_line(name, &l.value)).collect::<Vec<_>>().join("\n");
    for leaf in &values {
        let accessory = full(&leaf.value);
        if of_other_part(&leaf.path) && states(&OTHER_PART[0], leaf) && accessory != part.number && !part.accessories.contains(&accessory) {
            part.accessories.push(accessory);
        }
    }
    let licence: Vec<&str> = values.iter().filter(|l| l.name == "LicenseModel" || l.meaning.starts_with("https://admin-shell.io/idta/SimulationModels/LicenseModel/")).map(|l| l.value.as_str()).collect();
    part.licence = licence.join("; ");

    let (mut out, mut media): (Vec<EdzFile>, HashMap<String, &str>) = (Vec::new(), HashMap::new());
    let mut addresses = HashSet::new();
    for leaf in leaves().filter(|l| l.file) {
        if is_address(&leaf.value) && leaf.value.len() <= MAX_LINK_LEN {
            let link = link(leaf);
            if !addresses.insert(link.url.clone()) {
                continue;
            }
            if link.kind == LinkKind::Datasheet && part.datasheet.is_empty() {
                part.datasheet = link.url;
            } else if part.links.len() < MAX_LINKS {
                part.links.push(link);
            }
        } else if files.contains_key(&entry(&leaf.value)) {
            media.insert(entry(&leaf.value), &leaf.media);
        } else {
            part.eplan_variants.push(json!({"source": leaf.value, "error": tr("The file is not in the package")}).into());
        }
    }
    let kept: BTreeMap<String, &[u8]> = files.iter().filter(|(n, _)| **n != spec && !is_own(n)).map(|(n, d)| (n.clone(), *d)).collect();
    for (name, data) in &kept {
        let mut plain = file_name(name).to_string();
        // Two files of one name in different folders.
        if out.iter().any(|f| f.name == plain) {
            plain = name.replace('/', "_");
        }
        out.push(EdzFile { part: part.number.clone(), name: plain, kind: kind(name, media.get(name).copied().unwrap_or_default()), data: data.to_vec() });
    }
    front_view(&mut part, &kept, dimensions(&values));
    let models: Vec<&String> = kept.keys().filter(|n| [".stp", ".step"].iter().any(|e| n.to_lowercase().ends_with(e))).collect();
    let mut model_error = None;
    match (&models[..], step) {
        ([model], Some(read)) => match read(kept[*model], &|_| false) {
            Ok(mut mesh) => {
                mesh.normalize();
                part.model_3d = Some(mesh.into());
            }
            Err(error) => model_error = Some(error),
        },
        ([_, _, ..], _) => model_error = Some(tr_fmt!("{} models in the package: none is the one of the part for sure", models.len())),
        _ => {}
    }
    if let Some(error) = &model_error {
        part.eplan_variants.push(json!({"source": models[0], "error": error}).into());
    }
    if let Some(picture) = out.iter().filter(|f| f.kind == AttachmentKind::Image).find_map(|f| crate::picture::thumbnail(&f.data)) {
        part.picture = picture;
    }
    let meanings: BTreeMap<&str, &str> = values.iter().filter(|l| !l.meaning.is_empty()).map(|l| (l.path.as_str(), l.meaning.as_str())).collect();
    part.source_data = Some(json!({ "source": "Asset Administration Shell", "shell": spec, "submodels": submodels.iter().map(|s| &s.name).collect::<Vec<_>>(), "meanings": meanings }).into());
    Ok(Edz { parts: vec![part], files: out })
}

#[cfg(test)]
mod tests;
