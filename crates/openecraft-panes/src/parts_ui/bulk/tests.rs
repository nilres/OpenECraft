use super::*;

fn part(number: &str, voltage: &str) -> Part {
    Part { number: number.into(), voltage: voltage.into(), ..Default::default() }
}

fn checked(source: Source) -> PartsUi {
    PartsUi {
        source,
        checked_source: source,
        selected: Some("T.A".into()),
        checked_parts: ["T.A", "T.B", "T.C"].map(String::from).into(),
        bulk: Bulk { shown: Some(Shown::Paste), areas: [Area::Technical].into(), ..Default::default() },
        ..Default::default()
    }
}

#[test]
fn the_data_of_the_selected_part_go_on_the_checked_ones_of_the_list_shown() {
    let list = || [part("T.A", "400 V"), part("T.B", "230 V"), part("T.C", "400 V"), part("T.D", "24 V")];
    for source in [Source::Database, Source::Project] {
        let (mut db, mut prj) = (PartsDb::new(list().to_vec()), Project { parts: list().to_vec(), ..Default::default() });
        assert_eq!(checked(source).paste_checked("T.A", &mut db, &mut prj), 1, "one had the value already");
        let volts = |parts: &[Part]| ["T.B", "T.D"].map(|n| parts.iter().find(|p| p.number == n).unwrap().voltage.clone());
        let (changed, other) = match source {
            Source::Database => (volts(&db.to_vec()), volts(&prj.parts)),
            Source::Project => (volts(&prj.parts), volts(&db.to_vec())),
        };
        assert_eq!((changed, other), (["400 V".to_string(), "24 V".into()], ["230 V".to_string(), "24 V".into()]));
    }
}

#[test]
fn the_cards_are_drawn_and_close_without_their_parts() {
    let mut prj = Project { parts: vec![part("T.A", "400 V"), part("T.B", "230 V"), Part { variant_of: "T.A".into(), variant: "1".into(), ..part("T.C", "") }], ..Default::default() };
    let mut db = PartsDb::default();
    let ctx = egui::Context::default();
    let mut ui_of = |ui_state: &mut PartsUi| {
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| _ = ui_state.manager(ui, &mut db, &mut prj, None));
            out.textures_delta.clear();
        }
    };
    for shown in [Shown::Paste, Shown::Compare, Shown::Copy] {
        let mut state = checked(Source::Project);
        state.bulk.shown = Some(shown);
        state.bulk.copy = ("T.A".into(), "T.A_COPY".into(), ["T.C".to_string()].into());
        ui_of(&mut state);
        assert!(state.bulk.shown == Some(shown));
        state.checked_parts.clear();
        state.selected = None;
        ui_of(&mut state);
        assert!(state.bulk.shown.is_none());
    }
}

#[test]
fn a_part_with_variants_is_copied_with_those_chosen_in_the_card() {
    let variant = |n: &str| Part { number: n.into(), variant_of: "T.A".into(), variant: n.into(), ..Default::default() };
    let list = || vec![part("T.A", "400 V"), variant("T.A-1"), variant("T.A-2"), part("T.C", "")];
    for source in [Source::Database, Source::Project] {
        let (mut db, mut prj) = (PartsDb::new(list()), Project { parts: list(), ..Default::default() });
        let mut state = PartsUi { source, selected: Some("T.C".into()), ..Default::default() };
        state.copy_part("T.C", &mut db, &mut prj);
        assert!(state.bulk.shown.is_none() && state.selected.as_deref() == Some("T.C_COPY"), "without variants at once");
        state.selected = Some("T.A".into());
        state.copy_part("T.A", &mut db, &mut prj);
        let (number, to, along) = state.bulk.copy.clone();
        assert!(state.bulk.shown == Some(Shown::Copy) && along.len() == 2 && state.selected.as_deref() == Some("T.A"));
        state.copy_with(&number, &to, &["T.A-2".into()], &mut db, &mut prj);
        let all = match source {
            Source::Database => db.to_vec(),
            Source::Project => prj.parts.clone(),
        };
        let made: Vec<(&str, &str)> = all[5..].iter().map(|p| (p.number.as_str(), p.variant_of.as_str())).collect();
        assert_eq!(made, [("T.A_COPY", ""), ("T.A_COPY-2", "T.A_COPY")]);
    }
}

#[test]
fn a_candidate_chosen_in_the_comparison_becomes_the_part_of_the_device() {
    let prj = Project::default();
    let db = PartsDb::new(vec![part("T.A", "400 V"), part("T.B", "230 V"), part("T.C", "")]);
    let ctx = egui::Context::default();
    let mut state = PartsUi::default();
    state.select_for("-K1");
    // The texts drawn in a frame with these events, and what was chosen.
    let mut frame = |state: &mut PartsUi, events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, ..Default::default() };
        let mut choice = None;
        let out = ctx.run_ui(input, |ui| choice = state.selector(&ui.ctx().clone(), &db, &prj));
        let texts: Vec<(String, egui::Pos2)> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect().center())),
            _ => None,
        }).collect();
        out.drop_without_applying_deltas();
        (texts, choice)
    };
    let mut click = |state: &mut PartsUi, text: &str, after: Option<&str>| {
        for _ in 0..3 {
            frame(state, Vec::new());
        }
        let (texts, _) = frame(state, Vec::new());
        let from = after.map_or(0, |a| texts.iter().position(|(t, _)| t == a).expect("drawn before it"));
        let pos = texts[from..].iter().find(|(t, _)| t.trim() == text).unwrap_or_else(|| panic!("{text} is not drawn: {texts:?}")).1;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], Vec::new()].into_iter().filter_map(|events| frame(state, events).1).last()
    };
    state.candidates.checked = ["T.A", "T.B"].map(String::from).into();
    assert!(click(&mut state, tr("Compare parts"), None).is_none() && state.candidates.shown);
    assert!(click(&mut state, "T.B", Some(tr("Choose"))).is_none());
    assert_eq!(state.sel_part.as_deref(), Some("T.B"));
    let choice = click(&mut state, tr("Add to device"), None).expect("chosen");
    assert_eq!((choice.tag.as_str(), choice.number.as_str(), choice.replace), ("-K1", "T.B", None));
    // The next selection starts without them.
    state.select_for("-K2");
    assert!(state.candidates.checked.is_empty() && !state.candidates.shown);
}
