//! Folders of the user on the desktop: the data folder of an app, where eframe keeps
//! its storage, the folder of the user's project templates and the settings files of
//! the levels of this computer, which the editor and the command line share.

use openecraft_core::model::properties::Values;
use openecraft_core::settings::{self, Levels, SettingLevel};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Environment variable naming the folder of the project templates.
pub const TEMPLATES_VAR: &str = "OPENECRAFT_TEMPLATES";

fn env(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Folder for the data of the app `app`, as eframe chooses it for its own storage;
/// `None` without a home folder (in the browser).
pub fn data_dir(app: &str) -> Option<PathBuf> {
    let home = env("HOME").or_else(|| env("USERPROFILE"));
    let base = if cfg!(target_os = "windows") {
        env("APPDATA").or_else(|| home.map(|h| h.join("AppData").join("Roaming")))?
    } else if cfg!(target_os = "macos") {
        home?.join("Library").join("Application Support")
    } else {
        env("XDG_DATA_HOME").or_else(|| home.map(|h| h.join(".local").join("share")))?
    };
    Some(base.join(app).join("data"))
}

/// Folder for the data of the app `app` that belongs to this computer, which a roaming
/// profile does not carry to the other computers of the user: on Windows in the local
/// application data (`%LOCALAPPDATA%`), elsewhere [`data_dir`]; `None` without a home
/// folder (in the browser).
pub fn machine_data_dir(app: &str) -> Option<PathBuf> {
    if !cfg!(target_os = "windows") {
        return data_dir(app);
    }
    let home = env("USERPROFILE").or_else(|| env("HOME"));
    let base = env("LOCALAPPDATA").or_else(|| home.map(|h| h.join("AppData").join("Local")))?;
    Some(base.join(app).join("data"))
}

/// Folder of the project templates: [`TEMPLATES_VAR`], otherwise `templates` in the
/// data folder of the editor.
pub fn templates_dir() -> Option<PathBuf> {
    templates_dir_from(env(TEMPLATES_VAR), data_dir("OpenECraft"))
}

fn templates_dir_from(var: Option<PathBuf>, data: Option<PathBuf>) -> Option<PathBuf> {
    var.or_else(|| data.map(|d| d.join("templates")))
}

/// The settings file of a level of this computer (`openecraft_core::settings`): the user's
/// in the data folder, the workstation's in the local data folder, the company's named by
/// [`settings::COMPANY_VAR`]; `None` for the other levels and without a folder.
pub fn settings_file(level: SettingLevel) -> Option<PathBuf> {
    match level {
        SettingLevel::User => data_dir("OpenECraft").map(|d| d.join("settings").join("user.json")),
        SettingLevel::Workstation => machine_data_dir("OpenECraft").map(|d| d.join("settings").join("workstation.json")),
        SettingLevel::Company => env(settings::COMPANY_VAR),
        SettingLevel::Default | SettingLevel::Project => None,
    }
}

/// Reads the settings files of this computer and puts their levels in place. A file that
/// is missing gives no values; one that cannot be read, and values it holds that are no
/// setting, give a note each and are left out.
pub fn install_settings() -> Vec<String> {
    let (mut levels, mut notes) = (Levels::default(), Vec::new());
    for level in SettingLevel::OUTER {
        let Some(path) = settings_file(level) else { continue };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                notes.push(tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)));
                continue;
            }
        };
        match settings::parse(&text) {
            Ok((values, skipped)) => {
                if let Some(at) = levels.of_mut(level) {
                    *at = values;
                }
                notes.extend(skipped.into_iter().map(|n| format!("{}: {n}", path.display())));
            }
            Err(e) => notes.push(format!("{}: {e}", path.display())),
        }
    }
    settings::install(levels);
    notes
}

/// Sets a setting in the settings file `path` ("" removes it), checked as the setting checks
/// it; what else the file holds stays, also keys this version does not know. Returns the
/// settings of the file.
pub fn write_settings_file(path: &Path, key: &str, value: &str) -> Result<Values, String> {
    let mut raw: BTreeMap<String, serde_json::Value> = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| tr_fmt!("Not a settings file: {}", e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))),
    };
    let mut checked = Values::new();
    let key = settings::set_in(&mut checked, key, value)?;
    match checked.remove(key) {
        Some(v) => raw.insert(key.to_string(), v.into()),
        None => raw.remove(key),
    };
    let text = serde_json::to_string_pretty(&raw).unwrap_or_default();
    let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(path, &text));
    written.map_err(|e| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e)))?;
    Ok(settings::parse(&text)?.0)
}

/// Writes a setting to the file of a level of this computer and puts the new values in
/// place at once. Returns the file.
pub fn set_setting_level(level: SettingLevel, key: &str, value: &str) -> Result<PathBuf, String> {
    let path = settings_file(level).ok_or_else(|| tr_fmt!("No settings file for the level {}", level.key()))?;
    let values = write_settings_file(&path, key, value)?;
    let mut levels = settings::installed();
    if let Some(at) = levels.of_mut(level) {
        *at = values;
    }
    settings::install(levels);
    Ok(path)
}

#[cfg(test)]
mod tests;
