use super::*;
use openecraft_core::sample::demo_project;
use std::path::Path;

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn the_offer_lists_core_tools_and_the_meta_tools() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let host = ProjectHost::new(&plugins, &mut prj);
    let listed = listed(&host, &Offer::core());
    let names: Vec<&str> = listed.iter().map(|t| t.name.as_str()).collect();
    assert!(names.contains(&"place_symbol") && names.contains(&"check") && names.contains(&"call_tool"));
    assert!(!names.contains(&"routing_rules"), "not a core tool");
    assert!(listed.len() < host.tools().len());
    let all = super::listed(&host, &Offer::new(vec!["*".into()]));
    assert_eq!(all.len(), host.tools().len(), "all tools need no meta tools");
    assert!(Offer::new(vec!["parts_*".into()]).offers("parts_get"));
    assert!(!Offer::new(vec!["parts_*".into()]).offers("check"));
}

#[test]
fn meta_tools_find_describe_and_name_their_target() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let host = ProjectHost::new(&plugins, &mut prj);
    let offer = Offer::core();
    let found = meta(&host, &offer, "find_tools", &args(json!({ "query": "routing rules" }))).unwrap().unwrap();
    assert!(found["tools"].as_array().unwrap().iter().any(|t| t["name"] == "routing_rules" && t["offered"] == false));
    let described = meta(&host, &offer, "describe_tool", &args(json!({ "name": "place_symbol" }))).unwrap().unwrap();
    assert_eq!(described["inputSchema"]["type"], "object");
    assert_eq!(described["annotations"]["readOnlyHint"], false);
    assert!(meta(&host, &offer, "describe_tool", &args(json!({ "name": "fly" }))).unwrap().is_err());
    assert!(meta(&host, &offer, "place_symbol", &Map::new()).is_none());
    let (tool, inner) = target("call_tool", &args(json!({ "name": "list_pages", "arguments": { "work_area": "x" } }))).unwrap();
    assert_eq!((tool.as_str(), inner["work_area"].as_str()), ("list_pages", Some("x")));
    assert!(target("call_tool", &args(json!({ "name": "list_pages", "arguments": [] }))).is_err());
    assert!(is_meta(&offer, "call_tool") && !is_meta(&Offer::new(vec!["*".into()]), "call_tool"));
}

#[test]
fn the_project_host_runs_commands_and_results() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let pages = prj.pages.len();
    let mut host = ProjectHost::new(&plugins, &mut prj);
    let listed = host.call("list_pages", &Map::new()).unwrap();
    assert_eq!(listed.as_array().map(Vec::len), Some(pages));
    assert!(!host.changed);
    assert!(host.call("check", &Map::new()).unwrap()["issues"].is_array());
    assert_eq!(host.effect("report", &args(json!({ "kind": "device_list" }))), Some(Effect::Read));
    assert_eq!(host.effect("place_symbol", &Map::new()), Some(Effect::Change));
    host.call("add_page", &Map::new()).unwrap();
    assert!(host.changed);
    assert!(host.call("fly", &Map::new()).is_err());
    assert!(host.call("export", &args(json!({ "format": "dxf", "path": "a.dxf" }))).is_err(), "the host writes no files");
    assert!(host.prompts().as_array().unwrap().len() >= 4);
    assert!(host.prompt("review_project", &Map::new()).unwrap().contains("check"));
    assert_eq!(prj.pages.len(), pages + 1);
}

#[test]
fn the_editor_host_tells_and_shows_what_the_user_looks_at() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let p = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.pages[p].symbols[0].id;
    let tag = prj.pages[p].symbols[0].tag.clone();
    let other = (p + 1) % prj.pages.len();
    let second = openecraft_core::structure::page_full_name(&prj.pages[other]);
    let mut host = EditorHost::new(&plugins, &mut prj, p, vec![id, 999_999]);
    let names: Vec<String> = listed(&host, &editor_offer()).into_iter().map(|t| t.name).collect();
    assert!(names.contains(&"get_selection".to_string()) && names.contains(&"place_symbol".to_string()));
    assert!(!names.contains(&"open_project".to_string()), "the editor opens projects itself");
    let shown = host.call("get_selection", &Map::new()).unwrap();
    assert_eq!(shown["selected"][0]["tag"], json!(tag));
    assert_eq!(shown["selected"][1], json!({ "id": 999_999 }));
    assert_eq!(host.effect("show_items", &Map::new()), Some(Effect::Read));
    host.call("show_items", &args(json!({ "page": second, "ids": [] }))).unwrap();
    assert_eq!(host.show, Some((other, Vec::new())));
    assert!(host.call("show_items", &args(json!({ "page": "nope" }))).is_err());
    assert!(host.instructions().contains("get_selection"));
}

