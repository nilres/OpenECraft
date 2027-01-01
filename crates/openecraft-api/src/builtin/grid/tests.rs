use super::*;
use crate::builtin::testing::*;

#[test]
fn settings_operators_and_requirements() {
    let mut s = demo_session();
    let e = run(&mut s, "grid_settings", json!({ "operator": "de-netze-bw", "postcode": "70173", "reserve": 20.0 })).unwrap();
    assert_eq!((e["country"].as_str(), e["operator_name"].as_str()), (Some("DE"), Some("Netze BW GmbH")));
    assert!(run(&mut s, "grid_settings", json!({ "operator": "de-nobody" })).unwrap_err().contains("de-nobody"));
    let o = run(&mut s, "grid_operators", json!({ "postcode": "10115" })).unwrap();
    assert_eq!(o["suggested"][0]["id"].as_str(), Some("de-stromnetz-berlin"));
    assert!(o["countries"].as_array().unwrap().len() >= 6);
    let r = run(&mut s, "grid_requirements", json!({})).unwrap();
    assert_eq!(r["requirements"]["network"].as_str(), Some("tn"));
    assert_eq!(r["requirements"]["main_breaker_default"].as_f64(), Some(35.0));
    let mine = json!([{ "id": "de-local", "name": "Local grid", "country": "DE", "rules": { "meter_mountings": ["three_point"] } }]);
    run(&mut s, "import_grid_profiles", json!({ "json": mine.to_string() })).unwrap();
    run(&mut s, "grid_settings", json!({ "operator": "de-local" })).unwrap();
    let r = run(&mut s, "grid_requirements", json!({})).unwrap();
    assert_eq!(r["requirements"]["meter_mountings"], json!(["three_point"]));
    let x = run(&mut s, "export_grid_profiles", json!({})).unwrap();
    assert!(x["json"].as_str().unwrap().contains("de-local"));
    // An operator without a profile gets one of the project's with the national rules;
    // a known name takes the known profile.
    let e = run(&mut s, "grid_settings", json!({ "operator_name": "Stadtwerke Müllheim" })).unwrap();
    assert_eq!((e["operator"].as_str(), e["operator_name"].as_str()), (Some("de-stadtwerke-muellheim"), Some("Stadtwerke Müllheim")));
    let r = run(&mut s, "grid_requirements", json!({})).unwrap();
    assert_eq!(r["requirements"]["main_breaker_default"].as_f64(), Some(35.0));
    assert_eq!(r["verified"].as_bool(), Some(false));
    let e = run(&mut s, "grid_settings", json!({ "operator_name": " netze  bw gmbh" })).unwrap();
    assert_eq!(e["operator"].as_str(), Some("de-netze-bw"));
}

#[test]
fn the_wizard_plans_and_generates_a_project() {
    let mut s = demo_session();
    let answers = json!({ "building": "two_family", "units": 2, "operator": "de-bs-netz", "site": { "street": "Bohlweg 1", "postcode": "38100", "town": "Braunschweig" }, "makers": { "protection": "Siemens" } });
    let p = run(&mut s, "plan_meter_cabinet", json!({ "wizard": answers })).unwrap();
    assert_eq!(p["meters"].as_array().unwrap().len(), 2);
    assert!(!p["cabinets"].as_array().unwrap().is_empty());
    let g = run(&mut s, "generate_meter_cabinet", json!({ "wizard": answers })).unwrap();
    assert_eq!(g["name"].as_str(), Some("Bohlweg 1"));
    let f = run(&mut s, "module_fill", json!({})).unwrap();
    assert!(f["free_percent"].as_f64().unwrap() > 0.0);
    let set = run(&mut s, "grid_settings", json!({})).unwrap();
    assert_eq!(set["operator"].as_str(), Some("de-bs-netz"));
    assert!(run(&mut s, "plan_meter_cabinet", json!({ "wizard": { "building": "castle" } })).unwrap_err().contains("castle"));
}

#[test]
fn a_generated_project_goes_on_as_the_working_copy_it_replaces() {
    let mut copy = openecraft_core::sample::demo_project();
    copy.work_as(&openecraft_core::working_copy::Computer::new(|| 1), "p", 4);
    let (client, clients) = (copy.client, copy.clients.clone());
    let mut s = with_project(copy);
    let answers = json!({ "building": "two_family", "units": 2, "operator": "de-bs-netz", "site": { "street": "Bohlweg 1", "postcode": "38100", "town": "Braunschweig" } });
    run(&mut s, "generate_meter_cabinet", json!({ "wizard": answers })).unwrap();
    let prj = s.project().unwrap();
    assert_eq!((prj.client, &prj.clients), (client, &clients));
    assert_eq!(openecraft_core::objectid::client_of(prj.clone().new_id()), client);
}

