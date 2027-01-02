use super::*;
use openecraft_core::model::ReportKind;

/// A project with a type of its own on the schematic and one on the overview page.
fn project() -> Project {
    let own = |key: &str, name: &str, base: &str| PageType { key: key.into(), name: name.into(), base: base.into(), ..Default::default() };
    Project { page_types: vec![own("draft", "Draft", "schematic"), own("map", "Area map", "overview")], ..Default::default() }
}

#[test]
fn the_types_of_a_page_are_in_alphabetical_order_with_those_of_the_project_for_its_kind() {
    let prj = project();
    let reports = [(ReportId::from(ReportKind::DeviceList), "Device list".to_string())];
    let page = Page::new(1, "1", "", PageKind::Schematic);
    let choices = page_choices(&prj, &page, &reports);
    let labels: Vec<&str> = choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Cover", "Document", "Draft", "Graphics", "Overview", "Report: Device list", "Schematic"]);
    assert_eq!((choices[2].kind, choices[2].page_type.key.as_str()), (PageKind::Schematic, "draft"));
    let overview = Page::new(2, "2", "", PageKind::Overview);
    let labels: Vec<String> = page_choices(&prj, &overview, &[]).into_iter().map(|c| c.label).collect();
    assert_eq!(labels, ["Area map", "Cover", "Document", "Graphics", "Overview", "Schematic"]);
}

#[test]
fn the_new_page_menu_offers_every_type() {
    let mut prj = project();
    let labels = |prj: &Project| new_page_types(prj).into_iter().map(|(label, _)| label).collect::<Vec<_>>();
    let all = labels(&prj);
    assert_eq!(all.len(), page_types::BUILTIN.len() + 2);
    assert!(all.is_sorted_by(|a, b| cmp_titles(a, b).is_le()), "{all:?}");
    assert!(all.iter().any(|l| l == "New page of type Draft") && all.iter().any(|l| l == "New cover sheet"));
    // A built-in type the project names.
    prj.page_types.push(PageType { name: "Plant schematic".into(), ..page_types::builtin("schematic").unwrap() });
    let all = labels(&prj);
    assert!(all.iter().any(|l| l == "New page of type Plant schematic") && !all.iter().any(|l| l == "New schematic page"));
}

#[test]
fn templates_stand_below_their_type() {
    let mut prj = project();
    prj.page_templates.push(PageTemplate { name: "Mine".into(), type_key: "draft".into(), ..Default::default() });
    let groups: Vec<(String, usize)> = templates_by_type(&prj).into_iter().map(|(t, list)| (t.title(), list.len())).collect();
    let titles: Vec<&str> = groups.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(titles, ["Cover", "Document", "Draft", "Graphics", "Overview", "Schematic"]);
    assert_eq!(groups[2].1, 1);
    let draft = template_type(&prj, &prj.page_templates[0]);
    assert_eq!(template_type_label(PageKind::Schematic, &draft), "Draft – interactive");
    assert_eq!(template_type_label(PageKind::Schematic, &page_types::builtin("schematic").unwrap()), "Schematic (multi-line) – interactive");
}