#[test]
fn a_project_of_its_own_keeps_nothing_of_a_failing_change() {
    let mut prj = demo_project();
    let before = prj.clone();
    let failed = Workspace::change(&mut prj, "add_page", &mut |p| {
        p.pages.clear();
        Err("refused".into())
    });
    assert_eq!(failed, Err("refused".to_string()));
    assert_eq!(prj, before);
}

/// A project in a folder of a memory file system, with the notes of the syncs it was given.
struct Folder {
    prj: Project,
    fs: Fs,
    dir: PathBuf,
    notes: Vec<Synced>,
}

impl Workspace for Folder {
    fn project(&self) -> &Project {
        &self.prj
    }

    fn read(&mut self, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        f(&mut self.prj.clone())
    }

    fn run_command(&mut self, plugins: &Plugins, command: &Command, args: &Map<String, Value>) -> Result<Value, String> {
        plugins.run(command, &mut self.prj, args)
    }

    fn change(&mut self, name: &str, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        self.prj.change(name, f)
    }

    fn folder(&self) -> Option<(Fs, PathBuf)> {
        Some((self.fs.clone(), self.dir.clone()))
    }

    fn note_sync(&mut self, notes: Vec<Synced>) {
        self.notes = notes;
    }
}

#[test]
fn the_editor_host_offers_the_library_tools_with_a_folder_and_answers_as_the_shared_functions() {
    use openecraft_core::model::symlib::UserSymbol;
    use openecraft_core::store::layout::ProjectFolderStore;
    use openecraft_core::store::{library_sync, ProjectStore};
    let plugins = Plugins::new(Vec::<String>::new());
    // Without a folder: not offered.
    let mut prj = demo_project();
    let host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    let names: Vec<String> = listed(&host, &editor_offer()).into_iter().map(|t| t.name).collect();
    assert!(!names.contains(&"library_history".to_string()) && !names.contains(&"sync_library".to_string()));

    let memory = openecraft_core::fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let (plant, company) = (PathBuf::from("/mem/host/plant/Plant.oecproj"), PathBuf::from("/mem/host/company/Company.oecproj"));
    let mut base = demo_project();
    base.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &plant, &base).unwrap();
    let mut other = base.clone();
    other.symbols.push(UserSymbol { key: "user:new".into(), name: "New".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &company, &other).unwrap();
    let prj = ProjectFolderStore::open_in(&fs, &plant).unwrap().load().unwrap().project;
    let dir = plant.parent().unwrap().to_path_buf();
    let mut work = Folder { prj: prj.clone(), fs: fs.clone(), dir: dir.clone(), notes: Vec::new() };
    let mut host = EditorHost::new(&plugins, &mut work, 0, Vec::new());
    let names: Vec<String> = listed(&host, &editor_offer()).into_iter().map(|t| t.name).collect();
    assert!(names.contains(&"library_history".to_string()) && names.contains(&"sync_library".to_string()), "{names:?}");
    assert_eq!(host.effect("sync_library", &args(json!({ "source": "x" }))), Some(Effect::Change));
    assert_eq!(host.effect("sync_library", &args(json!({ "source": "x", "dry_run": true }))), Some(Effect::Read));

    // The answers are those of the shared functions the command line calls.
    let history = host.call("library_history", &args(json!({ "kind": "symbol" }))).unwrap();
    let expected = openecraft_core::store::history::answer(Some(&openecraft_core::store::history::library(&*fs, &dir)), &prj, Some("symbol"), None).unwrap();
    assert_eq!(history, expected);
    let source = company.parent().unwrap().display().to_string();
    let dry = host.call("sync_library", &args(json!({ "source": source, "dry_run": true }))).unwrap();
    assert_eq!(dry, library_sync::sync(&*fs, &prj, Some(&dir), Path::new(&source), true, &[]).unwrap().answer);
    assert!(!host.project.changed);
    let done = host.call("sync_library", &args(json!({ "source": source }))).unwrap();
    assert_eq!(done["taken"], 1, "{done}");
    assert!(host.project.changed);
    assert!(work.prj.symbols.iter().any(|s| s.key == "user:new"));
    assert_eq!(work.notes.len(), 1, "the notes for the save are left before the take");
}
