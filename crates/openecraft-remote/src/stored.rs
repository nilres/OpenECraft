//! The app's store of the editor (`openecraft_ui::io::Store`), shared by the link to a
//! project server and the editor's panes.

/// The app's store: the autosaved project, chats, sign-ins and kept changes. The tests
/// get one of their own per test (thread), never the user's: those of this crate, and
/// those of the crates above it, which turn on the feature `test-support` for their tests.
pub fn app_store() -> openecraft_ui::io::Store {
    if cfg!(any(test, feature = "test-support")) {
        thread_local!(static EMPTIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        let dir = std::env::temp_dir().join(format!("openecraft-test-support-{}-{:?}", std::process::id(), std::thread::current().id()));
        // Process ids come again: what an earlier run left in the folder is not this test's.
        if !EMPTIED.with(|emptied| emptied.replace(true)) {
            let _ = std::fs::remove_dir_all(&dir);
        }
        openecraft_ui::io::Store::at(dir.display().to_string())
    } else {
        openecraft_ui::io::Store::new("OpenECraft")
    }
}
