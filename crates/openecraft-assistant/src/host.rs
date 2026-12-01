//! The tools a host offers AI agents: the command line and its MCP server on a project
//! file, the editor on the open project. A host lists every tool it has; an agent sees
//! the core tools ([`CORE`]) and reaches the others through the meta tools
//! `find_tools`, `describe_tool` and `call_tool`, since the list of all of them is too
//! long for its context. Texts for agents are English.

use openecraft_api::output::{self, NoFiles};
use openecraft_api::params::{self, optional, param, Args, Kind, Param};
use openecraft_api::{Effect, Origin, Plugins};
use openecraft_core::model::Project;
use serde_json::{json, Map, Value};

/// What the tools of a project draw and how: the same for every host.
macro_rules! drawing {
    () => {
        "Pages are A3 (420 x 297 mm, y downwards, 10 columns, 6 rows); positions snap to a 4 mm grid. Use \
list_symbols for symbol keys and connection points, get_page for positions and item ids, connect to draw wires \
between connection points (TAG:PIN, e.g. -K1:A1), check to find errors and report / export for the results. Device \
tags follow IEC 81346 (-K1 contactor, -S1 switch, -X1 terminal strip). Cables: add_cable_definition draws a line \
across wires, which become cores of the cable it names (created when new); apply_cable_part takes type and cores \
from a cable part, set_cable sets length and description. Parts come from the project, the built-in catalog or the \
parts server (parts_search, parts_get; without a server they search the project and the built-in catalog)."
    };
}

pub const INSTRUCTIONS: &str = concat!(
    "OpenECraft is an electrical CAE (schematic) editor. Open or create a project first (open_project, new_project); \
the tools change it in memory until save_project writes it, undo / redo revert single tool calls. ",
    drawing!()
);

/// The instructions of the assistant in the editor.
pub const EDITOR_INSTRUCTIONS: &str = concat!(
    "You are the AI assistant of OpenECraft, an electrical CAE (schematic) editor. The user has a project open in \
the editor and sees every change of the tools at once; get_selection tells which page the user looks at and what is \
selected there, show_items shows pages and items to the user. ",
    drawing!()
);

/// The tools offered by default: what an agent needs to draw, check and export
/// schematics. The others stay reachable through the meta tools.
pub const CORE: &[&str] = &[
    "new_project", "list_project_templates", "template_values", "open_project", "import_project", "save_project", "convert_project", "list_examples", "project_info", "set_project_info", "undo", "redo",
    "list_pages", "get_page", "add_page", "set_page", "renumber_pages",
    "list_symbols", "place_symbol", "place_part", "update_symbol", "move_items", "delete_items",
    "add_wire", "connect", "route", "update_wire", "add_text", "list_potentials", "set_wire_colors", "set_wire_numbering", "renumber_wires",
    "list_devices", "assign_part", "parts_search", "parts_get",
    "list_cables", "add_cable", "set_cable", "rename_cable", "list_cable_parts", "add_cable_definition", "apply_cable_part",
    "table_get", "table_set", "check", "list_reports", "report", "list_exports", "export",
];

/// Tools of the host itself that reach the tools not offered.
pub const META: [(&str, &str, &[Param], Effect); 3] = [
    (
        "find_tools",
        "Finds the tools beyond those offered (panel layout in 3D, PLC, terminals, harnesses, fluid power, buildings, \
parts server, imports, revisions and more): without a query the names of all tools, with one the tools whose name or \
description has every word, with their description",
        &[optional("query", Kind::Str, "Words in the name or description of the tool")],
        Effect::Read,
    ),
    ("describe_tool", "Shows the description and the parameters (JSON schema) of any tool", &[param("name", Kind::Str, "Name of the tool")], Effect::Read),
    (
        "call_tool",
        "Calls any tool by its name, also one not offered in the list of tools; the result is that of the tool",
        &[param("name", Kind::Str, "Name of the tool"), optional("arguments", Kind::Object, "Parameters of the tool")],
        Effect::Change,
    ),
];

