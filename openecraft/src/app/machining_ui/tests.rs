use super::*;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::manufacturing::{handoff, machine_file};
use openecraft_core::manufacturing::machines::{self, Tool, ToolKind};
use openecraft_core::sample::demo_project;
use openecraft_panes::app::plugins_ui::run_named;
use openecraft_panes::test_steps::{click, no_step, one_step, refused};
use serde_json::json;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// All texts of the pane drawn once.
fn texts(ctx: &egui::Context, f: impl FnMut(&mut egui::Ui)) -> Vec<String> {
    fn walk(shape: &egui::Shape, v: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, v)),
            egui::Shape::Text(t) => v.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 3000.))), ..Default::default() };
    let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, f);
    textures_delta.clear();
    let mut v = Vec::new();
    shapes.iter().for_each(|s| walk(&s.shape, &mut v));
    v
}

#[test]
fn the_sheets_and_the_zip_hold_the_programs_of_the_hand_off() {
    let prj = demo_project();
    let list = handoff::programs(&prj, 0).unwrap();
    assert!(list.len() >= 3);
    let shown: Vec<(String, String)> = sheet_rows(&prj, 0).into_iter().filter_map(|r| r.program).collect();
    let made: Vec<(String, String)> = list.iter().filter(|p| p.face.is_some()).map(|p| (p.name.clone(), p.content.clone())).collect();
    assert_eq!(shown, made);
    let (name, zip) = programs_zip(&prj, 0).unwrap();
    assert_eq!(name, "CAB1_programs.zip");
    let files = openecraft_core::zip::read_zip(&zip).unwrap();
    assert_eq!(files, list.into_iter().map(|p| (p.name, p.content.into_bytes())).collect::<Vec<_>>());
}

#[test]
fn drawing_writes_nothing_and_a_switched_off_item_is_named() {
    let mut prj = demo_project();
    let item = prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-S1").unwrap();
    item.not_machined = true;
    let mut session = Session::new(prj, None);
    let (plugins, mut st) = (plugins(), MachiningUi::default());
    let ctx = egui::Context::default();
    let mut texts_of = || no_step(&mut session, |s| texts(&ctx, |ui| assert_eq!(machining_pane(s, &plugins, &mut st, 0, ui), MachiningOut::default())));
    // The first frame gives the grids and the scroll areas their size.
    texts_of();
    let texts = texts_of();
    assert!(texts.iter().any(|t| t.contains("-S1") && t.contains("switched off at the item")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "CAB1_plate.nc"));
}

