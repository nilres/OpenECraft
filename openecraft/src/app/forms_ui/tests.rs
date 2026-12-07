use super::*;
use egui::{Context, RawInput};
use openecraft_i18n::tr;

/// The elements after their properties were shown for a few frames with the element
/// `i` selected and nothing typed: no edit is reported.
fn shown(mut items: Vec<FormItem>, i: usize) -> Vec<FormItem> {
    let ctx = Context::default();
    let mut fu = FormsUi { item: Some(i), ..Default::default() };
    for n in 0..3 {
        let input = RawInput { time: Some(f64::from(n) * 0.1), ..Default::default() };
        let mut edit = Edit::None;
        ctx.run_ui(input, |ui| edit = item_properties(ui, &mut fu, &mut items)).drop_without_applying_deltas();
        assert_eq!(edit, Edit::None, "element {i}, frame {n}");
    }
    items
}

#[test]
fn showing_an_element_outside_the_area_keeps_its_position() {
    // A cover page built as a title block reaching above its area (#365).
    let items = vec![
        FormItem::image(p(8.0, -243.8), p(88.0, -211.8), None),
        FormItem::text(p(-20.0, 500.0), "{project}", 30.0, Anchor::Left),
        FormItem::line(p(-5.0, -100.0), p(450.0, -100.0), 3.0),
        FormItem::qr(p(300.0, -150.0), 250.0, "{project}"),
    ];
    for i in 0..items.len() {
        assert_eq!(shown(items.clone(), i), items, "element {i}");
    }
}

#[test]
fn showing_an_image_of_zero_size_keeps_it() {
    let items = vec![FormItem::image(p(8.0, -32.0), p(88.0, -32.0), None)];
    assert_eq!(shown(items.clone(), 0), items);
}

/// The editor with `prj` open.
fn app(prj: Project) -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, None);
    (ctx, app)
}

/// The demo with a page that chooses its title block and a title block named with blanks around (as older versions
/// stored it), and the same as an old file has it, with the page ids 0.
fn projects() -> [Project; 2] {
    let mut prj = openecraft_core::sample::demo_project();
    prj.pages[1].title_block = forms::COMPACT.into();
    prj.forms.title_blocks.push(Form { name: " Mine ".into(), items: Vec::new() });
    let mut old = prj.clone();
    old.pages.iter_mut().for_each(|pg| pg.id = 0);
    [prj, old]
}

fn project(app: &App) -> Project {
    Project::clone(&app.session.prj)
}

/// Runs `step`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step(app: &mut App, step: Step) {
    let before = project(app);
    let rev = app.session.history.rev;
    let name = format!("{step:?}");
    assert_eq!(app.forms_step(step), Ok(()), "{name}");
    let after = project(app);
    assert_ne!(after, before, "{name} changed the project");
    assert_eq!(app.session.history.rev, rev + 1, "{name} is one undo step");
    app.session.undo();
    assert_eq!(project(app), before, "{name} undone");
    app.session.redo();
    assert_eq!(project(app), after, "{name} redone");
}

/// Renames as typed over several keys `typed`, then the field is left: one undo step that takes the project back
/// exactly.
fn renamed(app: &mut App, typed: &[Rename]) {
    let before = project(app);
    let rev = app.session.history.rev;
    for r in typed {
        assert_eq!(app.forms_rename(r.clone()), Ok(()), "{r:?}");
    }
    assert_eq!(app.session.history.rev, rev, "open while typing");
    app.session.commit(true);
    let after = project(app);
    assert_eq!(app.session.history.rev, rev + 1, "{typed:?} is one undo step");
    app.session.undo();
    assert_eq!(project(app), before, "{typed:?} undone");
    app.session.redo();
    assert_eq!(project(app), after, "{typed:?} redone");
}

