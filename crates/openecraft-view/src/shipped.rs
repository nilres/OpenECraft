//! The views OpenECraft ships: the devices by structure and by type, the pages by section and by
//! the page tree, the connections (numbering units) and the cables.

use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef, ViewInput, ViewLevel};
use openecraft_core::structure::FURTHER_DESIGNATIONS;
use openecraft_i18n::tr_const;

/// The shipped views; their titles and labels are English, translated where they are shown.
pub fn shipped() -> Vec<ViewDef> {
    let devices = |name: &str, title: &'static str, by: LevelKey| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::Device,
        levels: vec![ViewLevel { by }],
        inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter devices…").into(), of: vec!["device.tag".into(), FURTHER_DESIGNATIONS.into()] }],
        ..Default::default()
    };
    let pages = |name: &str, title: &'static str, by: LevelKey| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::Page,
        levels: vec![ViewLevel { by }, ViewLevel { by: LevelKey::PanelLayout }],
        ..Default::default()
    };
    vec![
        devices("devices_by_structure", tr_const!("Devices by structure"), LevelKey::Structure),
        devices("devices_by_type", tr_const!("Devices by type"), LevelKey::Type),
        pages("pages", tr_const!("Pages by section"), LevelKey::Section),
        pages("pages_by_structure", tr_const!("Pages by structure"), LevelKey::PageTree),
        ViewDef {
            name: "connections".into(),
            title: tr_const!("Connections").into(),
            root: ReportRoot::WireUnit,
            inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter connections…").into(), of: crate::WIRE_NAMES.iter().map(|n| n.to_string()).collect() }],
            ..Default::default()
        },
        ViewDef { name: "cables".into(), title: tr_const!("Cables").into(), root: ReportRoot::Cable, ..Default::default() },
    ]
}
