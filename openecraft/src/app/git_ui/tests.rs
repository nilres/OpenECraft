use crate::app::{App, Replace};
use crate::commands::Cmd;
use crate::dock::{Pane, ToolPane};
use openecraft_core::compare::changes::{changes, unlisted, Kind};
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use openecraft_git::setup::{Program, WORKFLOW_FILE};
use openecraft_git::stand_in::StandIn;
use openecraft_git::{commit_of, git, project_at};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The state is read when the pane is drawn, not when the project is opened.
#[test]
fn the_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::Git) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::Git);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
    ctx.run_ui(egui::RawInput::default(), |ui| app.floating_panes(ui.ctx())).drop_without_applying_deltas();
    assert!(app.git_ui.runner.is_some(), "the pane was drawn");
    assert!(app.cmd_enabled(Cmd::GitSetUp) && !app.git_ui.set_up_open);
    app.run(&ctx, Cmd::GitSetUp);
    assert!(app.git_ui.set_up_open);
}

/// Commit to git shows the pane and changes nothing itself.
#[test]
fn the_commit_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitCommit) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitCommit);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
    assert!(!app.git_ui.set_up_open);
}

/// Git branches shows the pane with them.
#[test]
fn the_branches_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitBranches) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitBranches);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// A switch of the git branch is taken by the frame, whether the Git pane is shown or not, with the views of the project.
#[test]
fn a_switched_branch_is_shown_without_the_pane() {
    let dir = std::env::temp_dir().join(format!("openecraft-git-switched-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    let manifest = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let project = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    app.replace_project(project.clone(), Some(manifest.display().to_string()));
    let item = app.session.prj.pages[0].symbols.first().map_or(1, |s| s.id);
    app.editor.selection.insert(item);
    let hold = app.session.hold_for_switch().unwrap();
    let mut other = project;
    other.info.name = "Other branch".into();
    ProjectFolder::open(&manifest).unwrap().save(&other).unwrap();
    hold.switched();
    drop(hold);
    app.serve_other_programs(&ctx);
    assert!(app.session.prj.info.name == "Other branch" && !app.session.has_switched() && app.editor.selection.is_empty());
    app.replace_project(demo_project(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pull and push shows the pane too.
#[test]
fn the_sync_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitSync) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitSync);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// The object whose property was clicked in the Git pane is opened once it is found, and only once.
#[test]
fn the_compare_pane_shows_the_object_asked_for() {
    let ctx = egui::Context::default();
    let mut session = crate::session::Session::new(demo_project(), None);
    let mut before = demo_project();
    before.pages[1].symbols[0].pos.x += 10.0;
    let mut st = super::super::compare_ui::CompareUi::default();
    st.set_kept("Commit".into(), before);
    let id = session.prj.pages[1].symbols[0].id;
    let row = |st: &super::super::compare_ui::CompareUi| st.changes.iter().find(|c| c.kind == Kind::Changed && c.id == Some(id)).map(|c| (c.object, c.id, c.name.clone()));
    st.update(&session.prj, session.history.rev);
    st.show = row(&st);
    assert!(st.show.is_some());
    ctx.run_ui(egui::RawInput::default(), |ui| _ = super::super::compare_ui::compare_pane(&mut session, &mut st, "tester", ui)).drop_without_applying_deltas();
    assert!(st.show.is_none());
}

/// Pull request shows the pane too.
#[test]
fn the_pull_request_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitPullRequest) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitPullRequest);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// Clone git repository is a dialog that needs no project; once the project of the clone is open the Git pane is shown.
#[test]
fn a_repository_is_cloned_without_a_project() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.closed = true;
    assert!(app.closed && app.cmd_enabled(Cmd::GitClone) && !app.git_clone.open);
    app.run(&ctx, Cmd::GitClone);
    assert!(app.git_clone.open);
    ctx.run_ui(egui::RawInput::default(), |ui| app.git_clone_window(ui.ctx())).drop_without_applying_deltas();
    assert!(app.git_clone.open && app.git_clone.runner.is_some());
    app.git_clone.open = false;
    app.git_clone.opening = Some("cloned.oecproj".into());
    app.git_clone_window(&ctx);
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.git_clone.opening.is_some() && !app.floating.contains(&pane), "not open yet");
    app.replace_project(demo_project(), Some("cloned.oecproj".into()));
    app.closed = false;
    app.git_clone_window(&ctx);
    assert!(app.git_clone.opening.is_none());
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// The variables of a test that runs itself again: its folder, and the files of a merge.
const ALONE: &str = "OPENECRAFT_TEST_GIT_ALONE";
const MERGE: &str = "OPENECRAFT_TEST_GIT_MERGE";

