use super::super::testkit::{click, click_icon, click_nth, frame};
use super::*;
use openecraft_core::parts::Part;

#[test]
fn a_preset_the_library_has_no_more_is_not_offered() {
    let value_sets = vec![macros::ValueSet { name: "Triple".into(), ..Default::default() }];
    let macro_lib = MacroLibrary { macros: vec![Macro { name: "Socket".into(), value_sets, ..Default::default() }], ..Default::default() };
    let (mut prj, parts_db, center) = (Project::default(), PartsDb::default(), InsertCenter::default());
    let title = |prj: &Project, preset: &str| {
        let entries = Entries { prj, macro_lib: &macro_lib, parts_db: &parts_db, center: &center, placing: None };
        entries.entry_texts(&Entry::Preset("Socket".into(), preset.into())).map(|t| t.0)
    };
    assert_eq!((title(&prj, "Triple").as_deref(), title(&prj, "Quad")), (Some("Socket: Triple"), None));
    // The presets are those of the macro that is inserted: here that of a standard.
    let value_sets = vec![macros::ValueSet { name: "Quad".into(), ..Default::default() }];
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(Macro { name: "Socket".into(), value_sets, ..Default::default() }.into());
    prj.standards.order = vec!["acme".into()];
    assert_eq!((title(&prj, "Triple"), title(&prj, "Quad").as_deref()), (None, Some("Socket: Quad")));
}

