//! The settings the editor keeps between sessions in the storage of eframe, as JSON
//! (`openecraft_ui::io::stored`: the desktop also reads what was stored before as
//! RON).

use serde::{de::DeserializeOwned, Serialize};

/// The app's store: the autosaved project, chats, sign-ins and kept changes. The tests
/// of this crate get one of their own per test (thread), never the user's.
pub fn app_store() -> openecraft_ui::io::Store {
    if cfg!(test) {
        thread_local!(static EMPTIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        let dir = std::env::temp_dir().join(format!("openecraft-test-store-{}-{:?}", std::process::id(), std::thread::current().id()));
        // Process ids come again: what an earlier run left in the folder is not this test's.
        if !EMPTIED.with(|emptied| emptied.replace(true)) {
            let _ = std::fs::remove_dir_all(&dir);
        }
        openecraft_ui::io::Store::at(dir.display().to_string())
    } else {
        openecraft_ui::io::Store::new("OpenECraft")
    }
}

pub fn get<T: DeserializeOwned>(storage: &dyn eframe::Storage, key: &str) -> Option<T> {
    storage.get_string(key).and_then(|text| openecraft_ui::io::stored(&text))
}

/// [`get`] of a big type with the reader of its library (`openecraft_ui::io::stored_as`).
pub fn get_as<T: DeserializeOwned>(storage: &dyn eframe::Storage, key: &str, json: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    storage.get_string(key).and_then(|text| openecraft_ui::io::stored_as(&text, json))
}

pub fn set<T: Serialize>(storage: &mut dyn eframe::Storage, key: &str, value: &T) {
    if let Ok(text) = serde_json::to_string(value) {
        storage.set_string(key, text);
    }
}

#[cfg(test)]
mod tests;