/// The address of the shared repository, which ssh leads to the folder `shared.git`.
const ADDRESS: &str = "git@github.com:acme/plant.git";

/// Runs the test `name` again in a process of its own with settings of git and a home of its own, as they hold for the whole
/// process; there the folder of the test. Nothing of the user is read or written, and no address leaves this computer.
fn alone(name: &str) -> Option<PathBuf> {
    if let Some(top) = std::env::var_os(ALONE) {
        let top = PathBuf::from(top);
        git(&top, &["init", "-q", "--bare", "shared.git"], None).unwrap();
        return Some(top);
    }
    if !openecraft_git::installed() {
        // CI always has git: there the test must run.
        assert!(std::env::var_os("CI").is_none(), "git is needed");
        eprintln!("skipped: no git on this computer");
        return None;
    }
    let top = std::env::temp_dir().join(format!("openecraft-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    std::fs::create_dir_all(top.join("home")).unwrap();
    let slashed = |path: PathBuf| path.display().to_string().replace('\\', "/");
    let shared = slashed(top.join("shared.git"));
    std::fs::write(top.join("ssh.sh"), format!("#!/bin/sh\ncase \"$*\" in\n*git-upload-pack*acme/plant.git*) git upload-pack '{shared}' ;;\n*git-receive-pack*acme/plant.git*) git receive-pack '{shared}' ;;\n*) exit 1 ;;\nesac\n")).unwrap();
    // The settings of the user name no author.
    std::fs::write(top.join("gitconfig"), format!("[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n\tsshCommand = sh '{}'\n[ssh]\n\tvariant = simple\n", slashed(top.join("ssh.sh")))).unwrap();
    // The command line git runs: the merge driver, which is this test program, and the hooks, which only leave a trace.
    let cli = top.join("cli.sh");
    let merge = format!("{MERGE}=\"$3|$5|$7|$9\" exec '{}' --exact app::git_ui::tests::the_merge_driver", slashed(std::env::current_exe().unwrap()));
    std::fs::write(&cli, format!("#!/bin/sh\necho \"$1\" >> '{}'\n[ \"$1\" = merge_project_file ] || exit 0\n{merge}\n", slashed(top.join("calls")))).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&cli, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut test = std::process::Command::new(std::env::current_exe().unwrap());
    for (name, _) in std::env::vars_os().filter(|(name, _)| name == "EMAIL" || name.to_string_lossy().starts_with("GIT_")) {
        test.env_remove(name);
    }
    test.envs(["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME"].map(|home| (home, top.join("home"))));
    test.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", top.join("gitconfig")).env(ALONE, &top);
    let out = test.args(["--exact", "--nocapture", &format!("app::git_ui::tests::{name}")]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
    std::fs::remove_dir_all(&top).unwrap();
    None
}

/// No test of its own: what git runs as the merge driver in those above. It does what `merge_project_file` does.
#[test]
fn the_merge_driver() {
    let Ok(files) = std::env::var(MERGE) else { return };
    let [base, ours, theirs, name] = files.split('|').collect::<Vec<_>>()[..] else { panic!("{files}") };
    let read = |file: &str| std::fs::read(file).unwrap();
    let merged = openecraft_core::storage::merge::merge_file(name, &read(base), &read(ours), &read(theirs)).unwrap();
    std::fs::write(ours, &merged.content).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
}

/// A person at a computer of their own, whose editor is drawn whole and used by clicks and keys.
struct Person {
    ctx: egui::Context,
    app: App,
    /// The record of the computer, with its client numbers.
    record: PathBuf,
    /// The jobs of git that run.
    running: Arc<AtomicUsize>,
    time: f64,
    /// The texts of the last frame, with their middles.
    texts: Vec<(String, egui::Pos2)>,
}

fn texts(clip: egui::Rect, shape: &egui::Shape, found: &mut Vec<(String, egui::Pos2)>) {
    match shape {
        egui::Shape::Text(t) => {
            let at = t.pos + t.galley.rect.center().to_vec2();
            if clip.contains(at) {
                found.push((t.galley.text().to_string(), at));
            }
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(clip, s, found)),
        _ => {}
    }
}

impl Person {
    fn new(top: &Path, name: &str, gh: &StandIn) -> Person {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.autosave.use_store_for_test(openecraft_ui::io::Store::at(top.join("home").join(name).display().to_string()));
        app.closed = true;
        let running = Arc::<AtomicUsize>::default();
        // Threads as in the editor, counted.
        let runner = |running: Arc<AtomicUsize>| {
            openecraft_jobs::Runner::new(
                move |work| {
                    running.fetch_add(1, Ordering::AcqRel);
                    let running = running.clone();
                    std::thread::spawn(move || {
                        work();
                        running.fetch_sub(1, Ordering::AcqRel);
                    });
                },
                || {},
            )
        };
        app.git_ui.runner = Some(runner(running.clone()));
        app.git_clone.runner = Some(runner(running.clone()));
        app.git_ui.program = Some(Program::named(&top.join("cli.sh").display().to_string()));
        app.git_ui.gh = Some(gh.gh());
        Person { ctx, app, record: top.join("home").join(format!("{name}.json")), running, time: 0.0, texts: Vec::new() }
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.1;
        let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1800., 1600.))), events, time: Some(self.time), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().focused = Some(true);
        let (app, mut frame) = (&mut self.app, eframe::Frame::_new_kittest());
        let mut full = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame);
        });
        self.texts.clear();
        full.shapes.iter().for_each(|c| texts(c.clip_rect, &c.shape, &mut self.texts));
        full.textures_delta.clear();
    }

    /// Draws frames until nothing runs any more, the sessions' reads and writes of the folders beside the window too.
    fn settle(&mut self) {
        let (start, mut calm) = (Instant::now(), 0);
        while calm < 5 {
            assert!(start.elapsed() < Duration::from_secs(400), "it does not end: {:?}", self.texts);
            self.frame(Vec::new());
            if self.running.load(Ordering::Acquire) > 0 || self.app.reading.is_some() || self.app.is_leaving() || self.app.session.is_folding() || !self.app.session.is_settled() || self.app.session.opening().is_some() || !self.app.folders_settled() {
                calm = 0;
                std::thread::sleep(Duration::from_millis(5));
            } else {
                calm += 1;
            }
        }
    }

    /// Sits down at the computer: the client numbers are those of its record.
    fn here(&mut self) {
        openecraft_core::working_copy::install_file(Some(self.record.clone())).unwrap();
        self.settle();
    }

    fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == text)
    }

    #[track_caller]
    fn sees(&self, text: &str) {
        assert!(self.shows(text), "{text} is not there: {:#?}", self.texts.iter().map(|(t, _)| t).collect::<Vec<_>>());
    }

    /// Clicks `text`: the window in front is drawn last.
    #[track_caller]
    fn click(&mut self, text: &str) {
        self.sees(text);
        let pos = self.texts.iter().rev().find(|(t, _)| t == text).unwrap().1;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.settle();
    }

    /// Writes `text` into the field that has the focus, in place of what is there.
    fn write(&mut self, text: &str) {
        let key = |pressed| egui::Event::Key { key: egui::Key::A, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::COMMAND };
        self.frame(vec![key(true), key(false)]);
        self.frame(vec![egui::Event::Text(text.into())]);
        self.settle();
    }

    fn run(&mut self, cmd: Cmd) {
        let ctx = self.ctx.clone();
        assert!(self.app.cmd_enabled(cmd));
        self.app.run(&ctx, cmd);
        self.settle();
    }

    fn edit(&mut self, change: impl Fn(&mut Project)) {
        let edited = self.app.session.edit_typed(openecraft_core::engine::Origin::Editor, "test", |prj| {
            let mut next = prj.clone();
            change(&mut next);
            Ok(openecraft_core::engine::diff(prj, &next))
        });
        edited.unwrap();
        self.app.session.commit(true);
        self.settle();
    }

    fn manifest(&self) -> PathBuf {
        self.app.session.file_name.clone().unwrap().into()
    }

    fn folder(&self) -> PathBuf {
        self.manifest().parent().unwrap().to_path_buf()
    }

    fn git(&self, args: &[&str]) -> String {
        String::from_utf8(git(&self.folder(), args, None).unwrap()).unwrap().trim().to_string()
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    /// Commits in the pane as `name`, whom git does not know before the first one.
    #[track_caller]
    fn commit(&mut self, message: &str, name: &str) {
        self.run(Cmd::GitCommit);
        self.write(message);
        self.click("Commit");
        if self.shows("Name") {
            self.click("Name");
            self.write(name);
            self.click("Email");
            self.write("someone@example.com");
            self.click("Commit");
        }
        let head = self.head();
        self.sees(&format!("Committed as {}", &head[..8]));
        assert_eq!(self.git(&["log", "-1", "--format=%s|%an <%ae>"]), format!("{message}|{name} <someone@example.com>"));
        self.is_committed();
    }

    /// The commit checked out, the files and the open project are one state, and nothing waits.
    #[track_caller]
    fn is_committed(&self) {
        let manifest = self.manifest();
        assert_eq!(self.git(&["status", "--porcelain"]), "");
        let stored = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
        assert!(!self.app.session.dirty());
        same(&stored, &self.app.session.prj);
        let committed = project_at(&self.folder(), manifest.file_name().unwrap().to_str().unwrap(), "HEAD", true).unwrap().unwrap();
        same(&committed, &stored);
    }
}