#[test]
fn every_control_of_the_pane_is_one_undo_step() {
    for prj in projects() {
        let (_, mut app) = app(prj);
        let kind: ReportId = ReportKind::DeviceList.into();
        // The name as stored, blanks and all; the copy is named as trimmed.
        one_step(&mut app, Step::CopyTitleBlock(" Mine ".into()));
        assert_eq!((app.forms_ui.form.as_str(), app.forms_ui.item), ("Mine (copy)", None));
        one_step(&mut app, Step::DefaultTitleBlock(" Mine ".into()));
        assert_eq!(app.session.prj.forms.default_title_block, " Mine ");
        one_step(&mut app, Step::PageTypeTitleBlock("schematic".into(), " Mine ".into()));
        assert_eq!(app.session.prj.forms.page_type_title_blocks["schematic"], " Mine ");
        app.forms_ui.form = " Mine ".into();
        let typing = |old: &str, new: &[&str]| new.iter().scan(old.to_string(), |old, n| Some(Rename::TitleBlock { old: std::mem::replace(old, n.trim().to_string()), new: n.to_string() })).collect::<Vec<_>>();
        renamed(&mut app, &typing(" Mine ", &["O", "Ou", "Ours "]));
        assert_eq!((app.forms_ui.form.as_str(), app.session.prj.forms.default_title_block.as_str()), ("Ours", "Ours"));
        assert_eq!(app.session.prj.forms.page_type_title_blocks["schematic"], "Ours");
        let mut form = forms::find(&app.session.prj, "Ours").into_owned();
        form.items.push(FormItem::text(p(1.0, 1.0), "{project}", 2.5, Anchor::Left));
        one_step(&mut app, Step::Put("add_form_element", Box::new(Put::TitleBlock("Ours".into(), form))));
        one_step(&mut app, Step::NewTitleBlock);
        assert_eq!(app.forms_ui.form, "My title block");
        // The renamed title block chosen by the page too: deleting it gives the page the default.
        renamed(&mut app, &typing("My title block", &["Page"]));
        super::super::edit_copy(&mut app.session, "page_title_block", |prj| {
            prj.pages[1].title_block = "Page".into();
            Ok(())
        })
        .unwrap();
        one_step(&mut app, Step::DeleteTitleBlock("Page".into()));
        assert!(app.session.prj.pages[1].title_block.is_empty());
        one_step(&mut app, Step::SuggestStamp);
        assert_eq!(app.session.prj.forms.stamp.draft, tr("DRAFT"));
        one_step(&mut app, Step::PageTypeTitleBlock("schematic".into(), String::new()));
        let stamp = Stamp { draft: "ENTWURF".into(), ..app.session.prj.forms.stamp.clone() };
        one_step(&mut app, Step::Put("stamp", Box::new(Put::Stamp(stamp))));
        one_step(&mut app, Step::NewScheme(kind, String::new()));
        let scheme = tr_fmt!("Scheme {}", 1);
        assert_eq!(app.forms_ui.scheme, scheme);
        renamed(&mut app, &[Rename::Scheme(kind, scheme, " Workshop".into())]);
        assert_eq!(app.forms_ui.scheme, "Workshop");
        let form = ReportForm { title: "Parts".into(), ..Default::default() };
        one_step(&mut app, Step::Put("reset_report_form", Box::new(Put::Report(kind, "Workshop".into(), form.clone()))));
        one_step(&mut app, Step::Put("add_report_filter", Box::new(Put::Report(kind, String::new(), form))));
        one_step(&mut app, Step::DeleteScheme(kind, "Workshop".into()));
        assert!(app.forms_ui.scheme.is_empty());
    }
}

#[test]
fn typing_over_several_frames_is_one_undo_step() {
    let (_, mut app) = app(openecraft_core::sample::demo_project());
    let (start, rev) = (project(&app), app.session.history.rev);
    for typed in ["D", "DR", "DRAFT"] {
        let stamp = Stamp { draft: typed.into(), ..app.session.prj.forms.stamp.clone() };
        assert_eq!(app.forms_edit(Edit::Open, Put::Stamp(stamp)), Ok(()));
    }
    assert_eq!(app.session.history.rev, rev, "open while typing");
    // A button before the commit: the typing becomes a step of its own first.
    assert_eq!(app.forms_step(Step::NewTitleBlock), Ok(()));
    assert_eq!(app.session.history.rev, rev + 2);
    app.session.undo();
    assert_eq!(app.session.prj.forms.stamp.draft, "DRAFT");
    app.session.undo();
    assert_eq!(project(&app), start);
}