/// A tool as a host offers it.
#[derive(Clone, Debug)]
pub struct ToolInfo {
    pub name: String,
    /// English, for agents.
    pub help: String,
    pub params: Vec<Param>,
    pub effect: Effect,
    /// It reaches beyond the project and its files: a server, the program of a plugin.
    pub open_world: bool,
}

impl ToolInfo {
    pub fn schema(&self) -> Value {
        params::schema(&self.params)
    }

    /// The tool as MCP lists it. The title and the annotations tell the client what to
    /// show and when to ask its user.
    pub fn describe(&self) -> Value {
        let title = openecraft_api::title(&self.name);
        json!({
            "name": self.name,
            "title": title,
            "description": self.help,
            "inputSchema": self.schema(),
            "annotations": { "title": title, "readOnlyHint": self.effect == Effect::Read, "destructiveHint": self.effect == Effect::Change, "openWorldHint": self.open_world },
        })
    }
}

fn meta_info((name, help, params, effect): &(&str, &str, &[Param], Effect)) -> ToolInfo {
    // call_tool reaches every tool, also those that ask a server.
    ToolInfo { name: name.to_string(), help: help.to_string(), params: params.to_vec(), effect: *effect, open_world: *name == "call_tool" }
}

/// What the tools work on.
pub trait Host {
    /// Every tool of the host.
    fn tools(&self) -> Vec<ToolInfo>;

    /// Runs a tool. Changes of the project are the host's to record (undo).
    fn call(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, String>;

    /// What a call does; by default what its tool may do.
    fn effect(&self, name: &str, _args: &Map<String, Value>) -> Option<Effect> {
        self.tools().into_iter().find(|t| t.name == name).map(|t| t.effect)
    }

    /// What an agent should know about the host.
    fn instructions(&self) -> String {
        INSTRUCTIONS.to_string()
    }

    /// The prompts of the plugins (`openecraft_api::output::prompts_json`).
    fn prompts(&self) -> Value {
        Value::Array(Vec::new())
    }

    /// The text of a prompt.
    fn prompt(&self, name: &str, _args: &Map<String, Value>) -> Result<String, String> {
        Err(format!("unknown prompt: {name}"))
    }
}

/// The tools listed to an agent: names or prefixes ending in `*`, `core` for [`CORE`],
/// `*` (or nothing) for all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub patterns: Vec<String>,
}

impl Offer {
    pub fn new(patterns: Vec<String>) -> Offer {
        Offer { patterns }
    }

    pub fn core() -> Offer {
        Offer { patterns: vec!["core".into()] }
    }

    /// Every tool is listed, so that no meta tools are needed.
    pub fn all(&self) -> bool {
        self.patterns.is_empty() || self.patterns.iter().any(|p| p == "*")
    }

    pub fn offers(&self, name: &str) -> bool {
        self.patterns.is_empty()
            || self.patterns.iter().any(|p| match p.strip_suffix('*') {
                Some(prefix) => name.starts_with(prefix),
                None if p == "core" => CORE.contains(&name),
                None => p == name,
            })
    }
}

/// The offered tools of the host, followed by the meta tools when not all are offered.
pub fn listed(host: &dyn Host, offer: &Offer) -> Vec<ToolInfo> {
    let mut list: Vec<ToolInfo> = host.tools().into_iter().filter(|t| offer.offers(&t.name)).collect();
    if !offer.all() {
        list.extend(META.iter().map(meta_info));
    }
    list
}

/// Whether `name` is a meta tool of a host with this offer.
pub fn is_meta(offer: &Offer, name: &str) -> bool {
    !offer.all() && META.iter().any(|(m, ..)| *m == name)
}

/// The tool a call runs: `call_tool` runs the tool it names.
pub fn target(name: &str, args: &Map<String, Value>) -> Result<(String, Map<String, Value>), String> {
    if name != "call_tool" {
        return Ok((name.to_string(), args.clone()));
    }
    let inner = args.get("name").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let inner_args = match args.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => return Err("arguments must be an object".into()),
    };
    Ok((inner.to_string(), inner_args))
}

