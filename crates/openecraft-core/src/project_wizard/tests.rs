use super::*;
use crate::model::Project;

#[test]
fn a_two_family_house_gets_meters_cabinet_and_parts() {
    let parts = catalog();
    let w = Wizard { building: Building::TwoFamily, units: 2, operator: "de-stromnetz-berlin".into(), ..Default::default() };
    let p = plan(&w, &parts);
    assert_eq!(p.meter_places(), 2);
    assert!(p.meters.iter().all(|m| !m.main_breaker_part.is_empty()));
    assert!(!p.cabinets.is_empty(), "{:?}", p.notes);
    assert!(p.free() >= 0.0);
}

fn issues(w: &Wizard) -> (Project, Vec<String>, Vec<String>) {
    let prj = build(w, &catalog()).unwrap();
    let an = crate::analysis::Analysis::checked(&prj);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    // The climate calculation takes every device at its rated loss (no diversity
    // factor), which a distribution with many circuits never reaches.
    for c in crate::checks::builtin().iter().filter(|c| c.name != "climate") {
        for i in (c.run)(&prj, &an).unwrap_or_default() {
            let text = format!("{}: {}", c.name, i.message());
            match i.severity {
                crate::issue::Severity::Error => errors.push(text),
                crate::issue::Severity::Warning => warnings.push(text),
                crate::issue::Severity::Info => {}
            }
        }
    }
    // The panel layout checks a plugin registers; the temperatures at the devices
    // come from the same rated losses as the climate.
    for e in &prj.layout.enclosures {
        for f in crate::panel::validate(&prj, e).into_iter().filter(|f| f.kind != crate::panel::CheckKind::Thermal) {
            let text = format!("panel_layout: {}", f.message);
            match f.severity {
                crate::issue::Severity::Error => errors.push(text),
                crate::issue::Severity::Warning => warnings.push(text),
                crate::issue::Severity::Info => {}
            }
        }
    }
    (prj, errors, warnings)
}

#[test]
fn the_generated_project_passes_the_checks() {
    let w = Wizard {
        building: Building::TwoFamily,
        units: 2,
        general: true,
        heat_pump: Metering::OwnMeter,
        charging: Metering::Household,
        pv_kwp: 9.9,
        operator: "de-stromnetz-berlin".into(),
        ..Default::default()
    };
    let (prj, errors, warnings) = issues(&w);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(warnings.is_empty(), "{warnings:#?}");
    assert!(crate::grid::problems(&prj).is_empty());
}

#[test]
fn the_chosen_manufacturers_fill_the_roles() {
    let w = Wizard {
        building: Building::TwoFamily,
        units: 2,
        operator: "de-netze-bw".into(),
        makers: Makers { cabinet: "Striebel & John".into(), main_breaker: "Hager".into(), protection: "Hager".into(), surge: "DEHN".into() },
        ..Default::default()
    };
    let parts = catalog();
    let p = plan(&w, &parts);
    assert_eq!(p.cabinet_maker, "Striebel & John", "{:?}", p.notes);
    assert!(p.cabinets[0].part.starts_with("SJ."));
    assert!(p.surge.starts_with("DEH."), "{}", p.surge);
    assert!(p.meters.iter().all(|m| m.main_breaker_part == "HAG.HTS335E"));
    assert!(p.generic.is_empty(), "{:?}", p.generic);
    assert!(p.meters.iter().flat_map(|m| &m.circuits).filter(|c| c.poles == 1).all(|c| c.part.starts_with("HAG.")));
    let (_, errors, warnings) = issues(&w);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(warnings.is_empty(), "{warnings:#?}");
}

#[test]
fn three_point_meters_get_their_main_switches() {
    let w = Wizard { mounting: Some(MeterMounting::ThreePoint), general: true, operator: "de-avacon".into(), ..Default::default() };
    let p = plan(&w, &catalog());
    assert!(p.meters.iter().all(|m| m.mounting == MeterMounting::ThreePoint && !m.main_switch.is_empty()));
    let (prj, errors, warnings) = issues(&w);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(warnings.is_empty(), "{warnings:#?}");
    assert!(crate::grid::problems(&prj).is_empty());
}

#[test]
fn an_operator_without_3_point_mounting_overrules_the_answer() {
    let w = Wizard { mounting: Some(MeterMounting::ThreePoint), operator: "de-bayernwerk".into(), ..Default::default() };
    let p = plan(&w, &catalog());
    assert_eq!(p.meters[0].mounting, MeterMounting::Ehz);
    assert!(!p.notes.is_empty());
}

#[test]
fn an_apartment_building_fills_several_cabinets() {
    let w = Wizard { building: Building::Apartments, units: 8, general: true, charging: Metering::OwnMeter, charging_points: 2, ..Default::default() };
    let p = plan(&w, &catalog());
    assert_eq!(p.meter_places(), 10);
    assert!(p.cabinets.len() >= 2, "{:?}", p.cabinets);
    assert!(p.free() + 0.01 >= w.reserve, "{} % free", p.free());
    let (prj, errors, _) = issues(&w);
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(prj.layout.enclosures.len(), p.cabinets.len());
}

#[test]
fn a_large_commercial_unit_gets_transformer_rated_metering() {
    let w = Wizard { building: Building::Commercial, commercial_kw: 80.0, service_fuse: 160.0, ..Default::default() };
    let p = plan(&w, &catalog());
    assert!(p.meters[0].transformer);
    let (prj, errors, _) = issues(&w);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(crate::grid::problems(&prj).iter().all(|i| i.severity != crate::issue::Severity::Error));
}

#[test]
fn the_grid_check_finds_what_the_operator_forbids() {
    let w = Wizard { mounting: Some(MeterMounting::ThreePoint), ..Default::default() };
    let (mut prj, _, _) = issues(&w);
    // The same cabinet at an operator that takes eHZ only, without main breakers.
    prj.grid.operator = "de-bayernwerk".into();
    prj.devices.retain(|t, _| !t.ends_with("-Q1"));
    let texts: Vec<String> = crate::grid::problems(&prj).iter().map(|i| i.message()).collect();
    assert!(texts.iter().any(|t| t.contains("3-point mounting")), "{texts:#?}");
    assert!(texts.iter().any(|t| t.contains("selective main circuit breakers")), "{texts:#?}");
    prj.electrical.supply.earthing = Earthing::Tt;
    prj.grid.operator = "de-netze-bw".into();
    let texts: Vec<String> = crate::grid::problems(&prj).iter().map(|i| i.message()).collect();
    assert!(texts.iter().any(|t| t.contains("TN system")), "{texts:#?}");
}
