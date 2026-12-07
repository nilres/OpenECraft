use super::*;

#[test]
fn templates_are_in_the_data_folder_unless_the_variable_names_one() {
    let data = PathBuf::from("data");
    assert_eq!(templates_dir_from(None, Some(data.clone())), Some(data.join("templates")));
    assert_eq!(templates_dir_from(Some("ours".into()), Some(data)), Some(PathBuf::from("ours")));
    assert_eq!(templates_dir_from(None, None), None);
    assert!(data_dir("OpenECraft").is_none_or(|d| d.ends_with("OpenECraft/data")));
}

#[test]
fn what_belongs_to_the_computer_is_kept_out_of_the_roaming_profile() {
    let dir = machine_data_dir("OpenECraft");
    assert!(dir.as_ref().is_none_or(|d| d.ends_with("OpenECraft/data")));
    match env("LOCALAPPDATA") {
        Some(local) if cfg!(target_os = "windows") => assert!(dir.is_some_and(|d| d.starts_with(local))),
        _ if !cfg!(target_os = "windows") => assert_eq!(dir, data_dir("OpenECraft")),
        _ => {}
    }
}

#[test]
fn set_setting_level_writes_the_user_file() {
    let dir = std::env::temp_dir().join(format!("oec-settings-{}", std::process::id()));
    let path = dir.join("settings").join("user.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{ "setting.from.newer": "kept" }"#).unwrap();
    let values = write_settings_file(&path, "warn_moved", "yes").unwrap();
    assert_eq!(values.get(settings::WARN_MOVED).map(String::as_str), Some("true"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("setting.from.newer"), "keys of a newer version stay: {text}");
    assert!(write_settings_file(&path, "warn_moved", "maybe").is_err());
    assert!(write_settings_file(&path, "no_setting", "1").is_err());
    assert!(write_settings_file(&path, "warn_moved", "").unwrap().is_empty());
    assert_eq!(settings_file(SettingLevel::Project), None);
    assert!(settings_file(SettingLevel::User).is_none_or(|p| p.ends_with("settings/user.json")));
    let _ = std::fs::remove_dir_all(dir);
}