/// `find_tools` and `describe_tool`; `None` for other tools.
pub fn meta(host: &dyn Host, offer: &Offer, name: &str, args: &Map<String, Value>) -> Option<Result<Value, String>> {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    match name {
        "find_tools" => {
            let words: Vec<String> = text("query").split_whitespace().map(|w| w.to_lowercase().replace('_', " ")).collect();
            let tools = host.tools();
            if words.is_empty() {
                let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
                return Some(Ok(json!({ "total": names.len(), "tools": names })));
            }
            let hits: Vec<Value> = tools
                .iter()
                .filter(|t| {
                    let hay = format!("{} {}", t.name, t.help).to_lowercase().replace('_', " ");
                    words.iter().all(|w| hay.contains(w.as_str()))
                })
                .map(|t| json!({ "name": t.name, "description": t.help, "offered": offer.offers(&t.name) }))
                .collect();
            Some(Ok(json!({ "total": hits.len(), "tools": hits })))
        }
        "describe_tool" => {
            let tool = text("name");
            Some(host.tools().into_iter().find(|t| t.name == tool).map(|t| t.describe()).ok_or_else(|| format!("unknown tool: {tool}")))
        }
        _ => None,
    }
}

/// The tools of an open project: the commands of the plugins and the project check,
/// reports, exports and prompts (`openecraft_api::output`), whose files it does not
/// write. The editor adds its own tools around it.
pub struct ProjectHost<'a> {
    pub plugins: &'a Plugins,
    pub prj: &'a mut Project,
    /// A tool changed the project.
    pub changed: bool,
}

impl<'a> ProjectHost<'a> {
    pub fn new(plugins: &'a Plugins, prj: &'a mut Project) -> ProjectHost<'a> {
        ProjectHost { plugins, prj, changed: false }
    }
}

impl Host for ProjectHost<'_> {
    fn tools(&self) -> Vec<ToolInfo> {
        let external: Vec<&str> = self.plugins.list().iter().filter(|l| l.origin != Origin::BuiltIn).flat_map(|l| l.registry.commands.iter().map(|c| c.name.as_str())).collect();
        let outputs = output::TOOLS.iter().map(|t| ToolInfo { name: t.name.into(), help: t.help.into(), params: t.params.to_vec(), effect: t.effect, open_world: false });
        let commands = self.plugins.commands().map(|c| ToolInfo { name: c.name.clone(), help: c.help.to_string(), params: c.params.clone(), effect: c.effect, open_world: external.contains(&c.name.as_str()) });
        outputs.chain(commands).collect()
    }

    fn effect(&self, name: &str, args: &Map<String, Value>) -> Option<Effect> {
        match output::find(name) {
            Some(t) => Some(output::effect_of(t, args)),
            None => self.plugins.command(name).map(|c| c.effect),
        }
    }

    fn call(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
        if let Some(t) = output::find(name) {
            params::check(t.params, args)?;
            let changes = output::effect_of(t, args) != Effect::Read;
            let before = changes.then(|| self.prj.clone());
            let result = (t.run)(self.plugins, Some(&mut *self.prj), &Args(args), &mut NoFiles);
            match (&result, before) {
                (Err(_), Some(before)) => *self.prj = before,
                (Ok(_), Some(_)) => self.changed = true,
                _ => {}
            }
            return result;
        }
        let command = self.plugins.command(name).ok_or_else(|| format!("unknown tool: {name}"))?;
        let result = self.plugins.run(command, self.prj, args);
        if result.is_ok() && command.effect != Effect::Read {
            self.changed = true;
        }
        result
    }

    fn prompts(&self) -> Value {
        output::prompts_json(self.plugins)
    }

    fn prompt(&self, name: &str, args: &Map<String, Value>) -> Result<String, String> {
        output::prompt_text(self.plugins, self.prj, name, args)
    }
}

/// Tools of the editor around those of the project: what the user looks at.
const EDITOR_TOOLS: [(&str, &str, &[Param]); 2] = [
    ("get_selection", "The page the user looks at in the editor and the items selected on it (ids, symbols, device tags)", &[]),
    (
        "show_items",
        "Shows a page in the editor and selects items on it, so that the user sees them",
        &[param("page", Kind::Str, "Page as list_pages names it (full name or name)"), optional("ids", Kind::Ids, "Items to select (ids of get_page)")],
    ),
];