#[test]
fn a_click_on_an_entry_is_asked_of_the_window_and_a_favorite_kept_by_the_pane() {
    let mut prj = openecraft_core::sample::demo_project();
    let functions = prj.parts.iter().find(|p| !p.functions.is_empty()).expect("a part with functions").functions.clone();
    prj.parts.push(Part { number: "TEST-4711".into(), functions, ..Default::default() });
    let session = Session::new(prj, None);
    let (macros, db) = (MacroLibrary::default(), PartsDb::default());
    let mut center = InsertCenter { query: "TEST-4711".into(), ..Default::default() };
    let (mut catalog, mut unplaced) = (CatalogCache::default(), Default::default());
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| {
        let mut st = InsertState { center: &mut center, catalog: &mut catalog, unplaced: &mut unplaced };
        insert_center_pane(&session, &macros, &db, &mut st, None, ui)
    };
    // The first text is the search.
    let texts = frame(&ctx, Vec::new(), &mut draw).1;
    assert_eq!(texts.iter().filter(|(t, _)| t.contains("TEST-4711")).count(), 2, "{texts:?}");
    let entry = Entry::Part("TEST-4711".into());
    let pick = click_nth(&ctx, "TEST-4711", 1, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw).pick;
    assert!(matches!(pick, Some(Pick::Insert(e)) if e == entry));
    click_nth(&ctx, "TEST-4711", 1, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
    let out = click(&ctx, "Add to favorites", egui::Modifiers::NONE, &mut draw);
    assert!(out.pick.is_none(), "the favorites are the pane's own");
    assert!(center.is_favorite(&entry));
}

#[test]
fn a_favorite_that_is_retired_is_not_offered_until_it_is_taken_back() {
    let mut prj = Project::new_default();
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:old".into(), name: "Old lamp".into(), retired: true, ..Default::default() });
    let (macros, db, center) = (MacroLibrary::default(), PartsDb::default(), InsertCenter::default());
    let entry = Entry::Symbol("user:old".into());
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(entries.entry_texts(&entry).is_some() && !entries.offered(&entry));
    assert!(entries.offered(&Entry::Symbol("coil".into())));
    prj.symbols[0].retired = false;
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(entries.offered(&entry));
}

/// The pane in a project without parts, whose list would push the sections below out of the frame.
struct Kit {
    session: Session,
    center: InsertCenter,
    catalog: CatalogCache,
    unplaced: super::super::unplaced_pane::UnplacedPane,
    macros: MacroLibrary,
}

impl Kit {
    fn new(center: InsertCenter) -> Kit {
        let mut prj = Project::new_default();
        prj.parts.clear();
        Kit { session: Session::new(prj, None), center, catalog: Default::default(), unplaced: Default::default(), macros: MacroLibrary::default() }
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> InsertOut {
        let mut st = InsertState { center: &mut self.center, catalog: &mut self.catalog, unplaced: &mut self.unplaced };
        insert_center_pane(&self.session, &self.macros, &PartsDb::new(Vec::new()), &mut st, None, ui)
    }

    /// The texts once a section that opens or closes stands still.
    fn texts(&mut self, ctx: &egui::Context) -> Vec<String> {
        for _ in 0..3 {
            frame(ctx, Vec::new(), &mut |ui| self.draw(ui));
        }
        frame(ctx, Vec::new(), &mut |ui| self.draw(ui)).1.into_iter().map(|(t, _)| t).collect()
    }

    /// Closes the symbols, whose long tree pushes the sections below out of the frame.
    fn close_symbols(&mut self, ctx: &egui::Context) {
        click(ctx, "Symbols", egui::Modifiers::NONE, &mut |ui| self.draw(ui));
    }

    /// The titles of the sections shown, in their order.
    fn sections(&mut self, ctx: &egui::Context) -> Vec<&'static str> {
        let texts = self.texts(ctx);
        SECTIONS.iter().map(|(_, title)| *title).filter(|title| texts.iter().any(|t| t == title || t.starts_with(&format!("{title} (")))).collect()
    }
}

fn hidden(keys: &[&str]) -> InsertCenter {
    InsertCenter { favorites: vec!["symbol:coil".into()], recent: vec!["symbol:no".into()], hidden: keys.iter().map(|k| k.to_string()).collect(), ..Default::default() }
}

/// The group of the symbol tree under the pointer moves by its context menu, and by a drag onto another one of its node.
#[test]
fn a_group_of_the_symbol_tree_is_moved_by_the_menu_and_by_a_drag() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&["favorites", "recent"]));
    kit.texts(&ctx);
    let texts = frame(&ctx, Vec::new(), &mut |ui| kit.draw(ui)).1;
    let of = |start: &str| texts.iter().find(|(t, _)| t.starts_with(start)).unwrap_or_else(|| panic!("{start}: {texts:?}")).clone();
    // Nodes of one level, both closed or below each other.
    let (upper, lower) = (of("Relays, contactors ("), of("Contacts ("));
    click_nth(&ctx, &upper.0, 0, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut |ui| kit.draw(ui));
    let pick = click(&ctx, "Move down", egui::Modifiers::NONE, &mut |ui| kit.draw(ui)).pick;
    assert!(matches!(&pick, Some(Pick::MoveInTree(n, TreeTo::After(onto))) if n == "1.10.10" && onto == "1.10.20"), "moved below the next group");
    egui::Popup::close_all(&ctx);
    let at = |p: egui::Pos2| p + egui::vec2(4.0, 2.0);
    let (from, to) = (at(lower.1.min), at(upper.1.min));
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let mut pick = None;
    for events in [vec![egui::Event::PointerMoved(from)], vec![button(from, true)], vec![egui::Event::PointerMoved(from + egui::vec2(0.0, -8.0))], vec![egui::Event::PointerMoved(to)], vec![], vec![button(to, false)]] {
        pick = frame(&ctx, events, &mut |ui| kit.draw(ui)).0.pick.or(pick);
    }
    assert!(matches!(&pick, Some(Pick::MoveInTree(n, _)) if n == "1.10.20"), "dropped onto the other group");
}

/// A category of the macro tree and a macro in it move by their context menus.
#[test]
fn macros_and_categories_are_moved_by_the_menu() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&["favorites", "recent", "symbols"]));
    for (category, name) in [("Lights", "Lamp"), ("Motors", "Fan"), ("Motors", "Pump")] {
        kit.macros.upsert(Macro { name: name.into(), category: category.into(), ..Default::default() });
    }
    // The categories are open from the start.
    click(&ctx, "Macros (3)", egui::Modifiers::NONE, &mut |ui| kit.draw(ui));
    kit.texts(&ctx);
    // The number of a macro is drawn before its name.
    for (entry, n, title, expected) in [("Motors (2)", 0, "Move up", Pick::MoveMacro("Motors".into(), TreeTo::Before("Lights".into()))), ("Fan", 1, "Move down", Pick::MoveMacro("Motors.Fan".into(), TreeTo::After("Motors.Pump".into())))] {
        click_nth(&ctx, entry, n, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut |ui| kit.draw(ui));
        let pick = click(&ctx, title, egui::Modifiers::NONE, &mut |ui| kit.draw(ui)).pick;
        match (pick, expected) {
            (Some(Pick::MoveMacro(moved, to)), Pick::MoveMacro(number, there)) => assert_eq!((moved, to), (number, there)),
            _ => panic!("{entry} is not moved"),
        }
        egui::Popup::close_all(&ctx);
        kit.texts(&ctx);
    }
}

