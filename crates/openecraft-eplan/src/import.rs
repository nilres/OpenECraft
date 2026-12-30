//! A project backup as the content of a project, for [`openecraft_import`].

mod cables;
mod connections;
pub(crate) mod data;
pub(crate) mod drawing;
mod exported;
mod functions;
mod panels;
mod parts;
mod points;
mod potentials;
mod shown;
pub(crate) mod symbols;
mod terminals;
mod texts;
#[cfg(test)]
mod tests;
pub(crate) mod union;

use crate::archive::Files;
use crate::autoconnect;
use crate::definitions::Definitions;
use crate::graphics::{Form, Graphics};
use crate::plc::Plc;
use crate::project::{End, EndKind, Function, Page, Project, Props};
use crate::report::Report;
use crate::settings;
use crate::symbols::Libraries;
use openecraft_import::model::{LossKind, Node, Source};
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Height of a sheet without a frame that says it.
const A3: f64 = 297.0;
/// Type of a page with the layout of an enclosure.
const LAYOUT: i64 = 8;
/// User properties of pages: the frame.
const FRAME: u16 = 11016;
/// Property of the project: the number of the license, never taken over.
const LICENSE: i64 = 10185;
const TEXTS: u16 = 0xEA6B;
const TAG: u16 = 0xEAF6;

/// The content of a project backup.
pub fn read(bytes: &[u8], name: &str) -> Result<Source, String> {
    let files = Files::read(bytes)?;
    let folder = files.project_folder()?;
    let mut project = Project::read(&files, folder);
    let definitions = Definitions::read(&files, folder);
    let mut libraries = Libraries::read(&files, folder);
    match files.export() {
        Some(export) => libraries.assign_names(&export.libraries),
        None => libraries.assign(project.functions.iter().map(|(_, f)| (f.symbol, f.definition))),
    }
    let version = project.info.get("10043").cloned().unwrap_or_default();
    let graphics = Graphics::read(&files, folder, Some(&libraries), project.language.as_deref(), &version);
    let found = files.export().map(|_| autoconnect::connections(&project, &graphics.instances, &libraries));
    let jumpers = files.export().map(|_| exported::jumpers(&project)).unwrap_or_default();
    if let Some(found) = &found {
        project.connections = found.connections.iter().chain(&jumpers.connections).enumerate().map(|(i, c)| (i as u32 + 1, c.clone())).collect();
        project.part_refs = exported::part_references(&project);
    }
    let mut import = Import::new(&project, &definitions, &libraries, &graphics, settings::read(&files, folder));
    import.out.name = Some(import.info(10011)).and_then(|t| t.lines().next().map(String::from)).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| name.to_string());
    import.run();
    if let (Some(export), Some(found)) = (files.export(), found) {
        import.out.format = "epj".into();
        import.exported(export, &found, &jumpers);
    }
    Ok(import.finish())
}

/// A conductor: its cable, its name there, cross-section and color. The first two are empty for a single wire.
#[derive(Clone, Debug, Default)]
struct Core {
    cable: String,
    name: String,
    section: String,
    color: String,
}

struct Import<'a> {
    project: &'a Project,
    definitions: &'a Definitions,
    libraries: &'a Libraries<'a>,
    graphics: &'a Graphics<'a>,
    plc: Plc<'a>,
    settings: BTreeMap<String, String>,
    out: Source,
    report: Report,
    /// The frames by their names.
    frames: RefCell<HashMap<String, Option<Form>>>,
    /// The sheet of each page.
    sheets: HashMap<u32, usize>,
    /// The key of a definition by what it is made of.
    keys: HashMap<String, String>,
    /// Connection points of the functions the connections end at, with their names in the texts of these.
    connected: HashMap<u32, BTreeMap<usize, Vec<&'a str>>>,
    /// The connection point of the symbol another one of a terminal is shown at.
    redirected: HashMap<(u32, usize), usize>,
    /// Names of connection points without one: see [`Import::unnamed`].
    unnamed: HashMap<&'a str, HashMap<(u32, usize), String>>,
    /// Functions by their tag.
    by_tag: HashMap<&'a str, Vec<u32>>,
    /// Functions on sheets that may be the same one.
    same: HashMap<shown::Same<'a>, Vec<u32>>,
    /// The key of a terminal on an upper level whose number others have too.
    terminal_keys: HashMap<u32, String>,
    cores: HashMap<u32, Core>,
    /// How many connections name a conductor.
    users: HashMap<u32, usize>,
    /// Texts of the ends at functions, with the index of the connection point.
    plug_texts: HashMap<u32, Vec<(usize, &'a str)>>,
    /// Pieces of connections that end at objects without a function, with their conductor.
    pieces: Vec<(u32, [End; 2], Option<u32>)>,
    /// The sheet and the index of the placement of each function and interruption.
    placed: HashMap<String, (usize, usize)>,
}