/// The two projects are one, but for what a computer keeps to itself: its client number and counter.
#[track_caller]
fn same(a: &Project, b: &Project) {
    let [a, b] = [a, b].map(|prj| {
        let mut prj = prj.clone();
        (prj.client, prj.next_id) = (0, 0);
        prj
    });
    assert!(a == b, "{:?} {:?}", changes(&a, &b), unlisted(&a, &b));
}

/// Clones the shared repository in the dialog of `person` into `parent`; the editor then shows its project.
#[track_caller]
fn clone(person: &mut Person, parent: &Path) {
    std::fs::create_dir_all(parent).unwrap();
    // The folder the dialog proposes.
    person.app.git_clone.show(Some(parent.display().to_string()));
    person.run(Cmd::GitClone);
    person.click("https://github.com/…");
    person.write(ADDRESS);
    person.click("Clone");
    assert!(!person.app.git_clone.open && person.app.git_clone.opening.is_none(), "{:?}", person.texts);
    assert_eq!(person.folder(), parent.join("plant"));
}

/// The editor of a person with a new project of their own in a project folder.
fn with_project(top: &Path, name: &str, gh: &StandIn) -> Person {
    let dir = top.join(name).join("plant");
    let mut plant = demo_project();
    plant.info.id = Project::new_with_id().info.id;
    ProjectFolder::create(&dir, &plant).unwrap();
    let manifest = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut person = Person::new(top, name, gh);
    person.here();
    let ctx = person.ctx.clone();
    person.app.request_replace(&ctx, Replace::Path(manifest.display().to_string()));
    person.settle();
    assert_eq!(person.manifest(), manifest);
    person
}

