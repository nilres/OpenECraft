//! Several circuits in one project.
//!
//! A tag that is a device of its own in one circuit only is the same device in all. What cannot be told apart joins
//! nothing: a device or a terminal in several circuits gets the name of its file as the location, the potentials of
//! these circuits too.

use crate::file;
use crate::source::{circuit, Shared};
use openecraft_base::{xml::Element, zip};
use openecraft_import::model::{Function, Loss, LossKind, Placement, Source};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// `demo2` before `demo10`.
fn natural(name: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    let mut digits = false;
    for c in name.chars() {
        if c.is_ascii_digit() != digits || out.is_empty() {
            digits = c.is_ascii_digit();
            out.push((0, String::new()));
        }
        let Some(last) = out.last_mut() else { continue };
        match c.to_digit(10) {
            Some(d) => last.0 = last.0.saturating_mul(10).saturating_add(d.into()),
            None => last.1.extend(c.to_lowercase()),
        }
    }
    out
}

fn stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |n| n.0)
}

pub(crate) fn archive(bytes: &[u8], name: &str) -> Result<Source, String> {
    let mut files: Vec<(String, Vec<u8>)> = zip::read_zip(bytes)?.into_iter().filter(|f| f.0.to_lowercase().ends_with(".circ")).collect();
    files.sort_by_cached_key(|f| (natural(&f.0), f.0.clone()));
    let mut unread = Vec::new();
    let mut roots: Vec<(String, Element)> = Vec::new();
    for (path, data) in files {
        match file::read(&data) {
            Ok(root) => roots.push((path, root)),
            Err(why) => unread.push(format!("{path}: {why}")),
        }
    }
    circuits(&roots, name, unread)
}

/// The tags of the coils of a circuit.
fn coils(root: &Element) -> BTreeSet<&str> {
    let all = file::section(root, "circuit-objects").map(|s| s.descendants("component")).unwrap_or_default();
    let coils = all.into_iter().filter(|c| matches!(file::value_at(c, "classification-data/type"), "solenoid-coil" | "solenoid-coil-clpc"));
    coils.map(|c| file::value_at(c, "dki-data/designation")).filter(|t| !t.is_empty() && !t.starts_with('?')).collect()
}

fn circuits(roots: &[(String, Element)], name: &str, mut unread: Vec<String>) -> Result<Source, String> {
    let mut shared = Shared::default();
    let of_file: Vec<BTreeSet<&str>> = roots.iter().map(|r| coils(&r.1)).collect();
    let mut read = Vec::new();
    for (i, (path, root)) in roots.iter().enumerate() {
        // A contact belongs to a coil of another circuit if only one has it.
        let all = of_file.iter().flatten().filter(|t| of_file[i].contains(*t) || of_file.iter().filter(|f| f.contains(*t)).count() == 1);
        shared.coils = all.map(|t| t.to_string()).collect();
        match circuit(root, stem(path), &mut shared) {
            Ok(source) => read.push((path.as_str(), source)),
            Err(why) => unread.push(format!("{path}: {why}")),
        }
    }
    if read.is_empty() {
        return Err(unread.first().cloned().unwrap_or("The archive has no FluidSIM circuit".into()));
    }
    let mut devices: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut terminals: BTreeMap<(String, String), BTreeSet<usize>> = BTreeMap::new();
    for (i, (_, s)) in read.iter().enumerate() {
        for (p, function) in placed(s) {
            match function {
                Function::Main | Function::Coil => drop(devices.entry(p.tag.clone()).or_default().insert(i)),
                Function::Terminal => drop(terminals.entry((p.tag.clone(), p.label.clone())).or_default().insert(i)),
                _ => {}
            }
        }
    }
    let devices: BTreeSet<String> = devices.into_iter().filter(|d| d.1.len() > 1).map(|d| d.0).collect();
    let strips: BTreeSet<String> = terminals.into_iter().filter(|t| t.1.len() > 1).map(|t| t.0 .0).collect();
    let mut out = Source { name: name.into(), format: "fluidsim".into(), fluid: serde_json::json!({}), ..Default::default() };
    let mut note = |kind, text: &str, count: usize, place: String| {
        if count > 0 {
            out.losses.push(Loss { kind, text: text.into(), count, place });
        }
    };
    note(LossKind::Missing, "circuit that cannot be read, its sheets are missing", unread.len(), unread.join("; "));
    let list = |s: &BTreeSet<String>| s.iter().take(30).cloned().collect::<Vec<_>>().join(", ");
    note(LossKind::Ambiguous, "device in several circuits, kept apart by the name of the file as its location", devices.len(), list(&devices));
    note(LossKind::Ambiguous, "terminal in several circuits, its strip kept apart by the name of the file as its location", strips.len(), list(&strips));
    let locations = locations(&read);
    for (i, ((path, mut s), location)) in read.into_iter().zip(locations).enumerate() {
        rename(&mut s, &devices, &strips, &location);
        add(&mut out, s, path, i + 1);
    }
    Ok(out)
}

fn placed(s: &Source) -> impl Iterator<Item = (&Placement, Function)> {
    s.pages.iter().flat_map(|p| &p.placements).filter_map(|p| Some((p, s.definitions.get(&p.definition)?.function)))
}

