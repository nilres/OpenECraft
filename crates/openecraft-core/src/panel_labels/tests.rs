use super::*;
use crate::model::panel_labels::{LabelRule, Labelled};
use crate::model::{Page, PageKind};

fn scheme(name: &str, rules: Vec<LabelRule>) -> PanelLabelScheme {
    PanelLabelScheme { name: name.into(), rules }
}

fn text(item: Labelled, format: &str) -> LabelRule {
    LabelRule { format: format.into(), ..LabelRule::new(item) }
}

#[test]
fn a_scheme_that_cannot_be_drawn_is_refused() {
    let prj = Project::new_default();
    let refused = |s: PanelLabelScheme| check(&prj, &s).unwrap_err();
    assert!(check(&prj, &scheme("A", vec![text(Labelled::Device, "item.short_tag & \" \" & device.function_text"), text(Labelled::Duct, "\"L = \" & item.length & part.number")])).is_ok());
    refused(scheme(" ", Vec::new()));
    refused(scheme("A", vec![LabelRule::new(Labelled::Rail), LabelRule::new(Labelled::Rail)]));
    refused(scheme("A", vec![LabelRule { size: Some(0.0), ..LabelRule::new(Labelled::Rail) }]));
    refused(scheme("A", vec![LabelRule { padding: f32::NAN, ..LabelRule::new(Labelled::Rail) }]));
    assert!(refused(scheme("A", vec![text(Labelled::Duct, "item.colour")])).contains("item.colour"));
    assert!(refused(scheme("A", vec![text(Labelled::Duct, "device.tag")])).contains("device.tag"), "a duct is no device");
    refused(scheme("A", vec![text(Labelled::Duct, "item.length &")]));
}

#[test]
fn a_scheme_in_use_or_of_a_standard_stays() {
    let mut prj = Project::new_default();
    set(&mut prj, scheme("Own", Vec::new())).unwrap();
    set(&mut prj, scheme("Own", vec![text(Labelled::Duct, "item.length")])).unwrap();
    assert_eq!(prj.panel_label_schemes.len(), 1, "replaced");
    let mut page = Page::new(77, "M1", "", PageKind::Mounting(1));
    page.label_scheme = "Own".into();
    prj.pages.push(page);
    assert!(remove(&mut prj, "Own").unwrap_err().contains("M1"));
    prj.pages.pop();
    remove(&mut prj, "Own").unwrap();
    assert!(prj.panel_label_schemes.is_empty() && remove(&mut prj, "Own").is_err());
    // The company's scheme goes before one of the project.
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().panel_label_scheme.push(scheme("House", Vec::new()));
    assert!(set(&mut prj, scheme("House", Vec::new())).unwrap_err().contains("acme"));
    assert_eq!(schemes(&prj).len(), 1);
}
