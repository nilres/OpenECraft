use super::*;
use openecraft_core::model::{Project, SymbolInst, Wire};
use openecraft_core::netlist::PinRef;

/// An input wired to a terminal.
fn session() -> Session {
    let mut prj = Project::default();
    for (id, sym, tag, label, y) in [(30, "plc_in", "-A1", "I10.4", 20.0), (31, "term", "-X1", "1", 60.0)] {
        let pins = prj.symbol(sym).unwrap().pins.iter().map(|p| p.label.to_string()).collect();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pins, pos: openecraft_core::geom::p(40.0, y), ..Default::default() });
    }
    let last = prj.symbol("plc_in").unwrap().pins.len() - 1;
    let [a, b] = [PinRef { page: 0, sym: 0, pin: last }, PinRef { page: 0, sym: 1, pin: 0 }].map(|x| x.world(&prj).unwrap());
    prj.pages[0].wires.push(Wire { id: 40, a, b, ..Default::default() });
    Session::new(prj, None)
}

#[test]
fn a_scheme_is_saved_renamed_run_and_removed_in_one_step_each() {
    let plugins = Plugins::new(Vec::<String>::new());
    let (mut s, mut form, mut out) = (session(), Form::default(), PlcOut::default());
    let before = s.prj.clone();
    let group = |of, format: &str| Group { of, extent: Extent::Net, format: format.into() };
    form.scheme = PointNumbering { name: "GOST".into(), groups: vec![group(Numbered::Terminals, "{address}"), group(Numbered::Devices, "{letter}{byte}")], beyond: vec![Beyond::Terminals] };
    let args = form.args();
    save(&mut s, &plugins, &mut form, args, &mut out);
    assert_eq!((form.of.as_str(), s.prj.library_plc_numbering_scheme("GOST").unwrap()), ("GOST", &form.scheme));
    form.scheme.name = "Plant".into();
    let args = form.args();
    save(&mut s, &plugins, &mut form, args, &mut out);
    assert_eq!((form.of.as_str(), schemes(&s.prj).len()), ("Plant", 1), "renamed, not added");
    let args = form.run_args(true);
    run(&mut s, &plugins, &mut form, args, &mut out);
    assert_eq!(form.preview.as_ref().unwrap()["numbered"][0]["new"], "I10.4");
    assert_eq!(s.prj.pages[0].symbols[1].label, "1", "a preview changes nothing");
    let args = form.run_args(false);
    run(&mut s, &plugins, &mut form, args, &mut out);
    assert_eq!((s.prj.pages[0].symbols[1].label.as_str(), form.preview.is_none(), out.told.len()), ("I10.4", true, 1));
    save(&mut s, &plugins, &mut form, json!({ "name": "Plant", "remove": true }), &mut out);
    assert!(form.of.is_empty() && schemes(&s.prj).is_empty());
    for _ in 0..4 {
        s.undo();
    }
    assert!(*s.prj == before, "four steps");
}

#[test]
fn a_scheme_that_cannot_number_is_refused_and_stays_in_the_form() {
    let plugins = Plugins::new(Vec::<String>::new());
    let (mut s, mut form, mut out) = (session(), Form::default(), PlcOut::default());
    form.scheme = PointNumbering { name: "Bad".into(), groups: vec![Group { format: "{page}".into(), ..Default::default() }], ..Default::default() };
    let args = form.args();
    save(&mut s, &plugins, &mut form, args, &mut out);
    assert!(form.scheme.name == "Bad" && out.told.iter().any(Result::is_err) && schemes(&s.prj).is_empty());
}

/// The texts the tab draws, once the first frames have measured its grids, and how much it asked for.
fn drawn(s: &Session, form: &mut Form) -> (Vec<String>, usize) {
    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(all) => all.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    let (mut out, mut asked) = (Vec::new(), 0);
    for _ in 0..3 {
        let mut actions = Vec::new();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 900.0))), ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| show(s, form, ui, &mut actions));
        out.clear();
        std::mem::take(&mut full.shapes).iter().for_each(|s| texts(&s.shape, &mut out));
        full.drop_without_applying_deltas();
        asked += actions.len();
    }
    (out, asked)
}

#[test]
fn the_tab_shows_an_example_of_a_format_and_the_preview() {
    let plugins = Plugins::new(Vec::<String>::new());
    let (mut s, mut form, mut out) = (session(), Form::default(), PlcOut::default());
    let (texts, _) = drawn(&s, &mut form);
    assert!(texts.iter().any(|t| t == "New scheme") && !texts.iter().any(|t| t == "Preview"), "no scheme, nothing to run: {texts:?}");
    form.scheme = PointNumbering { name: "GOST".into(), groups: vec![Group { of: Numbered::Terminals, extent: Extent::Net, format: "{byte:3}/{bit}".into() }], ..Default::default() };
    let args = form.args();
    save(&mut s, &plugins, &mut form, args, &mut out);
    let args = form.run_args(true);
    run(&mut s, &plugins, &mut form, args, &mut out);
    let before = s.prj.clone();
    let (texts, asked) = drawn(&s, &mut form);
    assert!(texts.iter().filter(|t| *t == "010/4").count() >= 2, "the example and the row of the preview: {texts:?}");
    assert!(asked == 0 && *s.prj == before && form.preview.is_some(), "drawing changes nothing");
}
