use super::*;
use super::super::tests::demo_app;
use openecraft_core::model::{Page, PageKind, Project, TextItem};
use openecraft_core::store::ProjectFolder;
use std::path::Path;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("plant/docs")).unwrap();
    dir
}

/// A project whose only page has a text for each of `links`.
fn project(links: &[&str]) -> Project {
    let mut prj = Project { pages: Default::default(), ..Project::new_with_id() };
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.texts.extend(links.iter().zip(10..).map(|(link, id)| TextItem { id, text: "See".into(), link: link.to_string(), ..Default::default() }));
    prj.pages.push(page);
    prj
}

/// The editor with `prj` opened from `<dir>/plant` and the window Project maintenance.
fn opened(dir: &Path, prj: &Project) -> (App, egui::Context) {
    // A project folder is made in an empty one.
    std::fs::rename(dir.join("plant/docs"), dir.join("docs")).unwrap();
    ProjectFolder::create(&dir.join("plant"), prj).unwrap();
    std::fs::rename(dir.join("docs"), dir.join("plant/docs")).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let (mut app, ctx) = demo_app();
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    app.replace_project(loaded, Some(manifest.display().to_string()));
    app.open_maintenance();
    (app, ctx)
}

fn run(app: &mut App, ctx: &egui::Context, ask: Ask) {
    app.collect_files(ctx, ask);
    finish(app, ctx);
}