/// #2566: the menu of the pane hides a section and stays open for the next one.
#[test]
fn the_menu_chooses_the_sections_shown() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&[]));
    kit.close_symbols(&ctx);
    let all = ["Favorites", "Recently used", "Symbols", "Macros", "Devices", "Unplaced"];
    assert_eq!(kit.sections(&ctx), all);
    click_icon(&ctx, "Sections and favorites", &mut |ui| kit.draw(ui));
    for title in ["Favorites", "Macros"] {
        // The section itself comes first, then its entry in the menu.
        click_nth(&ctx, title, 1, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut |ui| kit.draw(ui));
    }
    assert_eq!(kit.center.hidden, ["favorites", "macros"].map(String::from).into());
    egui::Popup::close_all(&ctx);
    assert_eq!(kit.sections(&ctx), ["Recently used", "Symbols", "Devices", "Unplaced"]);
}

#[test]
fn a_search_finds_the_entries_of_a_hidden_section() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&["symbols", "macros"]));
    assert_eq!(kit.sections(&ctx), ["Favorites", "Recently used", "Devices", "Unplaced"]);
    kit.center.query = "series-wound".into();
    // Nothing is found in the hidden macros.
    assert_eq!(kit.sections(&ctx), ["Symbols", "Devices", "Unplaced"]);
}

#[test]
fn with_all_sections_hidden_a_button_shows_them_again() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&SECTIONS.map(|(key, _)| key)));
    assert!(kit.sections(&ctx).is_empty());
    click(&ctx, "Show all sections", egui::Modifiers::NONE, &mut |ui| kit.draw(ui));
    kit.close_symbols(&ctx);
    assert_eq!(kit.sections(&ctx).len(), SECTIONS.len());
    assert!(!kit.texts(&ctx).iter().any(|t| t == "Show all sections"));
}

/// The representations of a part chosen in the favorites are offered also when the devices are hidden.
#[test]
fn the_representations_of_a_part_show_in_the_hidden_devices() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&["devices"]));
    let variant = serde_json::json!({ "function_type": 1, "symbol": { "key": "user:v", "name": "Drawn" } });
    let mut prj = Project::new_default();
    prj.parts.push(Part { number: "P.1".into(), eplan_variants: vec![variant.into()], ..Default::default() });
    kit.session = Session::new(prj, None);
    kit.close_symbols(&ctx);
    assert!(!kit.texts(&ctx).iter().any(|t| t.contains("Devices")));
    kit.center.variant_part = Some("P.1".into());
    let texts = kit.texts(&ctx);
    assert!(texts.iter().any(|t| t == "Representations") && !texts.iter().any(|t| t == "P.1"), "{texts:?}");
}

#[test]
fn as_many_recently_used_entries_show_as_set() {
    let ctx = egui::Context::default();
    let recent = ["coil", "no"].map(|k| format!("symbol:{k}"));
    let mut kit = Kit::new(InsertCenter { recent: recent.to_vec(), ..hidden(&["favorites", "symbols", "macros", "devices", "unplaced"]) });
    let shown = |kit: &mut Kit| ["Relay / contactor coil", "NO contact"].map(|name| kit.texts(&ctx).iter().any(|t| t == name));
    assert_eq!(shown(&mut kit), [true, true]);
    kit.center.recent_shown = Some(1);
    assert_eq!(shown(&mut kit), [true, false]);
}

/// A collapsed section is kept with the state of the window, as the tree below.
#[test]
fn the_favorites_collapse_and_stay_so_after_a_restart() {
    let ctx = egui::Context::default();
    let mut kit = Kit::new(hidden(&["recent", "symbols", "macros", "devices", "unplaced"]));
    let open = kit.texts(&ctx);
    click(&ctx, "Favorites", egui::Modifiers::NONE, &mut |ui| kit.draw(ui));
    let closed = kit.texts(&ctx);
    assert_eq!(closed.len() + 1, open.len(), "{open:?} {closed:?}");
    let stored = ctx.data(|d| serde_json::to_string(d).unwrap());
    let again = egui::Context::default();
    again.data_mut(|d| *d = serde_json::from_str(&stored).unwrap());
    assert_eq!(kit.texts(&again), closed);
}
