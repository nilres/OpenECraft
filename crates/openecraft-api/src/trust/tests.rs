use super::*;
use crate::external::MANIFEST;
use crate::Plugins;
use openecraft_core::simulation::plc::{Mode, PlcSetup};
use std::sync::atomic::{AtomicBool, Ordering};

struct Temp(PathBuf);

impl Temp {
    /// A plugin whose program leaves the file `started` in its folder and answers `describe`.
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("openecraft-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run = if cfg!(windows) { r#"["cmd", "/C", "echo x>started& type describe.json"]"# } else { r#"["sh", "-c", "echo x > started; cat describe.json"]"# };
        std::fs::write(dir.join(MANIFEST), format!(r#"{{ "id": "notes", "name": "Notes", "version": "1.0", "author": "ACME", "run": {run} }}"#)).unwrap();
        std::fs::write(dir.join("describe.json"), r#"{ "commands": [{ "name": "say_note" }], "plc_gateways": [{ "name": "line", "run": ["openecraft-no-such-program"] }] }"#).unwrap();
        Temp(dir)
    }

    fn started(&self) -> bool {
        self.0.join("started").exists()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_plugin_held_back_or_refused_is_never_started() {
    let tmp = Temp::new("held");
    let mut plugins = Plugins::default();
    let question = Question { digest: "d1".into(), unknown_key: None, declined: false };
    plugins.load_dir(&tmp.0, &|_: &Candidate| Verdict::Ask(question.clone()));
    assert!(plugins.list().is_empty() && plugins.errors.is_empty() && !tmp.started());
    let held = &plugins.held_plugins[0];
    assert_eq!((held.plugin.info.id.as_str(), held.plugin.author.as_str(), &held.question), ("notes", "ACME", &question));
    assert_eq!(held.plugin.abilities, Abilities::Everything);

    plugins.load_dir(&tmp.0, &|_: &Candidate| Verdict::Refuse("not this one".into()));
    assert!(plugins.list().is_empty() && !tmp.started());
    assert_eq!(plugins.errors, ["not this one"]);

    // Once it may load, it is no longer held back.
    plugins.load_dir(&tmp.0, &|_: &Candidate| Verdict::Load(may_change()));
    assert!(plugins.list().len() == 1 && plugins.held_plugins.is_empty() && tmp.started(), "{:?}", plugins.errors);
}

#[test]
fn a_loaded_plugin_and_its_gateway_start_no_more_when_the_files_changed() {
    let tmp = Temp::new("changed");
    let same = Arc::new(AtomicBool::new(true));
    let mut plugins = Plugins::default();
    let gate = {
        let same = same.clone();
        move |_: &Candidate| {
            let same = same.clone();
            Verdict::Load(Arc::new(move || if same.load(Ordering::Relaxed) { Ok(()) } else { Err("changed".into()) }))
        }
    };
    plugins.load_dir(&tmp.0, &gate);
    assert!(tmp.started(), "{:?}", plugins.errors);
    std::fs::remove_file(tmp.0.join("started")).unwrap();
    same.store(false, Ordering::Relaxed);
    let run = |plugins: &Plugins| plugins.run(plugins.command("say_note").unwrap(), &mut Default::default(), &Default::default());
    assert!(run(&plugins).unwrap_err().contains("changed"));
    assert!(!tmp.started());
    let crate::PlcKind::Link(open) = &plugins.plc_backend("line").unwrap().kind else { panic!("a gateway is a link") };
    let setup = PlcSetup { points: Vec::new(), program: String::new(), cycle: 0.01, mode: Mode::Lockstep };
    let e = open(&setup, &crate::Args(&Default::default())).err().unwrap();
    assert!(e.message.contains("changed"), "{e:?}");
}

#[test]
fn a_plugin_json_exchanged_while_the_gate_looks_is_refused() {
    let tmp = Temp::new("exchanged");
    let mut plugins = Plugins::default();
    let gate = |c: &Candidate| {
        let text = std::fs::read_to_string(c.dir.join(MANIFEST)).unwrap().replace("\"notes\"", "\"other\"");
        std::fs::write(c.dir.join(MANIFEST), text).unwrap();
        Verdict::Load(may_change())
    };
    plugins.load_dir(&tmp.0, &gate);
    assert!(plugins.list().is_empty() && !tmp.started());
    assert_eq!(plugins.errors.len(), 1);
}