fn finish(app: &mut App, ctx: &egui::Context) {
    while !app.jobs.is_empty() {
        app.poll_jobs(ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn files(app: &mut App) -> &mut Files {
    &mut app.maintenance.as_mut().unwrap().files
}

/// The link, the state and whether it is ticked, of every file listed.
fn listed(app: &mut App) -> Vec<(String, State, bool)> {
    let files = files(app);
    files.listed.as_ref().unwrap().1.iter().enumerate().map(|(i, f)| (f.link.clone(), f.state, files.on.contains(&i))).collect()
}

fn links(app: &App) -> Vec<String> {
    app.session.prj.pages[0].texts.iter().map(|t| t.link.clone()).collect()
}

fn last(app: &App) -> &Message {
    app.messages.last().unwrap()
}

fn show(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput::default(), |ui| app.maintenance_window(ui.ctx())).drop_without_applying_deltas();
}

#[test]
fn the_ticked_files_are_taken_in_one_step_and_the_others_stay() {
    let dir = temp_dir("collect");
    std::fs::write(dir.join("plant/docs/plan.pdf"), "inside").unwrap();
    std::fs::write(dir.join("plan.pdf"), "outside").unwrap();
    std::fs::write(dir.join("plant/docs/away.pdf"), "away").unwrap();
    let mut prj = project(&["docs/plan.pdf", "../plan.pdf", "docs/away.pdf", "docs/gone.pdf", "https://example.com/a.pdf", "document:held.pdf"]);
    prj.collected_files.push(Document::new("held.pdf", b"held"));
    let (mut app, ctx) = opened(&dir, &prj);
    let before = links(&app);
    run(&mut app, &ctx, Ask::Find);
    let row = |link: &str, state, on| (link.to_string(), state, on);
    // Neither the web address nor the file already collected is a file to take.
    assert_eq!(listed(&mut app), [row("../plan.pdf", State::Outside, false), row("docs/away.pdf", State::Inside, true), row("docs/gone.pdf", State::Missing, false), row("docs/plan.pdf", State::Inside, true)]);
    assert_eq!(files(&mut app).total(), (2, 10));
    show(&mut app, &ctx);
    assert_eq!(links(&app), before, "looking changes nothing");

    // Ticked by hand, and one that is gone when it is read.
    files(&mut app).on.insert(0);
    std::fs::remove_file(dir.join("plant/docs/away.pdf")).unwrap();
    let steps = app.session.history.undo_steps();
    run(&mut app, &ctx, Ask::Take);
    assert_eq!(links(&app), ["document:plan (2).pdf", "document:plan.pdf", "docs/away.pdf", "docs/gone.pdf", "https://example.com/a.pdf", "document:held.pdf"]);
    assert_eq!(app.session.prj.collected_files.iter().map(|d| (d.name.as_str(), d.bytes().unwrap())).collect::<Vec<_>>(), [("held.pdf", b"held".to_vec()), ("plan.pdf", b"outside".to_vec()), ("plan (2).pdf", b"inside".to_vec())]);
    assert_eq!(last(&app).level, crate::style::Level::Warning);
    assert!(last(&app).detail.contains("away.pdf"), "{}", last(&app).detail);
    assert!(files(&mut app).listed.is_none(), "the list names the links before");
    assert_eq!(app.session.history.undo_steps(), steps + 1);
    app.session.undo();
    assert_eq!((links(&app), app.session.prj.collected_files.len()), (before, 1));
    assert!(dir.join("plan.pdf").is_file() && dir.join("plant/docs/plan.pdf").is_file(), "the originals stay");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn no_file_is_ticked_for_a_project_that_is_no_folder() {
    let dir = temp_dir("collect-single");
    std::fs::write(dir.join("plan.pdf"), "beside").unwrap();
    let absolute = dir.join("plan.pdf").display().to_string();
    let (mut app, ctx) = demo_app();
    app.open_maintenance();
    for (file, relative) in [(None, State::Missing), (Some(dir.join("plant.oec").display().to_string()), State::Outside)] {
        app.session = crate::session::Session::new(project(&["plan.pdf", &absolute]), file);
        run(&mut app, &ctx, Ask::Find);
        let mut rows = listed(&mut app);
        rows.sort_by_key(|(link, ..)| link.len());
        assert_eq!(rows, [("plan.pdf".into(), relative, false), (absolute.clone(), State::Outside, false)]);
        show(&mut app, &ctx);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_very_large_file_waits_for_a_tick_and_only_so_much_is_read_at_once() {
    let dir = temp_dir("collect-large");
    // Sparse: nothing of this size is written.
    std::fs::File::create(dir.join("plant/docs/scan.pdf")).unwrap().set_len(MOST + 1).unwrap();
    std::fs::write(dir.join("plant/docs/a.pdf"), "1234").unwrap();
    std::fs::write(dir.join("plant/docs/b.pdf"), "5678").unwrap();
    let (mut app, ctx) = opened(&dir, &project(&["docs/a.pdf", "docs/b.pdf", "docs/scan.pdf"]));
    run(&mut app, &ctx, Ask::Find);
    assert_eq!(listed(&mut app).iter().map(|(_, _, on)| *on).collect::<Vec<_>>(), [true, true, false]);
    // What is read stays under the limit, also when the files grew since they were listed.
    let chosen = files(&mut app).ticked();
    let (read, failed) = read_all(&chosen, 6, |_| true);
    assert_eq!((read.len(), read[0].0.as_str(), failed.len()), (1, "docs/a.pdf", 1));
    let (read, failed) = read_all(&chosen, 8, |i| i == 0);
    assert_eq!((read.len(), failed.len()), (1, 0), "cancelled between two files");
    files(&mut app).on.insert(2);
    assert!(files(&mut app).total().1 > MOST);
    show(&mut app, &ctx);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn files_read_for_a_project_go_into_no_other() {
    let dir = temp_dir("collect-other");
    std::fs::write(dir.join("plant/docs/a.pdf"), "1234").unwrap();
    let (mut app, ctx) = opened(&dir, &project(&["docs/a.pdf"]));
    run(&mut app, &ctx, Ask::Find);
    app.collect_files(&ctx, Ask::Take);
    app.replace_project(project(&["docs/a.pdf"]), None);
    finish(&mut app, &ctx);
    assert_eq!((links(&app), app.session.prj.collected_files.len()), (vec!["docs/a.pdf".to_string()], 0));
    show(&mut app, &ctx);
    assert!(files(&mut app).listed.is_none(), "the list was of the project before");

    // A link changed while its file was read is left alone.
    let of = app.project_key();
    app.files_collected(&ctx, &of, vec![("docs/old.pdf".into(), Document::new("old.pdf", b"old"))], &[]);
    assert!(app.session.prj.collected_files.is_empty());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_reader_and_the_browser_are_told_why_nothing_is_taken() {
    let (mut app, _ctx) = demo_app();
    assert!(app.may_not_collect().is_none());
    app.browser_read_only = true;
    assert!(app.may_not_collect().is_some_and(|why| !why.is_empty()));
    assert!(unavailable(true, false).is_none() && unavailable(true, true).is_some());
    assert!(unavailable(false, false).is_some_and(|why| why.contains("browser")));
}

#[test]
fn a_link_to_a_collected_file_asks_its_own_project_for_it() {
    let (mut app, ctx) = demo_app();
    app.session = crate::session::Session::new(project(&["document:gone.exe"]), None);
    openecraft_ui::links::open(&ctx, "document:gone.exe");
    app.open_collected_links(&ctx);
    assert!(app.messages.iter().all(|m| !m.text.contains("gone.exe")), "nothing was offered yet");
    openecraft_ui::links::offer(&ctx, app.current);
    openecraft_ui::links::open(&ctx, "Document:gone.exe");
    app.open_collected_links(&ctx);
    assert!(last(&app).text.contains("gone.exe") && last(&app).level == crate::style::Level::Error);
    let n = app.messages.len();
    app.open_collected_links(&ctx);
    assert_eq!(app.messages.len(), n, "asked for once");
}

#[test]
fn a_file_two_links_lead_to_is_counted_and_read_once() {
    let dir = temp_dir("collect-twice");
    let file = dir.join("plant/docs/scan.pdf");
    std::fs::write(&file, "12345678").unwrap();
    let (mut app, ctx) = opened(&dir, &project(&["docs/scan.pdf", "docs/../docs/scan.pdf", &file.display().to_string()]));
    run(&mut app, &ctx, Ask::Find);
    assert_eq!(files(&mut app).total(), (1, 8));
    // The file fills what may be taken at once.
    let (read, failed) = read_all(&files(&mut app).ticked(), 8, |_| true);
    assert!(read.len() == 3 && failed.is_empty(), "{failed:?}");
    assert!(read.iter().all(|(_, d)| d.data.ptr_eq(&read[0].1.data)));
    let (read, failed) = read_all(&files(&mut app).ticked(), 7, |_| true);
    assert_eq!((read.len(), failed.len()), (0, 1), "named once");
    run(&mut app, &ctx, Ask::Take);
    assert_eq!((links(&app), app.session.prj.collected_files.len()), (vec!["document:scan.pdf".to_string(); 3], 1));
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// Decoding a large file and writing its copy takes long: the frame of the click only starts it.
#[test]
fn a_collected_file_is_opened_beside_the_window() {
    let (mut app, ctx) = demo_app();
    // Damaged, so that no program and no dialog comes up.
    for name in ["scan.pdf", "tool.exe"] {
        let mut prj = project(&[&format!("document:{name}")]);
        prj.collected_files.push(Document { name: name.into(), data: "?".to_string().into() });
        app.session = crate::session::Session::new(prj, None);
        openecraft_ui::links::offer(&ctx, app.current);
        openecraft_ui::links::open(&ctx, &format!("document:{name}"));
        let n = app.messages.len();
        app.open_collected_links(&ctx);
        assert_eq!((app.jobs.len(), app.messages.len()), (1, n));
        finish(&mut app, &ctx);
        assert!(last(&app).text.contains(name) && last(&app).level == crate::style::Level::Error, "{}", last(&app).text);
    }
}

/// The frame that takes the files makes none of their content into text or checks it: that takes seconds for large ones.
#[test]
fn taking_files_does_not_handle_their_content_in_the_window() {
    let dir = temp_dir("collect-window");
    let (mut app, ctx) = opened(&dir, &project(&["docs/a.pdf"]));
    let of = app.project_key();
    // Content whose check would refuse it.
    let read = vec![("docs/a.pdf".to_string(), Document { name: "a.pdf".into(), data: "?".to_string().into() })];
    let handled = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = handled.clone();
    let writer = Box::new(move |_: &Document| {
        count.set(count.get() + 1);
        None
    });
    openecraft_core::model::document::with_writer(writer, || app.files_collected(&ctx, &of, read, &[]));
    assert_eq!((links(&app), handled.get()), (vec!["document:a.pdf".to_string()], 0));
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}
