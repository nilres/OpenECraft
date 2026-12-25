//! Fetch, pull and push against a bare repository on disk.

use super::*;

/// A repository whose upstream branch `start` is in the bare repository `shared.git` beside it, and a second copy of it.
struct Shared {
    repo: Repo,
    entry: String,
}

impl Shared {
    fn new(name: &str) -> Option<Shared> {
        let (repo, entry) = super::repo(name)?;
        for (from, to) in [(".", "shared.git"), ("shared.git", "mine"), ("shared.git", "colleague")] {
            let mut args = vec!["clone", "-q", "--branch", "start"];
            if to == "shared.git" {
                args.push("--bare");
            }
            repo.git(&[&args[..], &["--", from, to]].concat());
        }
        let shared = Shared { repo, entry };
        for copy in ["mine", "colleague"] {
            for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
                shared.git(copy, &["config", key, value]);
            }
            register_settings(&shared.dir(copy), &driver()).unwrap();
        }
        Some(shared)
    }

    fn dir(&self, copy: &str) -> PathBuf {
        self.repo.0.join(copy).join("a plant")
    }

    fn git(&self, copy: &str, args: &[&str]) -> String {
        String::from_utf8_lossy(&git(&self.repo.0.join(copy), args, None).unwrap()).trim().to_string()
    }

    fn commit(&self, copy: &str, page: usize, text: &str) -> String {
        describe(&self.dir(copy), &self.entry, page, text);
        self.git(copy, &["add", "-A"]);
        self.git(copy, &["commit", "-q", "-m", text]);
        self.git(copy, &["rev-parse", "HEAD"])
    }

    fn push(&self, copy: &str) -> Pushed {
        with(&self.dir(copy), &self.entry, |order| push(order, None, &|| false)).unwrap()
    }

    fn state(&self) -> Option<(u64, u64)> {
        status(&self.dir("mine")).unwrap().ahead_behind
    }
}

#[test]
fn a_push_sends_what_is_ahead() {
    let Some(shared) = Shared::new("sync-push") else { return };
    let ours = shared.commit("mine", 1, "Ours");
    assert_eq!(shared.state(), Some((1, 0)));
    assert_eq!(shared.push("mine"), Pushed::Done("origin".into()));
    assert_eq!((shared.state(), shared.git("shared.git", &["rev-parse", "start"])), (Some((0, 0)), ours));
}

#[test]
fn a_fetch_tells_what_is_behind_and_a_pull_takes_it() {
    let Some(shared) = Shared::new("sync-fetch") else { return };
    let theirs = shared.commit("colleague", 1, "Theirs");
    shared.push("colleague");
    assert_eq!(shared.state(), Some((0, 0)), "as of the last fetch");
    let dir = shared.dir("mine");
    with(&dir, &shared.entry, |order| fetch(order, None, &|| false)).unwrap();
    assert_eq!(shared.state(), Some((0, 1)));
    let ready = prepared(&dir, &shared.entry);
    assert!(matches!(merged(&dir, &shared.entry, &ready, &|| false).unwrap(), Merged::Done { .. }));
    assert_eq!((shared.git("mine", &["rev-parse", "HEAD"]), load(&dir, &shared.entry).pages[1].description.as_str()), (theirs, "Theirs"));
}

#[test]
fn a_refused_push_goes_after_a_pull_that_merges() {
    let Some(shared) = Shared::new("sync-diverged") else { return };
    let theirs = shared.commit("colleague", 1, "Theirs");
    shared.push("colleague");
    shared.commit("mine", 2, "Ours");
    assert!(matches!(shared.push("mine"), Pushed::Refused(_)));
    assert_eq!(shared.git("shared.git", &["rev-parse", "start"]), theirs, "nothing was forced");
    let dir = shared.dir("mine");
    let ready = prepared(&dir, &shared.entry);
    assert_eq!(ready.check, Some(Ok(Vec::new())));
    merged(&dir, &shared.entry, &ready, &|| false).unwrap();
    assert_eq!(shared.push("mine"), Pushed::Done("origin".into()));
    let prj = load(&dir, &shared.entry);
    assert_eq!((prj.pages[1].description.as_str(), prj.pages[2].description.as_str()), ("Theirs", "Ours"));
}

#[test]
fn the_first_push_of_a_branch_sets_its_upstream_branch() {
    let Some(shared) = Shared::new("sync-first") else { return };
    shared.git("mine", &["checkout", "-q", "-b", "new/one"]);
    assert_eq!(shared.push("mine"), Pushed::Done("origin".into()));
    assert_eq!(status(&shared.dir("mine")).unwrap().upstream.as_deref(), Some("origin/new/one"));
}

/// The remote is gone, as without a network: a message, and nothing changed.
#[test]
fn a_remote_that_cannot_be_reached_changes_nothing() {
    let Some(shared) = Shared::new("sync-gone") else { return };
    let ours = shared.commit("mine", 1, "Ours");
    std::fs::rename(shared.repo.0.join("shared.git"), shared.repo.0.join("moved.git")).unwrap();
    let (dir, entry) = (shared.dir("mine"), &shared.entry);
    assert!(with(&dir, entry, |order| fetch(order, None, &|| false)).is_err());
    assert!(with(&dir, entry, |order| prepare(order, &|| false)).is_err());
    assert!(with(&dir, entry, |order| push(order, None, &|| false)).is_err());
    assert_eq!((shared.git("mine", &["rev-parse", "HEAD"]), shared.state()), (ours, Some((1, 0))));
}
