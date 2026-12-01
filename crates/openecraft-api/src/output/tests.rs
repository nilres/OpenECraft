use super::*;
use openecraft_core::sample::demo_project;

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn run(name: &str, prj: Option<&mut Project>, a: Value, files: &mut dyn Files) -> Result<Value, String> {
    let plugins = Plugins::new(Vec::<String>::new());
    let tool = find(name).unwrap();
    let a = args(a);
    params::check(tool.params, &a)?;
    (tool.run)(&plugins, prj, &Args(&a), files)
}

#[derive(Default)]
struct Memory(Vec<(String, usize)>);

impl Files for Memory {
    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.0.push((path.to_string(), bytes.len()));
        Ok(())
    }
}

#[test]
fn the_tools_check_report_and_export_the_project() {
    let mut prj = demo_project();
    let checked = run("check", Some(&mut prj), json!({}), &mut NoFiles).unwrap();
    assert!(checked["issues"].is_array());
    let bom = run("report", Some(&mut prj), json!({ "kind": "bill_of_materials" }), &mut NoFiles).unwrap();
    assert!(!bom["rows"].as_array().unwrap().is_empty());
    let svg = run("export", Some(&mut prj), json!({ "format": "svg", "page": "1" }), &mut NoFiles).unwrap();
    assert!(svg.as_str().unwrap().contains("<svg"));
    assert!(run("check", None, json!({}), &mut NoFiles).is_err());
    assert!(run("list_reports", None, json!({}), &mut NoFiles).unwrap().as_array().unwrap().len() > 5);
}

#[test]
fn files_go_through_the_front_end() {
    let mut prj = demo_project();
    let mut files = Memory::default();
    run("report", Some(&mut prj), json!({ "kind": "device_list", "format": "xlsx", "path": "d.xlsx" }), &mut files).unwrap();
    assert_eq!(files.0[0].0, "d.xlsx");
    let refused = run("export", Some(&mut prj), json!({ "format": "dxf", "path": "all.dxf" }), &mut NoFiles).unwrap_err();
    assert!(refused.contains("leave out the path"), "{refused}");
}

#[test]
fn a_report_only_reads_without_a_path() {
    let report = find("report").unwrap();
    assert_eq!(effect_of(report, &args(json!({ "kind": "device_list" }))), Effect::Read);
    assert_eq!(effect_of(report, &args(json!({ "kind": "device_list", "path": "a.xlsx" }))), Effect::Change);
    assert_eq!(effect_of(find("check").unwrap(), &Map::new()), Effect::Read);
}

#[test]
fn prompts_are_listed_and_written() {
    let plugins = Plugins::new(Vec::<String>::new());
    let listed = prompts_json(&plugins);
    assert!(listed.as_array().unwrap().iter().any(|p| p["name"] == "review_project"));
    let prj = demo_project();
    let text = prompt_text(&plugins, &prj, "draw_circuit", &args(json!({ "description": "a motor starter" }))).unwrap();
    assert!(text.contains("a motor starter"));
    assert!(prompt_text(&plugins, &prj, "draw_circuit", &Map::new()).is_err(), "the description is required");
    assert!(prompt_text(&plugins, &prj, "fly", &Map::new()).is_err());
}

#[test]
fn options_keep_the_commas_of_page_lists() {
    let opts = split_options("pages=1-3, 5,harness=-WH1").unwrap();
    assert_eq!(opts, vec![("pages".to_string(), "1-3, 5".to_string()), ("harness".to_string(), "-WH1".to_string())]);
    assert!(split_options("5,pages=1").is_err());
}

#[test]
fn pages_of_report_kinds_are_added() {
    let mut prj = demo_project();
    let pages = prj.pages.len();
    let page = run("add_page", Some(&mut prj), json!({ "kind": "device_list", "name": "DL" }), &mut NoFiles).unwrap();
    assert_eq!(page["kind"], "device_list");
    assert_eq!(prj.pages.len(), pages + 1);
    assert!(run("add_page", Some(&mut prj), json!({ "kind": "bogus" }), &mut NoFiles).unwrap_err().starts_with("Unknown page type: bogus"));
}
