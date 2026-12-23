use super::*;

const SITE: &str = "https://parts.lan:8090";
const FIRST: &str = "AB:12:CD:34:EF:56:78:90:11:22:33:44:55";
const SECOND: &str = "99:88:77:66:55:44:33:22:11:00:AA:BB:CC";

/// A file of pins of its own for one test (the pins are global: tests take turns).
struct Kept(PathBuf);

fn kept(name: &str) -> Kept {
    let folder = std::env::temp_dir().join(format!("oec-pins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    use_file(folder.join("pins.json"));
    server(SITE);
    Kept(folder)
}

impl Kept {
    fn file(&self) -> PathBuf {
        self.0.join("pins.json")
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let mut state = lock(&STATE);
        state.file = None;
        state.pins.clear();
        state.waiting.clear();
        state.declined.clear();
        state.accepted.clear();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn pins_are_trusted_stored_and_removed() {
    let _turn = lock(&TEST_LOCK);
    assert_eq!(origin("https://Parts.Lan:8090/api/x?y"), Some(SITE.into()));
    assert_eq!(origin("https://parts.lan:443/"), Some("https://parts.lan".into()));
    assert_eq!(origin("not a url"), None);

    let kept = kept("stored");
    assert!(all().is_empty());
    let first = refuse(SITE, FIRST, Reason::SelfSigned);
    assert_eq!((first.trusted.as_deref(), first.code().as_str()), (None, "AB12-CD34-EF56-7890-1122-3344"));
    assert!(first.message().contains("AB12-CD34-EF56-7890-1122-3344"), "{}", first.message());
    answer(&pending().unwrap(), true);
    assert_eq!((pending(), get(SITE).as_deref()), (None, Some(FIRST)));
    assert_eq!(read(&kept.file()).unwrap().get(SITE).map(String::as_str), Some(FIRST));

    let changed = refuse(SITE, SECOND, Reason::SelfSigned);
    assert_eq!(changed.trusted.as_deref(), Some(FIRST));
    assert!(changed.message().contains("9988-7766-5544-3322-1100-AABB") && changed.message().contains("AB12-CD34-EF56-7890-1122-3344"), "{}", changed.message());
    assert_eq!(pending(), None, "a changed certificate is refused, not asked about");

    remove(SITE);
    assert_eq!(get(SITE), None);
    assert!(read(&kept.file()).unwrap().is_empty(), "removed from the file too");
}

#[test]
fn a_question_does_not_change_while_the_user_compares_its_code() {
    let _turn = lock(&TEST_LOCK);
    let _kept = kept("question");
    refuse(SITE, FIRST, Reason::SelfSigned);
    let shown = pending().unwrap();
    refuse(SITE, SECOND, Reason::SelfSigned);
    assert_eq!(pending().as_ref(), Some(&shown));
    answer(&shown, true);
    assert_eq!((get(SITE).as_deref(), pending()), (Some(FIRST), None));

    // An address that got a pin while its question was shown keeps that pin.
    remove(SITE);
    refuse(SITE, SECOND, Reason::SelfSigned);
    let shown = pending().unwrap();
    lock(&STATE).change(|pins| drop(pins.insert(SITE.into(), FIRST.into())));
    answer(&shown, true);
    assert_eq!(get(SITE).as_deref(), Some(FIRST));
    // Refused before that, reported after it: no question about a pinned address.
    refuse(SITE, FIRST, Reason::SelfSigned);
    assert_eq!(pending(), None);
}

#[test]
fn cancel_is_remembered_until_the_user_connects_on_purpose() {
    let _turn = lock(&TEST_LOCK);
    let _kept = kept("cancel");
    refuse(SITE, FIRST, Reason::SelfSigned);
    answer(&pending().unwrap(), false);
    refuse(SITE, FIRST, Reason::SelfSigned);
    assert_eq!((pending(), get(SITE)), (None, None), "not asked again, not trusted");
    connect_again("https://parts.lan:8090/projects");
    refuse(SITE, FIRST, Reason::SelfSigned);
    assert_eq!(pending().map(|r| r.fingerprint), Some(FIRST.to_string()));
    answer(&pending().unwrap(), false);
    refuse(SITE, SECOND, Reason::SelfSigned);
    assert_eq!(pending().map(|r| r.fingerprint), Some(SECOND.to_string()), "another certificate is another question");
}

#[test]
fn the_question_says_why_the_certificate_failed() {
    let _turn = lock(&TEST_LOCK);
    let _kept = kept("reason");
    let message = |reason| refuse(SITE, FIRST, reason).message();
    let plain = message(Reason::SelfSigned);
    assert!(message(Reason::OtherName).starts_with(&plain) && message(Reason::OtherName).contains("issued for another name"));
    assert!(message(Reason::OtherAuthority).starts_with(&plain) && message(Reason::OtherAuthority).contains("not one of the public ones"));
}

#[test]
fn only_servers_the_user_named_take_part() {
    let _turn = lock(&TEST_LOCK);
    let _kept = kept("named");
    assert_eq!(verdict(SITE, FIRST), Verdict::Unknown);
    let other = "https://other.lan:8090";
    trust(other, FIRST);
    assert_eq!(verdict(other, FIRST), Verdict::NotAsked, "not even with a pin");
    for public in PUBLIC {
        server(public);
        assert_eq!(verdict(&origin(public).unwrap(), FIRST), Verdict::NotAsked, "{public}");
    }
    // The requests of a server name it.
    let _ = crate::Endpoint { url: "https://a.lan".into(), token: String::new() }.info();
    let _ = crate::ProjectEndpoint { url: "https://b.lan".into(), token: String::new() }.info();
    let _ = crate::vault::VaultEndpoint { url: "https://c.lan".into(), ..Default::default() }.server_info();
    for named in ["https://a.lan", "https://b.lan", "https://c.lan"] {
        assert_eq!(verdict(named, FIRST), Verdict::Unknown, "{named}");
    }
}

#[test]
fn a_code_given_beforehand_counts_only_for_its_servers() {
    let _turn = lock(&TEST_LOCK);
    let _kept = kept("code");
    server("https://other.lan");
    accept("ab12-cd34-ef56-7890-1122-3344", &["https://parts.lan:8090/parts".to_string()]);
    assert_eq!(verdict(SITE, FIRST), Verdict::Trusted(None));
    assert_eq!(verdict("https://other.lan", FIRST), Verdict::Unknown);
    assert!(confirm(SITE, FIRST, &None));
    assert_eq!(get(SITE).as_deref(), Some(FIRST));
}

#[test]
fn a_handshake_does_not_bring_back_a_removed_or_replaced_pin() {
    let _turn = lock(&TEST_LOCK);
    let _kept = kept("handshake");
    trust(SITE, FIRST);
    let Verdict::Trusted(before) = verdict(SITE, FIRST) else { panic!("pinned") };
    assert!(confirm(SITE, FIRST, &before));
    remove(SITE);
    assert!(!confirm(SITE, FIRST, &before));
    assert_eq!(get(SITE), None);
    trust(SITE, SECOND);
    assert!(!confirm(SITE, FIRST, &before));
    assert_eq!(get(SITE).as_deref(), Some(SECOND));
}

#[test]
fn programs_do_not_undo_each_others_changes() {
    let _turn = lock(&TEST_LOCK);
    let kept = kept("programs");
    trust(SITE, FIRST);
    // Another program removes the pin; this one still has it in memory.
    rewrite(&kept.file(), |pins| drop(pins.remove(SITE))).unwrap();
    trust("https://other.lan", SECOND);
    assert_eq!(read(&kept.file()).unwrap().into_keys().collect::<Vec<_>>(), ["https://other.lan"]);
    rewrite(&kept.file(), |pins| drop(pins.remove("https://other.lan"))).unwrap();
    server("https://other.lan");
    assert_eq!(verdict("https://other.lan", SECOND), Verdict::Unknown, "a removed pin does not count here either");

    let file = kept.file();
    std::thread::scope(|s| {
        for t in 0..4 {
            let file = &file;
            s.spawn(move || (0..10).for_each(|n| drop(rewrite(file, |pins| drop(pins.insert(format!("https://{t}.lan:{n}"), FIRST.into()))).unwrap())));
        }
    });
    assert_eq!(read(&file).unwrap().len(), 40);
}

#[test]
fn a_damaged_file_is_left_alone_and_trusts_nothing() {
    let _turn = lock(&TEST_LOCK);
    let kept = kept("damaged");
    trust(SITE, FIRST);
    std::fs::write(kept.file(), "{").unwrap();
    use_file(kept.file());
    assert!(all().is_empty() && trouble().is_some());
    trust(SITE, FIRST);
    assert_eq!(get(SITE).as_deref(), Some(FIRST), "until the program ends");
    assert_eq!(std::fs::read_to_string(kept.file()).unwrap(), "{");
}
