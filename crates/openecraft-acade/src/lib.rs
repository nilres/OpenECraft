//! Projects of AutoCAD Electrical: the drawings (`.dwg`) a project file (`.wdp`) names. A symbol is a block whose
//! attributes say what it is: `TAG1` or `TAG2` the tag of a device and of its further symbols, `TAGSTRIP` a terminal
//! strip, `SIGCODE` a signal, `X4TERM01` the place of a connection point and `TERM01` its name. The block `WD_M` names
//! the layers of the wires; what is joined follows from where the wires end.

mod catalogue;
mod drawing;
mod geometry;
mod names;
mod project;
mod sheet;
mod wires;


use openecraft_i18n::{tr, tr_fmt};
use openecraft_import::sort::natural;
use drawing::{Drawing, Insert, Pin};
use openecraft_import::model::{Definition, Function, Loss, LossKind, Placement, Source};
use project::{Encoded, Entry};
use serde_json::{json, Value};
use sheet::Identity;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How many places a report names.
const PLACES: usize = 30;

/// The tags of PLC modules that are drawn in several parts.
#[derive(Default)]
struct Modules {
    main: HashSet<Identity>,
    /// The names of connection points each has already.
    points: HashMap<Identity, BTreeSet<String>>,
    /// Further devices under the same tag.
    more: HashMap<Identity, Vec<(String, BTreeSet<String>)>>,
}

impl Modules {
    /// The tag of a part, whether it is the main one, and whether its tag was completed: a part with a connection point
    /// its module has already is another module, and equal points of one device would join.
    fn tag(&mut self, id: &Identity, further: bool, points: &[Pin]) -> (String, bool, bool) {
        if !further {
            return (id.2.clone(), true, false);
        }
        let own: BTreeSet<String> = points.iter().filter(|p| !p.name.is_empty()).map(|p| p.name.clone()).collect();
        let known = self.points.entry(id.clone()).or_default();
        if known.is_disjoint(&own) {
            known.extend(own);
            return (id.2.clone(), self.main.insert(id.clone()), false);
        }
        let more = self.more.entry(id.clone()).or_default();
        if let Some((tag, points)) = more.iter_mut().find(|m| m.1.is_disjoint(&own)) {
            points.extend(own);
            return (tag.clone(), false, true);
        }
        let tag = format!("{}?{}", id.2, more.len() + 2);
        more.push((tag.clone(), own));
        (tag, true, true)
    }
}

#[derive(Default)]
struct Reader {
    out: Source,
    report: Vec<(LossKind, &'static str, Vec<String>)>,
    modules: Modules,
    /// The keys of the symbols by what they show.
    symbols: HashMap<String, String>,
    /// The pieces of each part a device has.
    pieces: BTreeMap<(String, String), BTreeSet<String>>,
    /// The pages of each terminal of a strip.
    terminals: BTreeMap<(String, String), Vec<String>>,
}

impl Reader {
    fn find(&mut self, kind: LossKind, text: &'static str, place: String) {
        match self.report.iter_mut().find(|r| r.1 == text) {
            Some(r) => r.2.push(place),
            None => self.report.push((kind, text, vec![place])),
        }
    }

    fn definition(&mut self, mut d: Definition) -> String {
        let shown = json!(d).to_string();
        if let Some(key) = self.symbols.get(&shown) {
            return key.clone();
        }
        let key = format!("acade_{}_{}", d.name.to_lowercase(), self.symbols.len() + 1);
        d.key.clone_from(&key);
        self.symbols.insert(shown, key.clone());
        self.out.definitions.insert(key.clone(), d);
        key
    }