/// The done-when of roadmap 3.29: a project is set up, edited, committed, pushed, branched, merged with a conflict resolved
/// per property and sent as a pull request, all in the Git pane of the editor.
#[test]
fn a_project_goes_from_the_set_up_to_the_pull_request() {
    let Some(top) = alone("a_project_goes_from_the_set_up_to_the_pull_request") else { return };
    let (shared, gh) = (top.join("shared.git"), StandIn::new(top.join("gh")));
    let calls = || std::fs::read_to_string(top.join("calls")).unwrap_or_default();
    let mut ann = with_project(&top, "ann", &gh);

    // Set up: a repository with the driver, the hooks and the workflow, and no commit yet.
    ann.run(Cmd::GitSetUp);
    ann.click("Write a GitHub workflow that checks the project on every pull request");
    ann.click("Set up the repository");
    ann.sees("The repository is set up");
    ann.sees("The project is in no commit yet");
    assert!(ann.git(&["config", "--local", "merge.openecraft.driver"]).contains("cli.sh' merge_project_file"));
    assert!(ann.folder().join(".git/hooks/pre-commit").is_file() && ann.folder().join(WORKFLOW_FILE).is_file());
    assert!(commit_of(&ann.folder(), "HEAD").is_err());

    // Edited and committed.
    ann.edit(|prj| prj.pages[1].description = "Start".into());
    ann.commit("Add the plant", "Ann");
    assert_eq!(ann.git(&["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(ann.git(&["ls-files", "--", WORKFLOW_FILE]), WORKFLOW_FILE);
    assert!(calls().contains("fold_journal"), "the hook ran");

    // Pushed to a new repository, whose address the pane takes.
    assert!(commit_of(&shared, "main").is_err());
    ann.run(Cmd::GitSync);
    ann.click("https://github.com/…");
    ann.write(ADDRESS);
    ann.click("Add the remote");
    ann.click("Push");
    ann.sees("Pushed to origin");
    let main = ann.head();
    assert_eq!(commit_of(&shared, "main"), Ok(main.clone()));

    // Branched: the work on the branch leaves the other one as it was.
    ann.run(Cmd::GitBranches);
    ann.click("Name of the new branch");
    ann.write("feat");
    ann.click("Create branch");
    ann.sees("Created the branch feat and switched to it");
    assert_eq!(ann.git(&["symbolic-ref", "--short", "HEAD"]), "feat");
    ann.edit(|prj| prj.pages[2].description = "On the branch".into());
    ann.commit("Describe a page", "Ann");
    ann.click("Push");
    ann.sees("Pushed to origin");
    assert_eq!((commit_of(&shared, "main"), commit_of(&shared, "feat")), (Ok(main.clone()), Ok(ann.head())));

    // The other person clones it, goes to the branch and changes a property there, with changes of their own.
    let mut ben = Person::new(&top, "ben", &gh);
    ben.here();
    clone(&mut ben, &top.join("ben"));
    assert_eq!((ben.head(), ben.app.session.prj.pages[2].description == "On the branch"), (main.clone(), false));
    ben.click("Set up the repository");
    ben.run(Cmd::GitBranches);
    ben.click("Switch to it");
    ben.sees("Switched to the branch feat");
    assert!(ben.head() == ann.head() && ben.app.session.prj.pages[2].description == "On the branch");
    let symbol = ben.app.session.prj.pages[1].symbols[0].clone();
    ben.edit(|prj| {
        prj.pages[1].description = "Of Ben".into();
        prj.pages[1].symbols[0].pos.x += 10.0;
        prj.pages[3].description = "Of Ben only".into();
    });
    ben.commit("Change the page", "Ben");
    ben.click("Push");
    ben.sees("Pushed to origin");
    let theirs = ben.head();
    assert_eq!(commit_of(&shared, "feat"), Ok(theirs.clone()));

    // The same property here: the push is refused and leads to the pull, which stops at it.
    ann.here();
    ann.edit(|prj| {
        prj.pages[1].description = "Of Ann".into();
        prj.pages[1].condition = "OPTION=1".into();
        prj.pages[2].description = "Of Ann only".into();
    });
    ann.commit("Change it too", "Ann");
    let ours = ann.head();
    ann.click("Push");
    ann.sees("The remote has commits that this branch lacks, and nothing was sent: pull them first, then push again");
    assert_eq!(commit_of(&shared, "feat"), Ok(theirs.clone()));
    ann.click("Pull");
    assert_eq!(ann.head(), ours, "asked before the merge");
    ann.click("Merge all the same");
    ann.sees("A merge is under way");
    ann.sees("Conflicts without a side: 1");
    assert_eq!((ann.head(), ann.git(&["rev-parse", "MERGE_HEAD"])), (ours.clone(), theirs.clone()));

    // One side is taken for the one property; all else of both is there.
    ann.click("The other branch: Of Ben");
    ann.click("Finish the merge");
    let merge = ann.head();
    ann.sees(&format!("The merge is finished: the branch is at {}", &merge[..8]));
    assert_eq!(ann.git(&["log", "-1", "--format=%P"]), format!("{ours} {theirs}"));
    assert!(commit_of(&ann.folder(), "MERGE_HEAD").is_err() && calls().contains("merge_project_file"));
    let page = &ann.app.session.prj.pages[1];
    assert_eq!((page.description.as_str(), page.condition.as_str(), page.symbols[0].pos.x), ("Of Ben", "OPTION=1", symbol.pos.x + 10.0));
    assert_eq!([2, 3].map(|i| ann.app.session.prj.pages[i].description.as_str()), ["Of Ann only", "Of Ben only"]);
    ann.is_committed();

    // The pull request: the branch is sent first.
    gh.answer("GET repos/acme/plant", r#"{"full_name":"acme/plant","default_branch":"main","fork":false}"#);
    gh.answer("GET repos/acme/plant/pulls?state=open&head=acme:feat", "[]");
    let at = |commit: &str| format!(r#"{{"object":{{"sha":"{commit}"}}}}"#);
    gh.answer("GET repos/acme/plant/git/ref/heads/feat", &at(&theirs));
    let pull = format!(r#"{{"number":7,"title":"Plant","html_url":"https://github.com/acme/plant/pull/7","base":{{"ref":"main"}},"head":{{"ref":"feat","sha":"{merge}","repo":{{"full_name":"acme/plant"}}}}}}"#);
    gh.answer("POST repos/acme/plant/pulls", &pull);
    assert!(gh.calls().is_empty(), "GitHub is not asked before");
    ann.run(Cmd::GitPullRequest);
    gh.answer("GET repos/acme/plant/git/ref/heads/feat", &at(&merge));
    ann.click("Push the branch");
    assert_eq!((commit_of(&shared, "feat"), commit_of(&shared, "main")), (Ok(merge.clone()), Ok(main)));
    ann.click("Make the pull request");
    ann.sees("Made the pull request #7");
    let posts: Vec<_> = gh.calls().into_iter().filter(|call| call.args.contains(&"POST".to_string())).collect();
    let [post] = &posts[..] else { panic!("one pull request: {posts:?}") };
    let sent: serde_json::Value = serde_json::from_str(&post.input).unwrap();
    assert_eq!((&sent["base"], &sent["head"], &sent["title"]), (&"main".into(), &"acme:feat".into(), &ann.git(&["log", "-1", "--format=%s"]).into()), "{sent}");

    // The other person gets the result, without a question.
    ben.here();
    ben.click("Pull");
    assert_eq!(ben.head(), merge);
    same(&ben.app.session.prj, &ann.app.session.prj);
    ben.is_committed();
}

/// From the dialog to the open project in one run: the clone is read, shown with the Git pane, and worked on.
#[test]
fn a_clone_is_opened_and_worked_on() {
    let Some(top) = alone("a_clone_is_opened_and_worked_on") else { return };
    let gh = StandIn::new(top.join("gh"));
    let mut plant = demo_project();
    plant.info.id = Project::new_with_id().info.id;
    let first = top.join("first");
    ProjectFolder::create(&first, &plant).unwrap();
    for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-q", "-m", "first"], &["push", "-q", "../shared.git", "main"]] {
        git(&first, args, None).unwrap();
    }
    let mut ben = Person::new(&top, "ben", &gh);
    ben.here();
    assert!(ben.app.closed);
    clone(&mut ben, &top.join("ben"));
    let pane = Pane::Tool(ToolPane::Git);
    assert!(!ben.app.closed && (ben.app.floating.contains(&pane) || crate::dock::find(&ben.app.dock, pane).is_some()));
    assert_eq!((ben.head(), ben.app.session.prj.info.id.clone()), (commit_of(&first, "HEAD").unwrap(), plant.info.id));
    assert!(ben.app.session.prj.client != 0, "a client number of this computer");
    ben.sees("Branch main");
    ben.sees("The merge driver and the hooks of OpenECraft are not registered in this repository on this computer:");
    ben.click("Set up the repository");
    ben.sees("The repository is set up");
    ben.edit(|prj| prj.pages[1].description = "Edited".into());
    ben.commit("Edit the clone", "Ben");
    ben.click("Push");
    assert_eq!(commit_of(&top.join("shared.git"), "main"), Ok(ben.head()));
}