/// The tools offered by the assistant of the editor.
pub fn editor_offer() -> Offer {
    Offer::new(["core", "get_selection", "show_items"].map(String::from).to_vec())
}

/// The tools of the open project in the editor: those of [`ProjectHost`] and what the
/// user looks at. Pages and items to show are left in `show` for the editor.
pub struct EditorHost<'a> {
    pub project: ProjectHost<'a>,
    /// The page shown.
    pub page: usize,
    pub selection: Vec<u64>,
    /// Page and items to show and select.
    pub show: Option<(usize, Vec<u64>)>,
}

impl<'a> EditorHost<'a> {
    pub fn new(plugins: &'a Plugins, prj: &'a mut Project, page: usize, selection: Vec<u64>) -> EditorHost<'a> {
        EditorHost { project: ProjectHost::new(plugins, prj), page, selection, show: None }
    }
}

/// The page `page` and the items `ids` on it, as the model reads them.
pub fn selection_json(prj: &Project, page: usize, ids: &[u64]) -> Value {
    let Some(pg) = prj.pages.get(page) else { return json!({ "page": Value::Null }) };
    let items: Vec<Value> = ids
        .iter()
        .map(|id| match pg.symbols.iter().find(|s| s.id == *id) {
            Some(s) => json!({ "id": id, "kind": "symbol", "symbol": s.sym, "tag": s.tag, "label": s.label }),
            None if pg.wires.iter().any(|w| w.id == *id) => json!({ "id": id, "kind": "wire" }),
            None if pg.texts.iter().any(|t| t.id == *id) => json!({ "id": id, "kind": "text" }),
            None => json!({ "id": id }),
        })
        .collect();
    json!({ "page": openecraft_core::structure::page_full_name(pg), "description": pg.description, "selected": items })
}

impl Host for EditorHost<'_> {
    fn tools(&self) -> Vec<ToolInfo> {
        let editor = EDITOR_TOOLS.iter().map(|(name, help, params)| ToolInfo { name: name.to_string(), help: help.to_string(), params: params.to_vec(), effect: Effect::Read, open_world: false });
        self.project.tools().into_iter().chain(editor).collect()
    }

    fn effect(&self, name: &str, args: &Map<String, Value>) -> Option<Effect> {
        if EDITOR_TOOLS.iter().any(|(n, ..)| *n == name) {
            return Some(Effect::Read);
        }
        self.project.effect(name, args)
    }

    fn call(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
        match name {
            "get_selection" => Ok(selection_json(self.project.prj, self.page, &self.selection)),
            "show_items" => {
                params::check(EDITOR_TOOLS[1].2, args)?;
                let a = Args(args);
                let page = openecraft_api::builtin::common::page_index(self.project.prj, a.req("page"))?;
                let ids = a.ids("ids");
                let result = selection_json(self.project.prj, page, &ids);
                self.show = Some((page, ids));
                Ok(result)
            }
            _ => self.project.call(name, args),
        }
    }

    fn instructions(&self) -> String {
        EDITOR_INSTRUCTIONS.to_string()
    }

    fn prompts(&self) -> Value {
        self.project.prompts()
    }

    fn prompt(&self, name: &str, args: &Map<String, Value>) -> Result<String, String> {
        self.project.prompt(name, args)
    }
}

/// Numbers of the project are `f32`: as JSON they would show the binary noise of the
/// conversion (`41.79999923706055`). Numbers that are exactly an `f32` are written
/// as the shortest decimal of that `f32` (`41.8`); other numbers stay as they are.
pub fn tidy(value: &mut Value) {
    match value {
        Value::Number(n) if n.is_f64() => {
            if let Some(f) = n.as_f64().filter(|f| f.is_finite() && (*f as f32) as f64 == *f) {
                if let Some(short) = format!("{}", f as f32).parse::<f64>().ok().and_then(serde_json::Number::from_f64) {
                    *n = short;
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(tidy),
        Value::Object(map) => map.values_mut().for_each(tidy),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
