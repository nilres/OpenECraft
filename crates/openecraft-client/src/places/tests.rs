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