impl<'a> Import<'a> {
    fn new(project: &'a Project, definitions: &'a Definitions, libraries: &'a Libraries<'a>, graphics: &'a Graphics<'a>, settings: BTreeMap<String, String>) -> Import<'a> {
        let mut connected: HashMap<u32, BTreeMap<usize, Vec<&str>>> = HashMap::new();
        let mut users: HashMap<u32, usize> = HashMap::new();
        let mut plug_texts: HashMap<u32, Vec<(usize, &str)>> = HashMap::new();
        for (_, c) in project.connections.iter().filter(|(_, c)| c.readable) {
            cables::conductors(c).into_iter().for_each(|a| *users.entry(a).or_default() += 1);
            for (end, text) in c.ends.iter().zip(&c.texts) {
                let Some(End { kind: EndKind::Function, id, pin }) = *end else { continue };
                let Ok(pin) = usize::try_from(pin) else { continue };
                plug_texts.entry(id).or_default().extend(text.as_deref().map(|t| (pin, t.trim())));
                let names = connected.entry(id).or_default().entry(pin).or_default();
                names.extend(text.as_deref().and_then(|t| t.rsplit_once(':')).map(|t| t.1.trim()).filter(|n| !n.is_empty()));
            }
        }
        let mut by_tag: HashMap<&str, Vec<u32>> = HashMap::new();
        for (id, f) in project.functions.iter().filter(|(_, f)| f.readable) {
            by_tag.entry(f.tag.as_str()).or_default().push(id);
        }
        Import {
            project,
            definitions,
            libraries,
            graphics,
            plc: Plc::new(project, definitions),
            settings,
            out: Source { format: "zw1".into(), drawn_targets: true, ..Default::default() },
            report: Report::default(),
            frames: Default::default(),
            sheets: HashMap::new(),
            keys: HashMap::new(),
            connected,
            redirected: HashMap::new(),
            unnamed: HashMap::new(),
            by_tag,
            same: shown::same_functions(project),
            terminal_keys: HashMap::new(),
            cores: HashMap::new(),
            users,
            plug_texts,
            pieces: Vec::new(),
            placed: HashMap::new(),
        }
    }

    fn run(&mut self) {
        self.sheets();
        self.functions();
        self.terminals();
        self.points();
        self.same_nets();
        self.cables();
        self.connections();
        self.potentials();
        self.chains();
        self.parts();
        self.shown_again();
        self.panels();
        self.drawing();
        self.texts();
        self.data();
    }

    fn finish(mut self) -> Source {
        self.out.losses = self.report.losses();
        self.out
    }

    fn find(&mut self, kind: LossKind, text: &str, place: impl Into<String>) {
        self.find_some(kind, text, 1, place);
    }

    fn find_some(&mut self, kind: LossKind, text: &str, count: usize, place: impl Into<String>) {
        self.report.find_some(kind, text, count, place);
    }

    /// A property of the project in its language.
    fn info(&self, id: u16) -> String {
        self.project.info.get(&id.to_string()).map(|t| self.project.text(t)).unwrap_or_default()
    }

    fn page_props(&self, page: u32) -> &'a [crate::eod::Prop] {
        self.project.tables.get("Page").and_then(|t| t.get(page)?.props.as_deref()).unwrap_or_default()
    }

    fn function_props(&self, function: u32) -> &'a [crate::eod::Prop] {
        self.project.tables.get("Function").and_then(|t| t.get(function)?.props.as_deref()).unwrap_or_default()
    }

    /// The name of the frame of a page: its own or that of the project.
    fn frame_name(&self, page: u32) -> String {
        let own = self.page_props(page).fields(TEXTS).text(FRAME).to_string();
        if own.is_empty() { self.settings.get("TrDMProject.Frame").cloned().unwrap_or_default() } else { own }
    }

    fn with_frame<T>(&self, name: &str, f: impl FnOnce(&Form) -> T) -> Option<T> {
        let mut frames = self.frames.borrow_mut();
        let frame = frames.entry(name.to_string()).or_insert_with(|| self.graphics.frame(name).filter(|_| !name.is_empty()));
        frame.as_ref().map(f)
    }

    fn sheet_height(&self, page: Option<u32>) -> f64 {
        page.and_then(|p| self.with_frame(&self.frame_name(p), |f| f.size)?).map_or(A3, |s| s.1)
    }

    /// The place on the sheet, y down, of a place on a page.
    fn on_sheet(&self, at: (f64, f64), page: Option<u32>) -> (f64, f64) {
        (r2(at.0), r2(self.sheet_height(page) - at.1))
    }

    /// The pages in the order of the program: by the rank of the parts of their names.
    fn sheets(&mut self) {
        let rank = |level: i64, value: &str| -> Rank {
            if value.is_empty() {
                return (f64::NEG_INFINITY, Vec::new());
            }
            let stated = self.project.structures.get(&(level, value.to_string())).and_then(|s| s.rank);
            (stated.unwrap_or(f64::INFINITY), natural(value))
        };
        let mut pages: Vec<(Vec<Rank>, u32, &Page)> = self.project.pages.iter().map(|(id, p)| {
            let mut key: Vec<_> = [1100, 1101, 1200, 1201].into_iter().zip(&p.levels).map(|(n, l)| rank(n, l)).collect();
            key.push((0.0, natural(&p.number)));
            (key, id, p)
        }).collect();
        pages.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut names = BTreeSet::new();
        for (_, id, p) in pages {
            let mut sheet = openecraft_import::model::Page {
                name: p.number.clone(),
                title: p.title.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "),
                kind: json!(if p.kind == Some(LAYOUT) { "Graphic" } else { "Schematic" }),
                function: p.plant.clone(),
                location: p.location.clone(),
                document: p.document.clone(),
                ..Default::default()
            };
            let name = sheet.full_name();
            while !names.insert(sheet.full_name()) {
                sheet.name.push('\'');
            }
            if sheet.full_name() != name {
                self.find(LossKind::Different, "sheet with the name of another one, renamed", format!("{name} -> {}", sheet.full_name()));
            }
            if p.unnamed {
                self.find(LossKind::Missing, "sheet whose name and title the file does not have", sheet.full_name());
            }
            if let Some(scale) = &p.odd_scale {
                self.find(LossKind::Different, "scale of a sheet that is no number, taken as 1:1", format!("{name}: {scale}"));
            }
            self.sheets.insert(id, self.out.pages.len());
            self.out.pages.push(sheet);
        }
        let left_out = self.project.pages_left_out.len();
        self.find_some(LossKind::Missing, "sheet that is not readable", left_out, "");
    }

    fn sheet_name(&self, page: Option<u32>) -> String {
        page.and_then(|p| self.sheets.get(&p)).map(|&i| self.out.pages[i].full_name()).unwrap_or_default()
    }

    /// The connection point an end of a connection stands for; `None` for an object that is no function or point.
    fn node(&self, e: End) -> Option<Node> {
        let pin = usize::try_from(e.pin).ok()?;
        match e.kind {
            EndKind::Function => Some((format!("F{}", e.id), self.redirected.get(&(e.id, pin)).copied().unwrap_or(pin))),
            EndKind::Interruption => Some((format!("I{}", e.id), 0)),
            EndKind::Potential => Some((format!("P{}", e.id), 0)),
            EndKind::Other(_) | EndKind::Unknown => None,
        }
    }

    /// Where a function is, for a report.
    fn place(&self, f: &Function) -> String {
        let name = if f.terminal.name.is_empty() { f.pins.iter().find(|n| !n.is_empty()).cloned().unwrap_or_default() } else { f.terminal.name.clone() };
        let tag = if f.tag.is_empty() { "?" } else { f.tag.as_str() };
        let sheet = self.sheet_name(f.page);
        let device = if name.is_empty() { tag.to_string() } else { format!("{tag}:{name}") };
        if sheet.is_empty() { device } else { format!("{device} ({sheet})") }
    }
}

/// To a hundredth of a millimetre.
pub(crate) fn r2(v: f64) -> f64 {
    format!("{v:.2}").parse::<f64>().unwrap_or(v) + 0.0
}

pub(crate) type Natural = Vec<(u8, usize, String)>;
/// What the parts of the name of a page are sorted by.
type Rank = (f64, Natural);

/// Sorts numbers in a text by their value.
pub(crate) fn natural(text: &str) -> Natural {
    let mut out: Natural = Vec::new();
    let mut digits = None;
    for c in text.chars() {
        if digits != Some(c.is_ascii_digit()) {
            digits = Some(c.is_ascii_digit());
            out.push((u8::from(!c.is_ascii_digit()), 0, String::new()));
        }
        if let Some(last) = out.last_mut() {
            last.2.extend(c.to_lowercase());
        }
    }
    for (_, length, text) in out.iter_mut().filter(|p| p.0 == 0) {
        *text = text.trim_start_matches('0').to_string();
        *length = text.len();
    }
    out
}

/// Whether a function is shown again: single-line, as a pair of contacts or in an overview.
fn is_representation(f: &Function) -> bool {
    matches!(f.symbol.library, Some(2..=4))
}