#[test]
fn the_grid_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(openecraft_core::sample::demo_project());
    c.step("grid_settings", json!({ "operator": "de-netze-bw", "postcode": "70173", "reserve": 20.0 }));
    let mine = json!([{ "id": "de-local", "name": "Local grid", "country": "DE", "rules": { "meter_mountings": ["three_point"] } }]);
    c.step("import_grid_profiles", json!({ "json": mine.to_string() }));
    c.step("grid_settings", json!({ "operator_name": "Stadtwerke Müllheim" }));
    let answers = json!({ "building": "two_family", "units": 2, "operator": "de-bs-netz", "site": { "street": "Bohlweg 1", "postcode": "38100", "town": "Braunschweig" } });
    // The commands that read make no step.
    let reads = [
        ("grid_operators", json!({ "postcode": "10115" })),
        ("grid_requirements", json!({})),
        ("export_grid_profiles", json!({ "all": true })),
        ("module_fill", json!({})),
        ("plan_meter_cabinet", json!({ "wizard": answers })),
    ];
    c.reads(CTX_COMMANDS, &reads);
    // The generated project takes the place of the demo in one step.
    c.step("generate_meter_cabinet", json!({ "wizard": answers }));
    assert_eq!(c.prj.info.name, "Bohlweg 1");
    c.covers(CTX_COMMANDS);
}

#[test]
fn answers_of_the_wizard_that_are_no_finite_number_are_refused() {
    let mut s = demo_session();
    let before = s.project().unwrap().clone();
    for (key, bad, most) in [("pv_kwp", json!(1e39), ""), ("heat_pump_kw", json!(-1e39), ""), ("reserve", json!(1e300), " (at most 10000000)")] {
        let answers = json!({ "building": "single_family", "operator": "de-bs-netz", key: bad });
        for name in ["plan_meter_cabinet", "generate_meter_cabinet"] {
            let e = run(&mut s, name, json!({ "wizard": answers })).unwrap_err();
            assert_eq!(e, format!("{key}: {bad} is too large{most}"), "{name}");
        }
    }
    assert_eq!(s.project().unwrap(), &before);
    assert!(run(&mut s, "grid_settings", json!({ "reserve": 1e39 })).is_err());
}

/// An old project whose pages repeat an id: the project the wizard generates in its place is refused with a message
/// that names the repair, nothing changes and no step is made; once `verify::repair` gave new ids, it works.
/// The settings beside the pages change as before.
#[test]
fn ids_that_repeat_are_refused_without_a_change_until_they_are_repaired() {
    let s = demo_session();
    let txn = |prj: &Project, name: &str, args: Value| {
        let (r, work, steps) = crate::builtin::step_testing::attempt(&s.plugins, prj, name, args);
        (r.map(|_| ()), work == *prj, steps)
    };
    let mut prj = s.project().unwrap().clone();
    let mut second = prj.pages[0].clone();
    second.name = "2b".into();
    prj.pages.push(second);
    let answers = json!({ "wizard": { "building": "single_family", "operator": "de-bs-netz" } });
    let (r, same, steps) = txn(&prj, "generate_meter_cabinet", answers.clone());
    assert_eq!((r.unwrap_err(), same, steps), ("Objects of the open project repeat an id: repair them first (Verify project, check_project_data with repair)".to_string(), true, 0));
    assert!(matches!(txn(&prj, "grid_settings", json!({ "town": "Braunschweig" })), (Ok(()), false, 1)));
    assert!(!openecraft_core::verify::repair(&mut prj).is_empty());
    assert!(matches!(txn(&prj, "generate_meter_cabinet", answers), (Ok(()), false, 1)));
}

#[test]
fn a_generated_project_is_created_by_the_identity_as_in_the_editor() {
    use openecraft_core::settings::{with_levels, Levels, IDENTITY};
    let mut s = demo_session();
    let answers = json!({ "building": "two_family", "units": 2, "operator": "de-bs-netz", "site": { "street": "Bohlweg 1", "postcode": "38100", "town": "Braunschweig" }, "makers": { "protection": "Siemens" } });
    let levels = Levels { user: [(IDENTITY.to_string(), "J. Doe".to_string())].into_iter().collect(), ..Levels::default() };
    with_levels(levels, || run(&mut s, "generate_meter_cabinet", json!({ "wizard": answers }))).unwrap();
    assert_eq!(s.project().unwrap().info.creator, "J. Doe");
}

