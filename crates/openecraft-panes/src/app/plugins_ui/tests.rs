use super::*;
use openecraft_api::{Info, Origin, Plugin, Plugins, Registry, Text};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Counted(Arc<AtomicUsize>);

impl Plugin for Counted {
    fn info(&self) -> Info {
        Info { id: "counted".into(), name: Text::Borrowed("Counted"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let runs = self.0.clone();
        reg.pane("runs", "Runs", "", move |_| {
            runs.fetch_add(1, Ordering::SeqCst);
            Ok(Table::new(["Runs"]))
        });
        Ok(())
    }
}

#[test]
fn a_plugin_pane_is_made_again_only_when_the_project_changes() {
    let runs = Arc::new(AtomicUsize::new(0));
    let mut plugins = Plugins::default();
    plugins.add(&Counted(runs.clone()), Origin::BuiltIn).unwrap();
    let (prj, mut st, ctx) = (openecraft_core::sample::demo_project(), PluginsUi::default(), egui::Context::default());
    let mut draw = |rev: u64| {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            plugin_panes(ui, &mut st, &plugins, &prj, rev);
        })
        .drop_without_applying_deltas();
    };
    draw(1);
    draw(1);
    assert_eq!(runs.load(Ordering::SeqCst), 1, "the same revision keeps the table");
    draw(2);
    assert_eq!(runs.load(Ordering::SeqCst), 2, "a new revision makes it again");
}

struct Lamp;

impl Plugin for Lamp {
    fn info(&self) -> Info {
        Info { id: "lamp".into(), name: Text::Borrowed("Lamp"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.symbol(openecraft_core::model::symlib::UserSymbol { key: "user:plugin_lamp".into(), name: "Lamp".into(), library: "Plugin".into(), letter: "P".into(), ..Default::default() });
        Ok(())
    }
}

#[test]
fn adding_the_plugin_symbols_is_one_step_and_adds_each_once() {
    let mut plugins = Plugins::default();
    plugins.add(&Lamp, Origin::BuiltIn).unwrap();
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let steps = session.history.undo_steps();
    assert_eq!(add_plugin_symbols(&mut session, &plugins), Ok(1));
    assert!(session.prj.symbol("user:plugin_lamp").is_some());
    assert_eq!(session.history.undo_steps(), steps + 1);
    assert_eq!(add_plugin_symbols(&mut session, &plugins), Ok(0), "the project has it already");
    assert_eq!(session.history.undo_steps(), steps + 1, "no empty step");
}
