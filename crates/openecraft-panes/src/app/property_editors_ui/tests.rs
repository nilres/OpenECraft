use super::*;
use super::super::properties_panel::{properties_pane, PropTab};
use super::super::testkit::{click, click_icon, frame, PropertiesKit};
use egui::Modifiers;
use openecraft_api::{param, Info, Kind, Origin, Param, Plugin, Registry, Text};
use openecraft_core::model::SymbolInst;
use openecraft_core::properties;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const SITE: &str = "device.mounting_site";

/// Makes the mounting site from the number of a hall; the first answer is an error.
struct Halls {
    forms: Arc<AtomicUsize>,
    values: Arc<AtomicUsize>,
}

impl Plugin for Halls {
    fn info(&self) -> Info {
        Info { id: "halls".into(), name: Text::Borrowed("Halls"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let (forms, values) = (self.forms.clone(), self.values.clone());
        reg.property_dialog(
            "hall",
            "Pick a hall",
            &[SITE],
            move |_| {
                forms.fetch_add(1, Ordering::SeqCst);
                Ok(PropertyForm { title: Text::Borrowed("Which hall?"), fields: vec![Param { default: Some(json!("9")), ..param("hall", Kind::Str, "Number of the hall") }] })
            },
            move |_, a| match values.fetch_add(1, Ordering::SeqCst) {
                0 => Err("The hall is closed".into()),
                _ => Ok(format!("Hall {}", a.req("hall"))),
            },
        );
        Ok(())
    }
}

/// -K1 with the mounting site "Hall 7" and -K2 without one, which is selected; its card shows that property only.
fn kit() -> PropertiesKit {
    let mut prj = Project::default();
    let symbol = |id: u64, tag: &str| SymbolInst { id, sym: "coil".into(), tag: tag.into(), pos: openecraft_core::geom::p(id as f32 * 4.0, 60.0), ..Default::default() };
    prj.pages[0].symbols = vec![symbol(11, "-K1"), symbol(12, "-K2")];
    properties::set(&mut prj, &Object::Device("-K1".into()), SITE, "Hall 7").unwrap();
    let mut kit = PropertiesKit::new(prj, 0);
    kit.editor.selection = [12].into();
    kit.tab = PropTab::Properties;
    kit.grids.device_grid.filter = SITE.into();
    kit.grids.device_grid.all = true;
    kit.grids.function_grid.filter = "no such property".into();
    kit
}

fn pane(kit: &mut PropertiesKit, ui: &mut egui::Ui) {
    let idx = kit.session.index.clone();
    let out = properties_pane(kit.state(), &idx, ui);
    assert!(out.messages.is_empty(), "{:?}", out.messages);
}

/// Draws the pane until `done`: an editor answers beside the window.
fn wait(ctx: &egui::Context, kit: &mut PropertiesKit, done: impl Fn(&PropertiesKit, &[String]) -> bool) {
    for _ in 0..2000 {
        let (_, texts) = frame(ctx, Vec::new(), &mut |ui| pane(kit, ui));
        if done(kit, &texts.into_iter().map(|(t, _)| t).collect::<Vec<_>>()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no answer");
}

fn site(kit: &PropertiesKit) -> String {
    properties::stored(&kit.session.prj, &Object::Device("-K2".into()), SITE).unwrap_or_default().into_owned()
}

#[test]
fn a_value_offered_is_written_in_one_undo_step() {
    let mut kit = kit();
    let ctx = egui::Context::default();
    click_icon(&ctx, "Mounting sites the project uses", &mut |ui| pane(&mut kit, ui));
    wait(&ctx, &mut kit, |_, texts| texts.iter().any(|t| t == "Hall 7"));
    assert_eq!((site(&kit).as_str(), kit.session.has_open_ops()), ("", false), "opening the list writes nothing");
    click(&ctx, "Hall 7", Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!(site(&kit), "Hall 7");
    kit.one_step();
}

#[test]
fn a_dialog_is_asked_once_and_keeps_its_error_until_it_gives_a_value() {
    let mut kit = kit();
    let (forms, values) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    kit.plugins.add(&Halls { forms: forms.clone(), values: values.clone() }, Origin::BuiltIn).unwrap();
    let ctx = egui::Context::default();
    click_icon(&ctx, "Pick a hall", &mut |ui| pane(&mut kit, ui));
    wait(&ctx, &mut kit, |_, texts| ["Which hall?", "9"].iter().all(|w| texts.iter().any(|t| t == w)));
    for _ in 0..5 {
        frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    }
    assert_eq!((forms.load(Ordering::SeqCst), values.load(Ordering::SeqCst)), (1, 0), "asked once, not in every frame");
    click(&ctx, "OK", Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    wait(&ctx, &mut kit, |_, texts| texts.iter().any(|t| t == "The hall is closed"));
    assert_eq!(site(&kit), "");
    click(&ctx, "OK", Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    wait(&ctx, &mut kit, |kit, _| site(kit) == "Hall 9");
    kit.one_step();
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    assert!(texts.iter().all(|(t, _)| t != "Which hall?"), "the dialog is closed");
    assert_eq!((forms.load(Ordering::SeqCst), values.load(Ordering::SeqCst)), (1, 2));
}
