use super::*;
use openecraft_core::panel::{ItemGroup, ItemKind};

fn cabinet() -> Enclosure {
    let item = |id: u64, group: u64| PanelItem { id, group, kind: ItemKind::Accessory, x: 100.0 * id as f32, y: 50.0, w: 50.0, h: 50.0, d: 20.0, ..Default::default() };
    let on_it = PanelItem { mounted_on: 1, mounting_explicit: true, ..item(3, 0) };
    Enclosure { id: 9, width: 700.0, height: 900.0, items: vec![item(1, 30), item(2, 30), on_it, item(4, 0)], groups: vec![ItemGroup { id: 30, ..Default::default() }], ..Default::default() }
}

#[test]
fn only_a_whole_group_is_taken_by_its_handle() {
    let e = cabinet();
    let group = |ids: &[u64]| taken(&e, &[], &ids.iter().copied().collect()).map(|t| t.0);
    assert_eq!((group(&[1, 2]), group(&[1, 2, 3])), (Some(30), Some(30)));
    assert_eq!((group(&[1]), group(&[1, 3]), group(&[1, 2, 4]), group(&[3, 4])), (None, None, None, None));
}

#[test]
fn drawing_the_rows_changes_nothing() {
    let mut e = cabinet();
    let before = e.clone();
    let mut shown = false;
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        rows(ui, &mut e, &[], &[1, 2]);
        shown = ui.min_rect().height() > 1.0;
    });
    out.textures_delta.clear();
    assert!(shown);
    assert_eq!(e, before);
}
