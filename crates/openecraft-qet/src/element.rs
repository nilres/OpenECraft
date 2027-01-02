//! Elements of a collection of their own (`.elmt`): each becomes a symbol of a project without pages, what it says of
//! its manufacturer a part.

use openecraft_i18n::tr;
use crate::file::{below, definition, text, Element, File, Link};
use crate::records::part_of;
use crate::symbols::Scale;
use crate::{container, Reader};
use openecraft_core::xml::Element as Node;
use openecraft_core::symbols::ContactKind;
use openecraft_import::model::{Function, Loss, LossKind, Source};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// The grid of ten units on that of 2.5 mm.
const SCALE: f64 = 0.25;

/// A symbol of a part: its function, its name and the names of its connection points.
type Drawn = (&'static str, String, Vec<String>);

/// Reads the elements among `files` (path, content).
pub fn read_elements(files: &[(String, Vec<u8>)], name: &str) -> Result<Source, String> {
    let mut roots = Vec::new();
    let mut refused = Vec::new();
    for (path, bytes) in files.iter().filter(|(path, _)| path.to_lowercase().ends_with(".elmt")) {
        match container::xml(bytes) {
            Ok(root) if root.name == "definition" => roots.push((path.replace('\\', "/"), root)),
            _ => refused.push(path.as_str()),
        }
    }
    if roots.is_empty() {
        return Err(tr("no element of QElectroTech among the files").into());
    }
    let mut src = of(&roots, name);
    if !refused.is_empty() {
        src.losses.push(Loss { kind: LossKind::Missing, text: "element file that cannot be read".into(), count: refused.len(), place: refused[..refused.len().min(crate::PLACES)].join(", ") });
    }
    Ok(src)
}

pub(crate) fn of(roots: &[(String, Node)], name: &str) -> Source {
    let elements = roots.iter().enumerate().map(|(page, (path, root))| {
        let d = definition(path, root);
        // What the element shows of its device the symbol has as its tag and its fields.
        let texts = below(root, &["description", "dynamic_text"]).into_iter().map(|t| text(t, None)).filter(|t| t.from == "UserText").collect();
        Element { page, key: path.clone(), texts, groups: d.groups.clone(), definition: Some(Rc::new(d)), ..Default::default() }
    });
    let file = File { root: &roots[0].1, elements: elements.collect(), by_uuid: HashMap::new(), doubled: Vec::new(), folios: Vec::new(), strips: Vec::new() };
    let mut r = Reader::new(&file);
    r.folio_names = roots.iter().map(|(path, _)| path.clone()).collect();
    r.out.name = name.into();
    r.out.format = "QElectroTech".into();
    let mut drawn: BTreeMap<String, Vec<Drawn>> = BTreeMap::new();
    let scale = Scale { by: SCALE, turns: 0 };
    for (i, e) in file.elements.iter().enumerate() {
        let function = r.function(i);
        let mut d = r.drawing(i, scale);
        d.show_tag = Some(!matches!(function, Function::Graphic | Function::Junction | Function::Interruption | Function::Terminal));
        d.graphics.extend(r.texts(i, scale, &Default::default()));
        // A circuit breaker shows its contacts as a coil does, but is none.
        let coil = e.definition.as_ref().is_some_and(|d| d.kind.get("type").is_some_and(|k| k == "coil"));
        let kind = if function == Function::Coil && !coil { "Generic" } else { part_function(&function) };
        let shown = (kind, d.name.clone(), d.pins.iter().map(|p| p.name.trim().to_owned()).collect());
        d.function = function;
        let key = r.definition(d);
        if matches!(e.link(), Link::Junction | Link::Report | Link::View) {
            continue;
        }
        if let Some(part) = part_of(|name| e.any_info(name)) {
            r.part(&part, e.any_info("supplier"), e.any_info("description"));
            let v = r.out.parts.get_mut(&part.number).and_then(|p| p.as_object_mut());
            if let Some(v) = v {
                v.entry("symbol").or_insert_with(|| key.into());
            }
            drawn.entry(part.number).or_default().push(shown);
        }
    }
    for (number, symbols) in drawn {
        r.part_functions(&number, &symbols);
    }
    r.finish()
}

fn part_function(function: &Function) -> &'static str {
    match function {
        Function::Terminal => "Terminal",
        Function::Coil => "Coil",
        Function::Contact(ContactKind::No) => "No",
        Function::Contact(ContactKind::Nc) => "Nc",
        Function::Contact(ContactKind::Changeover) => "Changeover",
        _ => "Generic",
    }
}

impl Reader<'_> {
    /// The connection points of a part are those of its symbol. Of several symbols nothing says whether they are
    /// variants or halves of the device.
    fn part_functions(&mut self, number: &str, symbols: &[Drawn]) {
        let sorted = |s: &Drawn| {
            let mut pins = s.2.clone();
            pins.sort();
            pins
        };
        let (kind, name, pins) = &symbols[0];
        if pins.is_empty() || pins.iter().any(String::is_empty) {
            return;
        }
        if symbols.iter().any(|s| sorted(s) != sorted(&symbols[0])) {
            self.find(LossKind::Ambiguous, "part with several symbols of different connection points: no functions given to it", number.into());
            return;
        }
        let kind = if symbols.iter().all(|s| s.0 == *kind) { kind } else { "Generic" };
        let between = if pins.iter().any(|p| p.contains(' ')) { "\n" } else { " " };
        if let Some(part) = self.out.parts.get_mut(number) {
            part["functions"] = json!([{ "kind": kind, "pins": pins.join(between), "description": name }]);
        }
    }
}