/// A small generator of numbers, the same run after run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }

    fn of<T: Clone>(&mut self, list: &[T]) -> Option<T> {
        (!list.is_empty()).then(|| list[self.roll(list.len())].clone())
    }

    /// Arguments of `command` that name what is in the project.
    fn args(&mut self, prj: &Project, command: &crate::Command) -> Value {
        use crate::params::Kind;
        let ids: Vec<u64> = prj.pages.iter().flat_map(|pg| pg.symbols.iter().map(|s| s.id).chain(pg.wires.iter().map(|w| w.id)).chain(pg.texts.iter().map(|t| t.id))).collect();
        let tags: Vec<String> = prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| !s.tag.is_empty()).map(|s| s.tag.clone()).collect();
        let pages: Vec<String> = prj.pages.iter().map(|pg| pg.full_name()).collect();
        let mut out = serde_json::Map::new();
        for p in &command.params {
            if !p.required && self.roll(3) > 0 {
                continue;
            }
            let name = p.name.to_string();
            let value = match p.kind {
                _ if p.values.is_some() => json!(self.of(&p.values.as_ref().unwrap().list())),
                Kind::Str if name.contains("structure") || name == "function" || name == "location" => json!(["=A1", "+CAB1", "A1", "+NEW"][self.roll(4)]),
                Kind::Str if name.contains("page") => json!(self.of(&pages)),
                Kind::Str if self.roll(3) > 0 => json!(self.of(&tags)),
                Kind::Str => json!(["X1", "New", "", "2", "red"][self.roll(5)]),
                Kind::Int if name.contains("id") => json!(self.of(&ids)),
                Kind::Int => json!(self.roll(5)),
                Kind::Num => json!(self.roll(200)),
                Kind::Bool => json!(self.roll(2) == 0),
                Kind::Ids => json!([self.of(&ids), self.of(&ids)]),
                Kind::Points => json!([[self.roll(300), self.roll(200)], [self.roll(300), self.roll(200)]]),
                Kind::Object => json!({}),
                Kind::List => json!([]),
            };
            out.insert(name, value);
        }
        Value::Object(out)
    }
}

/// The fields of the files of two projects that differ.
fn differing(a: &Project, b: &Project) -> Vec<String> {
    let (a, b) = (serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
    let (a, b) = (a.as_object().unwrap(), b.as_object().unwrap());
    let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    keys.into_iter().filter(|k| a.get(*k) != b.get(*k)).cloned().collect()
}

/// Issue #2798: whatever commands ran before, the undo of the generated project gives the one before. The numbers are
/// fixed, so a failure comes again; more of them found nothing either (1,980 projects).
#[test]
fn the_undo_of_a_generated_project_restores_what_random_commands_left() {
    use openecraft_core::{engine::Origin, history::History};
    let plugins = crate::builtin::testing::signing();
    let wizard = json!({ "wizard": { "building": "two_family", "units": 2, "operator": "de-bs-netz" } });
    let commands: Vec<&crate::Command> = plugins.commands().filter(|c| c.ctx.is_some() && c.name != "generate_meter_cabinet" && crate::builtin::effect(&c.name) == crate::Effect::Change).collect();
    let mut compared = 0;
    for seed in 1..=4u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut prj = openecraft_core::sample::demo_project();
        prj.normalize();
        let (mut h, mut last) = (History::new(&prj), String::new());
        for _ in 0..120 {
            let c = commands[dice.roll(commands.len())];
            let args = dice.args(&prj, c);
            let steps = h.log().entries().len();
            let ran = plugins.run_txn(c, &mut h, &mut prj, Origin::Cli, true, args.as_object().unwrap()).is_ok();
            if !ran || h.log().entries().len() == steps {
                continue;
            }
            last = format!("{last}\n{} {args}", c.name);
            let (mut work, mut undo) = (prj.clone(), History::new(&prj));
            if plugins.run_txn(plugins.command("generate_meter_cabinet").unwrap(), &mut undo, &mut work, Origin::Cli, true, wizard.as_object().unwrap()).is_err() {
                continue;
            }
            assert_eq!(undo.undo(&mut work), None, "seed {seed}, after:{last}");
            assert!(work == prj && crate::builtin::step_testing::ids(&work) == crate::builtin::step_testing::ids(&prj), "seed {seed}: {:?} differ after:{last}", differing(&prj, &work));
            compared += 1;
        }
    }
    assert!(compared > 15, "only {compared} projects were compared");
}