#[test]
fn refused_names_change_nothing_and_are_told_when_the_field_is_left() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let kind: ReportId = ReportKind::DeviceList.into();
    app.forms_step(Step::CopyTitleBlock(forms::STANDARD.into())).unwrap();
    app.forms_step(Step::NewScheme(kind, String::new())).unwrap();
    app.forms_step(Step::NewScheme(kind, String::new())).unwrap();
    let (copy, one, two) = (format!("{} (copy)", forms::STANDARD), tr_fmt!("Scheme {}", 1), tr_fmt!("Scheme {}", 2));
    let (before, rev) = (project(&app), app.session.history.rev);
    let refused = [
        (Rename::TitleBlock { old: copy.clone(), new: " ".into() }, tr("A title block needs a name").to_string()),
        (Rename::TitleBlock { old: copy.clone(), new: forms::COMPACT.into() }, tr_fmt!("{} exists already", forms::COMPACT)),
        (Rename::Scheme(kind, one.clone(), String::new()), tr("The scheme needs a name").to_string()),
        (Rename::Scheme(kind, one, format!(" {two}")), tr_fmt!("{} exists already", two)),
    ];
    for (rename, why) in refused {
        assert_eq!(app.forms_rename(rename), Err(why));
    }
    assert_eq!(app.forms_step(Step::DeleteTitleBlock(forms::COMPACT.into())), Err(tr_fmt!("No title block of the project named {}", forms::COMPACT)));
    app.session.commit(true);
    assert_eq!((project(&app), app.session.history.rev), (before.clone(), rev));
    // Typed into the name field: kept as typed while the field has the focus, told once it is left.
    let field = egui::Id::NULL.with("tbname");
    let typed = TypedName { project: app.current, field, typed: String::new(), refused: None };
    app.typed_name(&ctx, Some((typed, Rename::TitleBlock { old: copy, new: String::new() })), None);
    assert!(app.forms_ui.typed_name.as_ref().is_some_and(|t| t.refused.is_some()));
    let told = app.messages.len();
    app.typed_name(&ctx, None, Some(field));
    assert!(app.forms_ui.typed_name.is_none());
    assert_eq!(app.messages.len(), told + 1);
    assert_eq!(app.messages.last().map(|m| m.text.as_str()), Some(tr("A title block needs a name")));
    app.session.commit(true);
    assert_eq!((project(&app), app.session.history.rev), (before, rev));
}

#[test]
fn renamed_and_new_forms_keep_their_ids_in_the_project_folder() {
    let dir = std::env::temp_dir().join(format!("openecraft-forms-ids-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.title_blocks.push(Form { name: "TB".into(), items: Vec::new() });
    openecraft_core::store::ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| openecraft_core::store::layout::is_manifest(p)).unwrap();
    let (_, mut app) = app(openecraft_core::sample::demo_project());
    let loaded = openecraft_core::store::ProjectFolder::open(&manifest).unwrap().load().unwrap();
    app.session.replace(loaded.project, Some(manifest.display().to_string()), None);
    app.forms_ui.form = "TB".into();
    app.forms_rename(Rename::TitleBlock { old: "TB".into(), new: "TB new".into() }).unwrap();
    app.session.commit(true);
    app.forms_step(Step::NewScheme(ReportKind::DeviceList.into(), String::new())).unwrap();
    let stored = openecraft_core::store::ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!(stored.library_ids["title_block"]["TB new"], Project::derived_library_id("title_block", "TB"));
    assert!(openecraft_core::uuid::is_v7(&stored.library_ids["report_scheme"][&tr_fmt!("Scheme {}", 1)]));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn showing_the_pane_over_odd_values_writes_nothing() {
    // A stamp and a report form with sizes no number (a file written by hand), a scheme named with blanks around.
    let mut prj = openecraft_core::sample::demo_project();
    let kind: ReportId = ReportKind::DeviceList.into();
    prj.forms.stamp.size = f32::NAN;
    prj.forms.stamp.draft = "DRAFT".into();
    let form = ReportForm { text_size: f32::NAN, ..Default::default() };
    prj.forms.reports.insert(kind, form.clone());
    prj.forms.schemes.push(forms::ReportScheme { name: " Mine ".into(), kind, form });
    let (ctx, mut app) = app(prj);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    assert!(app.session.report(kind).is_some(), "the report form is shown");
    // What opening wrote, committed.
    app.session.commit(true);
    app.forms_ui.open = true;
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for (tab, scheme) in [(Tab::TitleBlocks, ""), (Tab::Reports, ""), (Tab::Reports, " Mine ")] {
        (app.forms_ui.tab, app.forms_ui.report, app.forms_ui.scheme) = (tab, Some(kind), scheme.into());
        for n in 0..3 {
            let input = egui::RawInput { time: Some(f64::from(n) * 0.1), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
            ctx.run_ui(input, |ui| app.forms_pane(ui)).drop_without_applying_deltas();
            app.session.commit(true);
        }
        assert_eq!(app.forms_ui.scheme, scheme, "the scheme stays chosen");
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
}

#[test]
fn the_buttons_work_with_the_sheets_plugin_switched_off() {
    let (_, mut app) = app(openecraft_core::sample::demo_project());
    app.plugins.set_enabled("sheets", false);
    one_step(&mut app, Step::NewTitleBlock);
    one_step(&mut app, Step::DefaultTitleBlock("My title block".into()));
}