    /// The part of a symbol. A device has it once, a strip once for each terminal.
    fn part(&mut self, i: &Insert, tag: &str, function: Function, label: &str, id: &str) -> Option<String> {
        let (maker, number) = (i.value("MFG"), i.value("CAT"));
        if number.is_empty() {
            return None;
        }
        let key = format!("{maker} {number}").trim().to_owned();
        let fields = [("number", key.as_str()), ("type_number", number), ("order_number", number), ("manufacturer", maker), ("description", i.value("CATDESC")), ("note", i.value("ASSYCODE"))];
        self.out.parts.entry(key.clone()).or_insert_with(|| Value::Object(fields.into_iter().filter(|f| !f.1.is_empty()).map(|(k, v)| (k.to_owned(), json!(v))).collect()));
        if tag.is_empty() {
            self.find(LossKind::Missing, "part at a symbol without a tag: at no device", key.clone());
        } else {
            let piece = match function {
                Function::Main => "device".to_owned(),
                Function::Terminal => format!("terminal {}", if label.is_empty() { id } else { label }),
                _ => id.to_owned(),
            };
            self.pieces.entry((tag.to_owned(), key.clone())).or_default().insert(piece);
        }
        Some(key)
    }

    /// Gives further symbols without a location the whole tag of their device, where there is one only.
    fn join_further_symbols(&mut self) {
        let own = |tag: &str| tag.rsplit('-').next().unwrap_or("").to_owned();
        let symbols = || self.out.pages.iter().flat_map(|p| p.placements.iter().map(move |s| (p, s))).filter(|(_, s)| !s.tag.is_empty());
        let main: BTreeSet<String> = symbols().filter(|(_, s)| s.main == Some(true)).map(|(_, s)| s.tag.clone()).collect();
        let mut by_own: HashMap<String, Vec<&String>> = HashMap::new();
        for tag in &main {
            by_own.entry(own(tag)).or_default().push(tag);
        }
        let located = |s: &Placement| s.values.contains_key("acade.INST") || s.values.contains_key("acade.LOC");
        let mut found: Vec<(LossKind, &'static str, String)> = Vec::new();
        let mut renamed: HashMap<String, String> = HashMap::new();
        for (page, s) in symbols().filter(|(_, s)| s.main == Some(false) && !main.contains(&s.tag)) {
            let place = format!("page {}: {}", page.name, s.tag);
            match by_own.get(&own(&s.tag)).map(Vec::as_slice) {
                _ if located(s) => found.push((LossKind::Ambiguous, "further symbol with a location at which its device has no main symbol: tag as it is drawn", place)),
                Some([one]) => {
                    renamed.insert(s.id.clone(), (*one).clone());
                }
                Some(_) => found.push((LossKind::Ambiguous, "further symbol whose device is at several locations: tag as it is drawn", place)),
                None => found.push((LossKind::Note, "further symbol without a main symbol in the project", place)),
            }
        }
        for s in self.out.pages.iter_mut().flat_map(|p| &mut p.placements) {
            if let Some(tag) = renamed.remove(&s.id) {
                // Its parts go with it.
                for (part, _) in &s.parts {
                    if let Some(pieces) = self.pieces.get_mut(&(s.tag.clone(), part.clone())) {
                        if pieces.remove(&s.id) {
                            self.pieces.entry((tag.clone(), part.clone())).or_default().insert(s.id.clone());
                        }
                    }
                }
                s.tag = tag;
            }
        }
        for (kind, text, place) in found {
            self.find(kind, text, place);
        }
    }

    fn finish(mut self) -> Source {
        self.join_further_symbols();
        for ((tag, part), pieces) in std::mem::take(&mut self.pieces) {
            if !pieces.is_empty() {
                self.out.devices.entry(tag).or_default().parts.push((part, json!(pieces.len())));
            }
        }
        for ((strip, number), pages) in std::mem::take(&mut self.terminals) {
            if pages.len() > 1 {
                let place = format!("{strip}:{number} (pages {})", pages.join(", "));
                self.find(LossKind::Ambiguous, "terminal drawn several times: each is a terminal of its own", place);
            }
        }
        let parts: String = self.out.parts.keys().map(|k| format!("{k} ")).collect();
        let texts: BTreeSet<String> = self.out.pages.iter().flat_map(|p| &p.texts).flat_map(|t| names::order_numbers(&t.text)).filter(|n| !parts.contains(n)).map(str::to_owned).collect();
        for number in texts {
            self.find(LossKind::Missing, "order number that is a text only: no part", number);
        }
        for (kind, text, places) in self.report {
            let mut seen = BTreeSet::new();
            let different: Vec<&str> = places.iter().map(String::as_str).filter(|p| seen.insert(*p)).collect();
            let mut place = different[..different.len().min(PLACES)].join("; ");
            if different.len() > PLACES {
                place.push_str("; …");
            }
            self.out.losses.push(Loss { kind, text: text.into(), count: places.len(), place });
        }
        self.out
    }

    /// The lines of the project description, and where the title blocks say something else.
    fn description(&mut self, files: &HashMap<String, Vec<u8>>, path: &str, text: &str, encoded: &Encoded, pages: &[(String, Drawing)]) {
        let stem = path.rsplit(['/', '\\']).next().and_then(|n| n.rsplit_once('.')).map_or("", |n| n.0).to_owned();
        let values = project::values(text);
        let titles = project::beside(files, path, &[format!("{stem}_wdtitle.wdl"), format!("{stem}.wdl"), "default_wdtitle.wdl".into()]).map(|f| project::titles(&encoded.text(f.1))).unwrap_or_default();
        for (n, value) in &values {
            self.out.info.insert(format!("acade.LINE{n}"), value.clone());
            if let Some(title) = titles.get(n) {
                self.out.info.insert(format!("acade.LINE{n}.title"), title.clone());
            }
        }
        let Some((_, block)) = project::beside(files, path, &[format!("{stem}.wdt"), "default.wdt".into()]) else { return };
        let blocks = project::title_block(&encoded.text(block));
        for (page, drawing) in pages {
            for i in &drawing.inserts {
                let name = i.block.to_uppercase();
                for (attribute, line) in blocks.iter().filter(|b| b.0.iter().any(|p| names::fits(p, &name))).flat_map(|b| &b.1) {
                    let shown = i.value(attribute);
                    if let Some(value) = values.get(line).filter(|v| !shown.is_empty() && v.as_str() != shown) {
                        self.find(LossKind::Different, "title block that does not say what the project says: kept as it is drawn", format!("{page}: {shown} / {value}"));
                    }
                }
            }
        }
    }
}

fn title(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |n| n.0)
}

fn ends_with(path: &str, end: &str) -> bool {
    path.to_lowercase().ends_with(end)
}

/// Whether one of the drawings has settings of AutoCAD Electrical.
pub fn is_project(files: &[(String, Vec<u8>)]) -> bool {
    files.iter().any(|(path, _)| ends_with(path, ".wdp")) || files.iter().filter(|(path, _)| ends_with(path, ".dwg")).any(|(_, data)| Drawing::read(data).is_ok_and(|d| d.settings.is_some()))
}

/// Reads the files of a project folder. `name`: that of the project.
pub fn read(files: Vec<(String, Vec<u8>)>, name: &str) -> Result<Source, String> {
    let files: HashMap<String, Vec<u8>> = files.into_iter().collect();
    let mut r = Reader::default();
    r.out.name = name.to_owned();
    r.out.format = "acade".to_owned();
    let mut projects: Vec<&String> = files.keys().filter(|p| ends_with(p, ".wdp")).collect();
    projects.sort();
    if projects.len() > 1 {
        r.find(LossKind::Different, "several project files: order and descriptions of the pages are those of the first", projects.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(", "));
    }
    let mut paths: Vec<String> = files.keys().filter(|p| ends_with(p, ".dwg")).cloned().collect();
    paths.sort_by_key(|p| natural(p));
    let project = projects.first().map(|p| (p.as_str(), files[*p].as_slice()));
    let entries = |text: &str| project::drawings(text);
    let unknown = Encoded::find(&[], &[]);
    let first = project.map(|p| entries(&unknown.text(p.1))).unwrap_or_default();
    let found = project.map(|p| project::assign(p.0, &first, &paths)).unwrap_or_default();
    let mut order: Vec<String> = Vec::new();
    for (entry, file) in first.iter().zip(&found) {
        match file {
            Ok(file) if !order.contains(file) => order.push(file.clone()),
            Ok(_) => {}
            Err(_) => r.find(LossKind::Missing, if paths.iter().any(|p| title(p).eq_ignore_ascii_case(title(&entry.path))) { "drawing of the project file that fits several files: its description and place are not known" } else { "drawing of the project file that is not in the archive" }, entry.path.clone()),
        }
    }
    let named = order.len();
    order.extend(paths.into_iter().filter(|p| !order.contains(p)).collect::<Vec<_>>());
    if order.is_empty() {
        return Err(tr("the archive holds no drawing (.dwg)").into());
    }
    let mut pages: Vec<(String, Drawing)> = Vec::new();
    let mut failed = Vec::new();
    for (k, path) in order.iter().enumerate() {
        match Drawing::read(&files[path]) {
            Ok(d) if k < named || d.settings.is_some() || d.inserts.iter().any(|i| !i.value("TAG1").is_empty() || !i.value("TAGSTRIP").is_empty()) => pages.push((path.clone(), d)),
            Ok(_) => r.find(LossKind::Note, "drawing outside the project file without a device: no page", path.clone()),
            Err(e) => failed.push(format!("{path}: {e}")),
        }
    }
    if pages.is_empty() {
        return Err(tr_fmt!("no drawing can be read: {}", failed.join("; ")));
    }
    for f in failed {
        r.find(LossKind::Missing, "drawing that cannot be read: its page is missing", f);
    }
    let mut descriptions: HashMap<&str, Entry> = HashMap::new();
    if let Some((path, data)) = project {
        let encoded = Encoded::find(data, &pages.iter().map(|p| &p.1).collect::<Vec<_>>());
        if encoded.open {
            r.find(LossKind::Ambiguous, "encoding of the project file that no text of the drawings confirms: check the descriptions", path.to_owned());
        }
        let text = encoded.text(data);
        for (entry, file) in entries(&text).into_iter().zip(&found) {
            if let Ok(file) = file {
                descriptions.insert(file, entry);
            }
        }
        r.description(&files, path, &text, &encoded, &pages);
    }
    for (_, d) in &pages {
        for i in &d.inserts {
            if let Some((tag, false)) = sheet::other_tag(i) {
                let id = sheet::identity(i, &tag);
                r.modules.points.entry(id.clone()).or_default().extend(i.points().into_iter().map(|p| p.name).filter(|n| !n.is_empty()));
                r.modules.main.insert(id);
            }
        }
    }
    for (path, d) in &pages {
        if d.wire_layers.is_none() {
            r.find(LossKind::Ambiguous, "drawing that does not name the layers of its wires (block WD_M): its lines are graphics", path.clone());
        }
        sheet::read(&mut r, title(path), descriptions.get(path.as_str()).map_or(&[], |e| &e.description), d);
    }
    if let Some((path, data)) = project.and_then(|(path, _)| project::beside(&files, path, &[format!("{}_cat.mdb", title(path))])) {
        match catalogue::read(data) {
            Ok(rows) => {
                let mut parts = std::mem::take(&mut r.out.parts);
                for (number, part) in &mut parts {
                    match catalogue::complete(part, &rows) {
                        None => r.find(LossKind::Note, "part that is not in the catalogue of the project", number.clone()),
                        Some(n) if n > 1 => r.find(LossKind::Ambiguous, "part that is several times in the catalogue of the project: only what they agree on", number.clone()),
                        Some(_) => {}
                    }
                }
                r.out.parts = parts;
            }
            Err(e) => r.find(LossKind::Missing, "catalogue of the project that cannot be read: parts without its values", format!("{path}: {e}")),
        }
    }
    Ok(r.finish())
}
