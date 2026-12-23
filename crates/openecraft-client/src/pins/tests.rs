use super::*;

// The pins are global: one test changes them.
#[test]
fn pins_are_trusted_stored_and_removed() {
    let _turn = lock(&TEST_LOCK);
    assert_eq!(origin("https://Parts.Lan:8090/api/x?y"), Some("https://parts.lan:8090".into()));
    assert_eq!(origin("https://parts.lan:443/"), Some("https://parts.lan".into()));
    assert_eq!(origin("not a url"), None);

    let file = std::env::temp_dir().join(format!("oec-pins-{}", std::process::id())).join("pins.json");
    let _ = std::fs::remove_file(&file);
    use_file(file.clone()).unwrap();
    assert!(all().is_empty());
    let (site, fp) = ("https://parts.lan:8090", "AB:12:CD:34:EF:56:78:90:11");

    let first = refuse(site, fp);
    assert_eq!(first.trusted, None);
    assert_eq!(first.code(), "AB12-CD34-EF56-7890");
    assert!(first.message().contains("AB12-CD34-EF56-7890"), "{}", first.message());
    assert_eq!(pending().map(|r| r.origin), Some(site.to_string()), "the applications ask");
    dismiss(site);
    assert_eq!(pending(), None);

    refuse(site, fp);
    trust(site, fp);
    assert_eq!(pending(), None, "trusting answers the question");
    assert_eq!(get(site).as_deref(), Some(fp));
    let stored: Pins = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored.get(site).map(String::as_str), Some(fp));

    let changed = refuse(site, "99:88:77:66:55:44:33:22:11");
    assert_eq!(changed.trusted.as_deref(), Some(fp));
    assert!(changed.message().contains("9988-7766-5544-3322") && changed.message().contains("AB12-CD34-EF56-7890"), "{}", changed.message());
    assert_eq!(pending(), None, "a changed certificate is refused, not asked about");

    remove(site);
    assert_eq!(get(site), None);
    use_file(file.clone()).unwrap();
    assert!(all().is_empty(), "removed from the file too");

    assert!(!accepted(fp));
    accept("ab12-cd34-ef56-7890");
    assert!(accepted(fp));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}