/// A location for each file from its path without the folder all are in. None is one of a tag, nor another one.
fn locations(read: &[(&str, Source)]) -> Vec<String> {
    let paths: Vec<Vec<&str>> = read.iter().map(|r| r.0.split(['/', '\\']).filter(|p| !p.is_empty()).collect()).collect();
    let common = (0..).take_while(|&n| paths.iter().all(|p| p.len() > n + 1 && p[n] == paths[0][n])).count();
    let tags = read.iter().flat_map(|r| placed(&r.1)).filter_map(|(p, _)| p.tag.split_once('+'));
    let mut used: HashSet<String> = tags.map(|t| t.1.split(['-', '=', '+']).next().unwrap_or("").to_lowercase()).collect();
    paths.iter().map(|p| {
        let mut parts = p[common.min(p.len())..].to_vec();
        if let Some(last) = parts.last_mut() {
            *last = stem(last);
        }
        let clean: String = parts.join(".").chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' }).collect();
        let base = clean.split('_').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_");
        let base = Some(base.trim_matches('.')).filter(|b| !b.is_empty()).unwrap_or("file").to_string();
        let name = std::iter::once(base.clone()).chain((2..).map(|n: usize| format!("{base}_{n}"))).find(|n| used.insert(n.to_lowercase()));
        format!("+{}", name.unwrap_or(base))
    }).collect()
}

fn rename(s: &mut Source, devices: &BTreeSet<String>, strips: &BTreeSet<String>, location: &str) {
    let functions: HashMap<String, Function> = s.definitions.iter().map(|(k, d)| (k.clone(), d.function)).collect();
    let is = |p: &Placement, f: Function| functions.get(&p.definition) == Some(&f);
    let renamed = |tag: &str| if tag.starts_with(['-', '+', '=']) { format!("{location}{tag}") } else { format!("{location}-{tag}") };
    let ambiguous = |p: &Placement| !p.tag.is_empty() && if is(p, Function::Terminal) { strips } else { devices }.contains(&p.tag);
    if !s.pages.iter().flat_map(|p| &p.placements).any(ambiguous) {
        return;
    }
    for p in s.pages.iter_mut().flat_map(|p| &mut p.placements) {
        if ambiguous(p) {
            let tag = renamed(&p.tag);
            p.source.insert("import.original_tag".into(), std::mem::replace(&mut p.tag, tag).into());
        } else if is(p, Function::Potential) && !p.label.is_empty() {
            let label = format!("{} {location}", p.label);
            p.source.insert("import.original_label".into(), std::mem::replace(&mut p.label, label).into());
        }
    }
    s.devices = std::mem::take(&mut s.devices).into_iter().map(|(t, d)| (if devices.contains(&t) { renamed(&t) } else { t }, d)).collect();
    s.strips = std::mem::take(&mut s.strips).into_iter().map(|(t, d)| (if strips.contains(&t) { renamed(&t) } else { t }, d)).collect();
    if let Some(links) = s.fluid.get_mut("links").and_then(Value::as_object_mut) {
        let name = |t: &str| if devices.contains(t) { renamed(t) } else { t.to_string() };
        *links = std::mem::take(links).into_iter().map(|(k, v)| (name(&k), v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|t| Value::from(name(t))).collect())).collect();
    }
}

/// Adds the circuit number `n`.
fn add(out: &mut Source, s: Source, path: &str, n: usize) {
    for mut page in s.pages {
        page.name = (out.pages.len() + 1).to_string();
        if page.title != s.name {
            page.title = format!("{} – {}", s.name, page.title);
        }
        page.source.insert("import.file".into(), path.into());
        page.placements.iter_mut().for_each(|p| p.id = format!("{n}:{}", p.id));
        page.wires.iter_mut().for_each(|w| w.id = format!("{n}:{}", w.id));
        out.pages.push(page);
    }
    out.definitions.extend(s.definitions);
    for (tag, d) in s.devices {
        let device = out.devices.entry(tag).or_default();
        if device.description.is_empty() {
            device.description = d.description;
        }
        d.values.into_iter().for_each(|(k, v)| { device.values.entry(k).or_insert(v); });
    }
    for (tag, strip) in s.strips {
        let to = out.strips.entry(tag).or_default();
        let new: Vec<String> = strip.terminals.into_iter().filter(|t| !to.terminals.contains(t)).collect();
        to.terminals.extend(new);
    }
    if let Some(Value::Object(links)) = s.fluid.get("links") {
        for (valve, of) in links {
            let to = &mut out.fluid["links"][valve];
            let mut all = to.as_array().cloned().unwrap_or_default();
            all.extend(of.as_array().into_iter().flatten().filter(|t| !to.as_array().is_some_and(|a| a.contains(t))).cloned());
            *to = all.into();
        }
    }
    if let Some(frames) = s.forms.get("frames").and_then(Value::as_array) {
        if out.forms.is_null() {
            out.forms = s.forms;
        } else if let Some(all) = out.forms["frames"].as_array_mut() {
            let new: Vec<Value> = frames.iter().filter(|f| !all.iter().any(|a| a["name"] == f["name"])).cloned().collect();
            all.extend(new);
        }
    }
    out.losses.extend(s.losses.into_iter().map(|l| Loss { place: if l.place.is_empty() { path.into() } else { format!("{path}: {}", l.place) }, ..l }));
    out.raw.extend(s.raw.into_iter().map(|(k, v)| (format!("{n}:{k}"), v)));
    s.info.into_iter().for_each(|(k, v)| { out.info.entry(k).or_insert(v); });
}
