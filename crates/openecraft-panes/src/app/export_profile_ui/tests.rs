use super::*;
use crate::test_steps::{click, last_step, one_step, refused, texts_seen};

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

fn form(exporter: &str) -> ExportForm {
    let exporter = openecraft_api::Plugins::new(Vec::<String>::new()).exporter(exporter).cloned().unwrap();
    let texts = exporter.params.iter().map(|p| if p.name == "page" { "1".to_string() } else { String::new() }).collect();
    ExportForm { exporter, lang: None, texts, name: String::new(), charset: None }
}

fn set(form: &mut ExportForm, name: &str, value: &str) {
    let i = form.exporter.params.iter().position(|p| p.name == name).unwrap();
    form.texts[i] = value.into();
}

fn get<'a>(form: &'a ExportForm, name: &str) -> &'a str {
    &form.texts[form.exporter.params.iter().position(|p| p.name == name).unwrap()]
}

#[test]
fn the_settings_of_the_window_are_kept_as_a_profile_and_taken_from_it() {
    let mut s = session();
    let mut f = form("pdf");
    f.name = " Customer ".into();
    f.lang = Some("de".into());
    set(&mut f, "read_only", "true");
    set(&mut f, "style", CHOSEN);
    set(&mut f, "since", "=A");
    set(&mut f, "password", "secret");
    let told = one_step(&mut s, "set_export_profile", |s| profile_step(s, &mut f, "1", ProfileAsk::Save)).unwrap().unwrap();
    assert!(told.contains("Customer") && told.contains("password"), "{told}");
    let p = interchange::profile(&s.prj, "Customer").unwrap().clone();
    assert_eq!((p.exporter.as_str(), p.language.as_str()), ("pdf", "de"));
    assert_eq!(p.options.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), [("read_only", "true"), ("since", "A"), ("style", "")]);
    // Another window takes them; the password typed there stays.
    let mut other = form("pdf");
    set(&mut other, "password", "typed");
    set(&mut other, "pages", "3");
    assert_eq!(profile_step(&mut s, &mut other, "1", ProfileAsk::Choose("Customer".into())), Ok(None));
    assert_eq!((get(&other, "read_only"), get(&other, "style"), get(&other, "since"), get(&other, "pages"), get(&other, "password")), ("true", CHOSEN, "=A", "", "typed"));
    assert_eq!((other.name.as_str(), other.lang.as_deref()), ("Customer", Some("de")));
    // Saved again without a change nothing is lost.
    set(&mut other, "password", "");
    assert_eq!(kept(&s.prj, &other, "1").unwrap(), p);
    one_step(&mut s, "remove_export_profile", |s| profile_step(s, &mut other, "1", ProfileAsk::Delete)).unwrap();
    assert!(interchange::profiles(&s.prj).is_empty() && other.name.is_empty());
    assert_eq!(last_step(&s), "remove_export_profile");
}

#[test]
fn a_profile_takes_the_page_open_a_named_page_or_all_pages() {
    let s = session();
    let mut f = form("dxf");
    f.name = "Drawing".into();
    let page = |f: &ExportForm| kept(&s.prj, f, "1").unwrap().options.get("page").cloned();
    assert_eq!(page(&f), None, "the page open when it runs");
    set(&mut f, "page", "2");
    assert_eq!(page(&f).as_deref(), Some("2"));
    set(&mut f, "page", "");
    assert_eq!(page(&f).as_deref(), Some(""), "all pages");
    // The window shows them as they are.
    for (options, shown) in [(vec![], "5"), (vec![("page", "2")], "2"), (vec![("page", "")], ""), (vec![("working_section", "third")], "")] {
        let options = options.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        fill(&mut f, &ExportProfile { name: "P".into(), exporter: "dxf".into(), options, ..Default::default() }, "5").unwrap();
        assert_eq!(get(&f, "page"), shown);
    }
}

#[test]
fn a_profile_of_another_export_is_not_replaced_and_wrong_values_are_refused() {
    let mut s = session();
    let mut pdf = form("pdf");
    pdf.name = "Customer".into();
    profile_step(&mut s, &mut pdf, "1", ProfileAsk::Save).unwrap();
    let mut dxf = form("dxf");
    dxf.name = "Customer".into();
    assert!(refused(&mut s, |s| profile_step(s, &mut dxf, "1", ProfileAsk::Save)).contains("Customer"));
    set(&mut pdf, "read_only", "perhaps");
    assert!(refused(&mut s, |s| profile_step(s, &mut pdf, "1", ProfileAsk::Save)).contains("read_only"));
    pdf.name = " ".into();
    set(&mut pdf, "read_only", "");
    refused(&mut s, |s| profile_step(s, &mut pdf, "1", ProfileAsk::Save));
}

#[test]
fn a_profile_keeps_the_characters_of_its_target() {
    let mut s = session();
    let charset = Charset { max_len: Some(8), ..openecraft_core::plc::identifier() };
    let p = ExportProfile { name: "S7".into(), exporter: "plc_table".into(), charset: Some(charset.clone()), ..Default::default() };
    edit_copy(&mut s, "set_export_profile", |prj| interchange::put_profile(prj, p)).unwrap();
    let mut f = form("plc_table");
    f.name = "S7".into();
    assert_eq!(kept(&s.prj, &f, "1").unwrap().charset, Some(charset.clone()), "typed, not chosen");
    profile_step(&mut s, &mut f, "1", ProfileAsk::Choose("S7".into())).unwrap();
    assert_eq!(f.charset, Some(charset));
}

#[test]
fn the_window_lists_the_profiles_of_its_export_only() {
    let mut s = session();
    for (name, exporter) in [("Customer", "pdf"), ("Drawing", "dxf")] {
        let p = ExportProfile { name: name.into(), exporter: exporter.into(), ..Default::default() };
        edit_copy(&mut s, "set_export_profile", |prj| interchange::put_profile(prj, p)).unwrap();
    }
    let f = form("pdf");
    assert_eq!(profiles(&s.prj, &f.exporter).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Customer"]);
}

#[test]
fn the_row_saves_under_the_name_typed_and_offers_to_delete_a_profile_it_knows() {
    let mut s = session();
    let mut f = form("pdf");
    f.name = "Customer".into();
    let ctx = egui::Context::default();
    let draw = |ui: &mut egui::Ui, prj: &Project, f: &mut ExportForm| egui::Grid::new("rows").show(ui, |ui| profile_rows(ui, prj, f)).inner;
    let seen = texts_seen(&ctx, |ui| drop(draw(ui, &s.prj, &mut f)));
    assert!(!seen.iter().any(|t| t == "Delete"), "{seen:?}");
    assert_eq!(click(&ctx, "Save", |ui| draw(ui, &s.prj, &mut f)), Some(ProfileAsk::Save));
    profile_step(&mut s, &mut f, "1", ProfileAsk::Save).unwrap();
    assert_eq!(click(&ctx, "Delete", |ui| draw(ui, &s.prj, &mut f)), Some(ProfileAsk::Delete));
}
