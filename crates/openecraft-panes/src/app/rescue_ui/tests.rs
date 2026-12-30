use super::*;

/// The copy is offered once every value only the user knows is a number.
#[test]
fn the_copy_waits_for_the_values_only_the_user_knows() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.electrical.supply.voltage = f32::NAN;
    prj.cables[0].diameter = f32::NAN;
    prj.pages[1].symbols[0].pos.x = f32::INFINITY;
    let mut st = RescueUi::new(Rescue::of_project(&prj).unwrap().unwrap(), "Plant".into());
    assert!(st.file_name("oec").contains("Plant") && st.values().is_none());
    // Nobody knows the diameter of the cable.
    assert!(prj.cables[0].length.is_finite());
    st.set_lacking("cables[0].diameter");
    for (text, taken) in [("", None), ("400 V", None), ("1e39", None), ("nan", None), (" 400,5 ", Some(Some(400.5))), ("400", Some(Some(400.0)))] {
        st.set_value("electrical.supply.voltage", text);
        assert_eq!(st.values().map(|v| v["electrical.supply.voltage"]), taken, "{text}");
    }
    let ctx = egui::Context::default();
    let mut step = None;
    ctx.run_ui(egui::RawInput::default(), |ui| step = Some(st.ui(ui))).drop_without_applying_deltas();
    assert_eq!(step, Some(Step::Stay));
    let (copy, lines) = st.rescue().copy(&st.values().unwrap(), "Ann", "2026-12-28").unwrap();
    assert!(copy.checked_json().is_ok() && lines.len() == 3);
}