#[test]
fn a_tool_added_to_the_machine_takes_its_problem_away() {
    let mut session = Session::new(demo_project(), None);
    let plugins = plugins();
    let ctx = egui::Context::default();
    // Without an end mill the holes of the command devices in the door cannot be made.
    let mut machine = machines::get(&session.prj, "drill_mill_iso").unwrap();
    machine.tools.retain(|t| t.kind != ToolKind::Mill);
    run_named(&mut session, &plugins, "set_cnc_machine", machine_args(&machine)).unwrap();
    let problems = |s: &Session| sheet_rows(&s.prj, 0).iter().map(|r| r.problems.len()).sum::<usize>();
    assert!(problems(&session) > 0);
    machine.tools.push(Tool { number: 40, kind: ToolKind::Mill, diameter: 6.0, height: 0.0 });
    let mut st = MachiningUi { machine: machine.id.clone(), draft: Some(machine.clone()), ..Default::default() };
    let out = one_step(&mut session, "set_cnc_machine", |s| click(&ctx, "Apply", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out.error, None);
    assert_eq!(problems(&session), 0);
    assert_eq!(machines::get(&session.prj, "drill_mill_iso").unwrap(), machine);
    assert!(st.draft.is_none());
}

#[test]
fn a_tool_number_used_twice_is_not_stored() {
    let mut session = Session::new(demo_project(), None);
    let plugins = plugins();
    let ctx = egui::Context::default();
    let mut machine = machines::get(&session.prj, "drill_mill_iso").unwrap();
    machine.tools[1].number = machine.tools[0].number;
    assert!(machine_problem(&machine).unwrap().contains("used twice"));
    let mut st = MachiningUi { machine: machine.id.clone(), draft: Some(machine), ..Default::default() };
    no_step(&mut session, |s| click(&ctx, "Apply", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert!(st.draft.is_some());
}

#[test]
fn the_hand_off_records_a_job_and_a_changed_built_in_machine_goes_back() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, mut st) = (plugins(), MachiningUi::default());
    let ctx = egui::Context::default();
    let out = one_step(&mut session, "manufacturing_handoff", |s| click(&ctx, "Hand off as a job", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out.note.as_deref(), Some("Handed off as job CAB1-1"));
    assert_eq!(session.prj.layout.manufacturing.jobs.len(), 1);
    // The machine of the sheets, changed in the project: removed, the built-in one is there again.
    run_named(&mut session, &plugins, "set_cnc_machine", json!({ "id": "drill_mill_iso", "feed": 900 })).unwrap();
    one_step(&mut session, "set_cnc_machine", |s| click(&ctx, "Remove from the project", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(machines::get(&session.prj, "drill_mill_iso").unwrap().feed, 600.0);
    // A machine only the project has stays while a face is made on it.
    run_named(&mut session, &plugins, "set_cnc_machine", json!({ "id": "own_mill", "tools": "F6 T1" })).unwrap();
    run_named(&mut session, &plugins, "machining_strategy", json!({ "face": "door", "machine": "own_mill" })).unwrap();
    let e = refused(&mut session, |s| run_named(s, &plugins, "set_cnc_machine", json!({ "id": "own_mill", "remove": true })));
    assert!(e.contains("in use"), "{e}");
}

/// Refreshes until the project is analysed and its wires are routed, as the window does.
fn analysed(session: &mut Session, plugins: &Plugins) {
    session.wait_opened(plugins);
    while !session.analysis_current() || session.analysis.routes_pending {
        std::thread::sleep(std::time::Duration::from_millis(10));
        session.refresh_analysis(plugins);
    }
}

#[test]
fn only_a_saved_wire_list_counts_as_exported() {
    let mut prj = demo_project();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    let plugins = plugins();
    let mut session = Session::new(prj, None);
    let mut st = MachiningUi::default();
    let ctx = egui::Context::default();
    // While the project is analysed there is no list: wires without a length yet would be missing.
    let early = no_step(&mut session, |s| click(&ctx, "Save new wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert!(early.save.is_none() && !early.record_wires);
    analysed(&mut session, &plugins);
    // The click hands the list over; nothing is recorded before it is saved.
    let out = no_step(&mut session, |s| click(&ctx, "Save new wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!((out.error, out.record_wires), (None, true), "{:?}, analysed: {}", st.wires, session.analysis_current());
    let (name, ext, content) = out.save.expect("a list");
    assert_eq!((name.as_str(), ext.as_str()), ("harness_processing.csv", "csv"));
    let wires = String::from_utf8(content).unwrap().lines().count() - 1;
    let note = one_step(&mut session, "mark_wires_exported", |s| record_wires(s, &plugins).unwrap());
    assert_eq!(note, format!("{wires} wires recorded as exported"));
    analysed(&mut session, &plugins);
    let out = no_step(&mut session, |s| click(&ctx, "Save new wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!((out.save, st.wires.unwrap().1), (None, WireCounts { exported: wires, ..Default::default() }), "nothing is new");
}

#[test]
fn the_nc_settings_are_one_step_and_the_zip_uses_them() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx) = (plugins(), egui::Context::default());
    let mut s = session.prj.layout.manufacturing.nc_dxf.clone();
    s.holes.name = "DRILL".into();
    s.file_name = "{enclosure}-{face}".into();
    let mut st = MachiningUi { nc: Some(s.clone()), ..Default::default() };
    let out = one_step(&mut session, "nc_dxf_settings", |x| click(&ctx, "Apply", |ui| machining_pane(x, &plugins, &mut st, 0, ui)));
    assert_eq!((out.error, &session.prj.layout.manufacturing.nc_dxf), (None, &s));
    assert!(st.nc.is_none());
    let out = no_step(&mut session, |x| click(&ctx, "Save all sheets as DXF…", |ui| machining_pane(x, &plugins, &mut st, 0, ui)));
    let (name, ext, zip) = out.save.expect("a ZIP file");
    assert_eq!((name.as_str(), ext.as_str()), ("nc_zip.zip", "zip"));
    let files = openecraft_core::zip::read_zip(&zip).unwrap();
    let plate = &files.iter().find(|f| f.0 == "_CAB1-plate.dxf").expect("the plate").1;
    assert!(String::from_utf8_lossy(plate).contains("\nDRILL\n"));
    one_step(&mut session, "nc_dxf_settings", |x| click(&ctx, "Default settings", |ui| machining_pane(x, &plugins, &mut st, 0, ui)));
    assert!(session.prj.layout.manufacturing.nc_dxf.is_default());
    // Settings no reader takes are not stored.
    s.holes.name = "{size}".into();
    st.nc = Some(s);
    no_step(&mut session, |x| click(&ctx, "Apply", |ui| machining_pane(x, &plugins, &mut st, 0, ui)));
    assert!(st.nc.is_some());
}

#[test]
fn an_exception_is_added_and_applied_with_the_machine() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx) = (plugins(), egui::Context::default());
    let mut st = MachiningUi { machine: "drill_mill_iso".into(), ..Default::default() };
    no_step(&mut session, |s| click(&ctx, "New exception", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(st.draft.as_ref().unwrap().exceptions.len(), 1);
    let out = one_step(&mut session, "set_cnc_machine", |s| click(&ctx, "Apply", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out.error, None);
    assert_eq!(machines::get(&session.prj, "drill_mill_iso").unwrap().exceptions.len(), 1);
}

#[test]
fn the_pane_counts_the_holding_tabs() {
    let mut session = Session::new(demo_project(), None);
    let plugins = plugins();
    run_named(&mut session, &plugins, "place_cutout", json!({ "enclosure": "+CAB1", "x": 400, "y": 700, "width": 150, "height": 120 })).unwrap();
    let tabs = |s: &Session| sheet_rows(&s.prj, 0).iter().map(|r| r.tabs).sum::<usize>();
    assert_eq!(tabs(&session), 0);
    one_step(&mut session, "machining_strategy", |s| run_named(s, &plugins, "machining_strategy", json!({ "tab_width": 2 })).unwrap());
    assert_eq!(tabs(&session), 4);
    let rework = |s: &Session| sheet_rows(&s.prj, 0).into_iter().filter_map(|r| r.rework).collect::<Vec<_>>();
    assert!(rework(&session).is_empty());
    let (ctx, mut st) = (egui::Context::default(), MachiningUi::default());
    one_step(&mut session, "machining_strategy", |s| click(&ctx, "Rework program", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    let [(name, content)] = &rework(&session)[..] else { panic!("one program") };
    let made = handoff::programs(&session.prj, 0).unwrap().into_iter().find(|p| p.name == *name).unwrap();
    assert_eq!((name.as_str(), content), ("CAB1_plate_rework.nc", &made.content));
}

#[test]
fn a_machine_with_a_template_is_stored_and_a_wrong_one_is_not() {
    let mut machine = machines::get(&demo_project(), "drill_mill_iso").unwrap();
    machine.dialect = machines::Dialect::Template;
    machine.template = "extension = mpf\n[drill]\nX{x} Y{y}\n".into();
    machine.program_name = "{enclosure_number}{number:3}".into();
    assert_eq!(machine_problem(&machine), None);
    let mut session = Session::new(demo_project(), None);
    one_step(&mut session, "set_cnc_machine", |s| run_named(s, &plugins(), "set_cnc_machine", machine_args(&machine)).unwrap());
    assert_eq!(session.prj.layout.manufacturing.machines, [machine.clone()]);
    let plate = sheet_rows(&session.prj, 0).into_iter().find_map(|r| r.program).unwrap();
    assert!(plate.0.starts_with("100") && plate.0.ends_with(".mpf"), "{}", plate.0);
    machine.program_name = "{sheet}".into();
    assert!(machine_problem(&machine).is_some());
    machine.program_name.clear();
    machine.template = "[drill]\nX{z}\n".into();
    assert!(machine_problem(&machine).unwrap().contains("line 2"));
}

#[test]
fn a_machine_of_a_file_is_a_draft_until_it_is_applied() {
    let (plugins, ctx) = (plugins(), egui::Context::default());
    let mut session = Session::new(demo_project(), None);
    let mut machine = machines::get(&session.prj, "drill_mill_iso").unwrap();
    let same = machine_file::write(&machine).unwrap();
    machine.feed = 450.0;
    let text = machine_file::write(&machine).unwrap();
    let mut st = MachiningUi::default();
    // What is there already as in the file is only told.
    assert!(load_machine(&mut st, &session.prj, &same).unwrap().is_some());
    assert_eq!(st.draft, None);
    assert!(load_machine(&mut st, &session.prj, "{}").is_err());

    // A changed one of the same id replaces it, or is added beside it.
    assert_eq!(load_machine(&mut st, &session.prj, &text), Ok(None));
    assert!(load_machine(&mut st, &session.prj, &text).is_err(), "a draft is not lost");
    let draw = |st: &mut MachiningUi, s: &mut Session| texts(&ctx, |ui| assert_eq!(machining_pane(s, &plugins, st, 0, ui), MachiningOut::default()));
    let shown = no_step(&mut session, |s| {
        draw(&mut st, s);
        draw(&mut st, s)
    });
    assert!(shown.iter().any(|t| t.starts_with("Replaces ")), "{shown:?}");
    no_step(&mut session, |s| click(&ctx, "Add as a new machine", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(st.draft.as_ref().unwrap().id, "drill_mill_iso_2");
    let shown = draw(&mut st, &mut session);
    assert!(!shown.iter().any(|t| t.starts_with("Replaces ")), "{shown:?}");
    one_step(&mut session, "set_cnc_machine", |s| click(&ctx, "Apply", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(session.prj.layout.manufacturing.machines, [machines::Machine { id: "drill_mill_iso_2".into(), ..machine }]);
}

#[test]
fn the_machine_shown_is_saved_as_a_file() {
    let (plugins, ctx) = (plugins(), egui::Context::default());
    let mut session = Session::new(demo_project(), None);
    let mut st = MachiningUi { machine: "punch_turret".into(), ..Default::default() };
    let mut draw = |label: &str| no_step(&mut session, |s| click(&ctx, label, |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    let (name, ext, content) = draw("Save machine…").save.unwrap();
    assert_eq!((name.as_str(), ext.as_str()), ("punch_turret.json", "json"));
    let read = machine_file::read(&String::from_utf8(content).unwrap()).unwrap();
    assert_eq!(read.machine, machines::get(&demo_project(), "punch_turret").unwrap());
    assert!(draw("Load machine…").load_machine);
}
