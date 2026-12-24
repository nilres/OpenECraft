use super::*;
use std::cell::RefCell;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-updater-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn answer(status: u16, body: &[u8]) -> ehttp::Result<ehttp::Response> {
    Ok(ehttp::Response { url: String::new(), ok: (200..300).contains(&status), status, status_text: String::new(), headers: Default::default(), bytes: body.to_vec() })
}

const SETUP: &str = "OpenECraft-9.0.0-setup.exe";

/// A server with the release 9.0.0: its JSON, the sums and the setup; `sum` is the
/// checksum listed for the setup.
fn server(setup: &'static [u8], sum: String) -> impl Fn(&ehttp::Request) -> ehttp::Result<ehttp::Response> {
    let release = format!(
        r#"{{"tag_name":"v9.0.0","html_url":"https://example.org/v9","assets":[
            {{"name":"SHA256SUMS","browser_download_url":"https://example.org/sums"}},
            {{"name":"{SETUP}","browser_download_url":"https://example.org/setup"}}]}}"#
    );
    move |req: &ehttp::Request| match req.url.as_str() {
        u if u.ends_with("/releases/latest") => answer(200, release.as_bytes()),
        "https://example.org/sums" => answer(200, format!("{sum}  {SETUP}\n").as_bytes()),
        "https://example.org/setup" => answer(200, setup),
        _ => answer(404, b""),
    }
}

fn current() -> Version {
    Version::parse("0.1.0").unwrap()
}

#[test]
fn installations_are_told_apart() {
    let dir = temp("detect");
    let exe = dir.join("openecraft.exe");
    std::fs::write(&exe, b"").unwrap();
    assert_eq!(Install::of("windows", &exe, None), Install::Other, "a build without the setup");
    std::fs::write(dir.join("unins000.exe"), b"").unwrap();
    assert_eq!(Install::of("windows", &exe, None), Install::WindowsSetup(dir.clone()));
    let image = dir.join("OpenECraft.AppImage");
    assert_eq!(Install::of("linux", &exe, Some(image.clone())), Install::Other, "no such file");
    std::fs::write(&image, b"").unwrap();
    assert_eq!(Install::of("linux", &exe, Some(image.clone())), Install::AppImage(image));
    assert_eq!(Install::of("linux", &exe, None), Install::Other, "a package of the distribution");
    let bundle = dir.join("OpenECraft.app");
    assert_eq!(Install::of("macos", &bundle.join("Contents/MacOS/openecraft"), None), Install::MacBundle(bundle.clone()));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "no probe left in the folder");
    assert_eq!(Install::of("macos", Path::new("/usr/local/bin/openecraft"), None), Install::Other);
    assert_eq!(Install::Other.package(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_windows_setup_waits_for_the_end_of_the_editor() {
    let staging = temp("setup");
    let fetch = server(b"new setup", update::sha256(b"new setup"));
    let states = RefCell::new(Vec::new());
    let install = Install::WindowsSetup(staging.join("app"));
    let (state, setup) = run(&install, &current(), &Wish::default(), &fetch, &staging, &|s| states.borrow_mut().push(s));
    assert_eq!(state, State::Ready { version: "9.0.0".into(), page: "https://example.org/v9".into() });
    assert_eq!(states.into_inner(), vec![State::Downloading { version: "9.0.0".into() }]);
    let setup = setup.unwrap();
    assert_eq!(setup, staging.join(SETUP));
    assert_eq!(std::fs::read(&setup).unwrap(), b"new setup");
    // The next start takes the setup downloaded before.
    let offline_setup = |req: &ehttp::Request| if req.url.ends_with("/setup") { Err("io: Connection refused".to_string()) } else { fetch(req) };
    let (state, again) = run(&install, &current(), &Wish::default(), &offline_setup, &staging, &|_| {});
    assert!(matches!(state, State::Ready { .. }), "{state:?}");
    assert_eq!(again, Some(setup));
    // Once the version is installed the setup is removed.
    let (state, _) = run(&install, &Version::parse("9.0.0").unwrap(), &Wish::default(), &fetch, &staging, &|_| {});
    assert_eq!(state, State::UpToDate);
    assert!(!staging.exists());
}

#[test]
fn an_appimage_is_replaced_at_once() {
    let dir = temp("appimage");
    let image = dir.join("OpenECraft.AppImage");
    std::fs::write(&image, b"old").unwrap();
    let install = Install::AppImage(image.clone());
    let file = Package::AppImage.file_name(&Version::parse("9.0.0").unwrap(), std::env::consts::ARCH);
    let release = format!(
        r#"{{"tag_name":"v9.0.0","html_url":"p","assets":[{{"name":"SHA256SUMS","browser_download_url":"s"}},{{"name":"{file}","browser_download_url":"f"}}]}}"#
    );
    let sums = format!("{}  {file}\n", update::sha256(b"new"));
    let fetch = |req: &ehttp::Request| match req.url.as_str() {
        "s" => answer(200, sums.as_bytes()),
        "f" => answer(200, b"new"),
        _ => answer(200, release.as_bytes()),
    };
    let (state, setup) = run(&install, &current(), &Wish::default(), &fetch, &dir.join("staging"), &|_| {});
    assert!(matches!(state, State::Ready { .. }), "{state:?}");
    assert_eq!(setup, None);
    assert_eq!(std::fs::read(&image).unwrap(), b"new");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no download left beside it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_download_is_not_installed() {
    let staging = temp("damaged");
    let fetch = server(b"tampered", update::sha256(b"new setup"));
    let (state, setup) = run(&Install::WindowsSetup(staging.clone()), &current(), &Wish::default(), &fetch, &staging, &|_| {});
    assert!(matches!(&state, State::Failed { page, .. } if page == "https://example.org/v9"), "{state:?}");
    assert_eq!(setup, None);
    assert!(!staging.join(SETUP).exists());
    let _ = std::fs::remove_dir_all(&staging);
}

#[test]
fn other_installations_are_only_told() {
    let staging = temp("other");
    let fetch = server(b"new setup", update::sha256(b"new setup"));
    let downloads = RefCell::new(0);
    let counting = |req: &ehttp::Request| {
        *downloads.borrow_mut() += 1;
        fetch(req)
    };
    let (state, _) = run(&Install::Other, &current(), &Wish::default(), &counting, &staging, &|_| {});
    assert_eq!(state, State::Available { version: "9.0.0".into(), page: "https://example.org/v9".into() });
    assert_eq!(downloads.into_inner(), 1, "only the release was asked for");
    // A release without the file of the installation is only told as well.
    let (state, _) = run(&Install::AppImage(staging.join("x.AppImage")), &current(), &Wish::default(), &fetch, &staging, &|_| {});
    assert!(matches!(state, State::Available { .. }), "{state:?}");
    let _ = std::fs::remove_dir_all(&staging);
}

#[test]
fn without_a_connection_the_check_fails_quietly() {
    let staging = temp("offline");
    let offline = |_: &ehttp::Request| Err("io: Connection refused (os error 111)".to_string());
    let states = RefCell::new(Vec::new());
    let (state, setup) = run(&Install::WindowsSetup(staging.clone()), &current(), &Wish::default(), &offline, &staging, &|s| states.borrow_mut().push(s));
    assert!(matches!(&state, State::Failed { page, .. } if page.is_empty()), "{state:?}");
    assert_eq!(setup, None);
    assert!(states.into_inner().is_empty(), "nothing was downloaded");
    // No release published yet.
    let none = |_: &ehttp::Request| answer(404, b"");
    assert_eq!(run(&Install::Other, &current(), &Wish::default(), &none, &staging, &|_| {}).0, State::UpToDate);
    let _ = std::fs::remove_dir_all(&staging);
}

#[test]
fn bundles_are_swapped_whole() {
    let dir = temp("bundle");
    let target = dir.join("OpenECraft.app");
    let new = sibling(&target, "new");
    for (d, text) in [(&target, "old"), (&new, "new")] {
        std::fs::create_dir_all(d.join("Contents")).unwrap();
        std::fs::write(d.join("Contents/version"), text).unwrap();
    }
    swap_in(&new, &target).unwrap();
    assert_eq!(std::fs::read_to_string(target.join("Contents/version")).unwrap(), "new");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "the old bundle is removed");
    // Without the new bundle the old one stays.
    assert!(swap_in(&new, &target).is_err());
    assert!(target.join("Contents/version").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_state_is_polled_once_per_change() {
    let mut updater = Updater { install: Install::Other, shared: Arc::default(), seen: State::Idle, manual: false, restart: false, hold: false };
    assert_eq!(updater.poll(), None);
    updater.shared.lock().unwrap().state = State::UpToDate;
    assert_eq!(updater.poll(), Some(State::UpToDate));
    assert_eq!(updater.poll(), None);
    assert!(!updater.busy());
    updater.shared.lock().unwrap().state = State::Checking;
    assert!(updater.busy());
}

#[test]
fn a_new_release_is_only_offered_until_the_user_decides() {
    let staging = temp("offered");
    let downloads = std::cell::Cell::new(0);
    let fetch = server(b"setup", update::sha256(b"setup"));
    let counting = |r: &ehttp::Request| {
        if r.url.starts_with("https://example.org/") {
            downloads.set(downloads.get() + 1);
        }
        fetch(r)
    };
    let install = Install::WindowsSetup(staging.clone());
    let offered = State::Offered { version: "9.0.0".into(), page: "https://example.org/v9".into() };
    let (state, setup) = run(&install, &current(), &Policy::Ask.wish(false, ""), &counting, &staging, &|_| {});
    assert_eq!(state, offered);
    assert!(setup.is_none());
    assert_eq!(downloads.get(), 0, "nothing is downloaded before the user says so");
    // A check asked for offers too; Install update then downloads and installs it.
    assert_eq!(run(&install, &current(), &Policy::Ask.wish(true, ""), &counting, &staging, &|_| {}).0, offered);
    let (state, setup) = run(&install, &current(), &Wish::default(), &counting, &staging, &|_| {});
    assert!(matches!(state, State::Ready { .. }), "{state:?}");
    assert!(setup.is_some());
}

#[test]
fn a_skipped_release_is_passed_over_at_start_only() {
    let staging = temp("skipped");
    let fetch = server(b"setup", update::sha256(b"setup"));
    let install = Install::WindowsSetup(staging.clone());
    let (state, setup) = run(&install, &current(), &Policy::Automatic.wish(false, "9.0.0"), &fetch, &staging, &|_| {});
    assert_eq!(state, State::Skipped { version: "9.0.0".into(), page: "https://example.org/v9".into() });
    assert!(setup.is_none());
    // A release newer than the skipped one is installed as before.
    let (state, _) = run(&install, &current(), &Policy::Automatic.wish(false, "8.5.0"), &fetch, &staging, &|_| {});
    assert!(matches!(state, State::Ready { .. }), "{state:?}");
    // File › Help › Check for updates finds the skipped one again.
    assert_eq!(Policy::Automatic.wish(true, "9.0.0"), Wish::default());
}

#[test]
fn the_policies_decide_what_a_check_does() {
    assert!(Policy::Automatic.looks_at_start() && Policy::Ask.looks_at_start());
    assert!(!Policy::Off.looks_at_start(), "updates switched off completely");
    assert!(!Policy::Automatic.wish(false, "").offer_only);
    assert!(Policy::Ask.wish(false, "").offer_only);
    assert!(Policy::Off.wish(true, "").offer_only, "a check asked for with updates off only offers");
    assert_eq!(Policy::default(), Policy::Automatic);
}

#[test]
fn a_held_or_skipped_setup_does_not_run_at_the_end() {
    let mut updater = Updater { install: Install::WindowsSetup(temp("held")), shared: Arc::default(), seen: State::Idle, manual: false, restart: false, hold: false };
    updater.shared.lock().unwrap().state = State::Ready { version: "9.0.0".into(), page: "p".into() };
    assert!(updater.postponable());
    assert_eq!(updater.skippable().as_deref(), Some("9.0.0"));
    updater.hold = true;
    assert!(!updater.postponable(), "held already");
    updater.skip("9.0.0");
    assert_eq!(updater.state(), State::Skipped { version: "9.0.0".into(), page: "p".into() });
    assert!(updater.shared.lock().unwrap().setup.is_none());
    updater.finish();
    // An AppImage was replaced at once: nothing to skip or hold.
    let appimage = Updater { install: Install::AppImage(temp("held").join("x.AppImage")), shared: Arc::default(), seen: State::Idle, manual: false, restart: false, hold: false };
    appimage.shared.lock().unwrap().state = State::Ready { version: "9.0.0".into(), page: "p".into() };
    assert!(!appimage.postponable());
    assert_eq!(appimage.skippable(), None);
}

#[test]
fn app_bundles_the_editor_cannot_replace_are_only_told() {
    let dir = temp("readonly");
    // Gatekeeper's read-only copy of an app started from its download (#506).
    let translocated = dir.join("AppTranslocation/1F2E/d/OpenECraft.app");
    std::fs::create_dir_all(&translocated).unwrap();
    assert_eq!(Install::of("macos", &translocated.join("Contents/MacOS/openecraft"), None), Install::Other);
    // A folder that cannot be written (here: one that does not exist).
    let missing = dir.join("missing/OpenECraft.app");
    assert_eq!(Install::of("macos", &missing.join("Contents/MacOS/openecraft"), None), Install::Other);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_disk_image_that_could_not_be_installed_is_kept_for_the_user() {
    let dir = temp("dmg");
    let staging = dir.join("staging");
    let file = Package::MacDiskImage.file_name(&Version::parse("9.0.0").unwrap(), std::env::consts::ARCH);
    let release = format!(
        r#"{{"tag_name":"v9.0.0","html_url":"p","assets":[{{"name":"SHA256SUMS","browser_download_url":"s"}},{{"name":"{file}","browser_download_url":"f"}}]}}"#
    );
    let sums = format!("{}  {file}\n", update::sha256(b"not a disk image"));
    let downloads = std::cell::Cell::new(0);
    let fetch = |req: &ehttp::Request| match req.url.as_str() {
        "s" => answer(200, sums.as_bytes()),
        "f" => {
            downloads.set(downloads.get() + 1);
            answer(200, b"not a disk image")
        }
        _ => answer(200, release.as_bytes()),
    };
    // `hdiutil` cannot mount it (or does not exist): the bundle stays as it is.
    let install = Install::MacBundle(dir.join("OpenECraft.app"));
    let (state, setup) = run(&install, &current(), &Wish::default(), &fetch, &staging, &|_| {});
    let State::Downloaded { version, page, file: kept, error } = &state else { panic!("{state:?}") };
    assert_eq!((version.as_str(), page.as_str()), ("9.0.0", "p"));
    assert_eq!(kept, &staging.join(&file));
    assert_eq!(std::fs::read(kept).unwrap(), b"not a disk image");
    assert!(!error.is_empty());
    assert_eq!(setup, None);
    // Install update tries again with the kept image, without downloading it again.
    let (again, _) = run(&install, &current(), &Wish::default(), &fetch, &staging, &|_| {});
    assert!(matches!(again, State::Downloaded { .. }), "{again:?}");
    assert_eq!(downloads.get(), 1);
    // It can be skipped like an offered release.
    let mut updater = Updater { install, shared: Arc::default(), seen: State::Idle, manual: false, restart: false, hold: false };
    updater.shared.lock().unwrap().state = state;
    assert_eq!(updater.skippable().as_deref(), Some("9.0.0"));
    updater.skip("9.0.0");
    assert_eq!(updater.state(), State::Skipped { version: "9.0.0".into(), page: "p".into() });
    assert_eq!(updater.open_download(), Ok(()), "nothing to open any more");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_app_management_refusal_is_explained() {
    let path = Path::new("/Applications/OpenECraft.app");
    let refused = move_error(path, std::io::Error::from_raw_os_error(1));
    assert!(refused.contains("App Management") && refused.contains("/Applications/OpenECraft.app"), "{refused}");
    let other = move_error(path, std::io::Error::new(std::io::ErrorKind::NotFound, "gone"));
    assert!(!other.contains("App Management") && other.contains("gone"), "{other}");
}

#[test]
fn the_setup_runs_silently_and_keeps_its_log() {
    let setup = Path::new("C:/Temp/openecraft-update").join(SETUP);
    let args = |restart| setup_command(&setup, restart).get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
    let log = format!("/LOG={}", setup.with_file_name("setup.log").display());
    let mut expected: Vec<String> = SETUP_ARGS.iter().map(|a| a.to_string()).collect();
    expected.push(log);
    assert_eq!(args(false), expected);
    expected.push("/RESTART=1".into());
    assert_eq!(args(true), expected);
}

#[test]
fn the_installation_file_switches_the_check_at_start() {
    assert_eq!(parse_installation(r#"{"update_check": false}"#), Ok((Some(false), vec![])));
    assert_eq!(parse_installation("\u{feff}{\"update_check\": \"on\", \"later\": 1}"), Ok((Some(true), vec!["later".to_string()])));
    // The spellings of the settings levels, in any case, and numbers.
    for off in [r#""Off""#, r#""FALSE""#, "0", r#""no""#, r#""0""#] {
        assert_eq!(parse_installation(&format!(r#"{{"update_check": {off}}}"#)), Ok((Some(false), vec![])), "{off}");
    }
    for on in [r#""Yes""#, "1", r#""TRUE""#, "true"] {
        assert_eq!(parse_installation(&format!(r#"{{"update_check": {on}}}"#)), Ok((Some(true), vec![])), "{on}");
    }
    assert_eq!(parse_installation(r#"{"other": true}"#), Ok((None, vec!["other".to_string()])));
    // A value it does not know is told apart from a file that cannot be read.
    assert_eq!(parse_installation(r#"{"update_check": 3}"#), Err(Unread::BadValue("3".into(), vec![])));
    assert_eq!(parse_installation(r#"{"update_check": "maybe"}"#), Err(Unread::BadValue(r#""maybe""#.into(), vec![])));
    assert!(matches!(parse_installation("update_check = false"), Err(Unread::Error(_))));
    // Off wins over every policy, so does the variable of the computer.
    for policy in Policy::ALL {
        assert_eq!(at_start(policy, Some(false), false), None);
        assert_eq!(at_start(policy, None, true), None);
        assert_eq!(at_start(policy, Some(true), true), None);
    }
    // On looks even with updates off, and then offers what it finds.
    assert_eq!(at_start(Policy::Off, Some(true), false), Some(Policy::Ask));
    assert_eq!(at_start(Policy::Automatic, Some(true), false), Some(Policy::Automatic));
    // Without a file the user's policy decides, as before.
    assert_eq!(at_start(Policy::Off, None, false), None);
    assert_eq!(at_start(Policy::Ask, None, false), Some(Policy::Ask));
}

#[test]
fn the_installation_file_is_read_beside_the_program() {
    let dir = temp("installation");
    let exe = dir.join("openecraft.exe");
    let files = install_files("windows", &exe, None);
    assert_eq!(files, vec![dir.join(INSTALL_FILE)]);
    assert_eq!(install_files("linux", &exe, None).last(), Some(&Path::new("/etc/openecraft").join(INSTALL_FILE)));
    // On macOS a folder outside the signed bundle comes first.
    assert_eq!(install_files("macos", &exe, None)[0], Path::new("/Library/Application Support/OpenECraft").join(INSTALL_FILE));
    // None there: the policy decides.
    assert_eq!(Installation::read(&files), Installation::default());
    std::fs::write(dir.join(INSTALL_FILE), r#"{"update_check": false}"#).unwrap();
    let missing = dir.join("missing.json");
    let read = Installation::read(&[missing.clone(), dir.join(INSTALL_FILE)]);
    assert_eq!(read, Installation { update_check: Some(false), file: Some(dir.join(INSTALL_FILE)), error: None, bad_value: None, unknown: vec![] });
    // A file that is there but cannot be read switches nothing, stops the search and is told.
    let broken = dir.join("broken.json");
    std::fs::write(&broken, "not json").unwrap();
    let read = Installation::read(&[broken.clone(), dir.join(INSTALL_FILE)]);
    assert_eq!((read.update_check, read.file), (None, Some(broken)));
    assert!(read.error.is_some_and(|e| e.contains("not a settings file")));
}

#[test]
fn an_appimage_reads_the_installation_file_beside_the_appimage() {
    let mount = Path::new("/tmp/.mount_abc123/usr/bin/openecraft");
    let appimage = Path::new("/opt/apps/OpenECraft.AppImage");
    let appdir = Path::new("/tmp/.mount_abc123");
    let files = install_files("linux", mount, Some((appimage, appdir)));
    assert_eq!(files, vec![Path::new("/opt/apps").join(INSTALL_FILE), Path::new("/etc/openecraft").join(INSTALL_FILE)]);
    // A program outside the mount inherited `$APPIMAGE` from an AppImage that started it.
    let tarball = Path::new("/opt/openecraft/openecraft");
    assert_eq!(install_files("linux", tarball, Some((appimage, appdir)))[0], Path::new("/opt/openecraft").join(INSTALL_FILE));
    // Elsewhere `$APPIMAGE` means nothing.
    assert_eq!(install_files("windows", Path::new("/x/openecraft.exe"), Some((appimage, Path::new("/x")))), vec![Path::new("/x").join(INSTALL_FILE)]);
}

#[test]
fn an_installation_file_in_utf16_is_read() {
    let text = "{\"update_check\": false}";
    let le: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let be: Vec<u8> = [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    let utf8: Vec<u8> = [0xef, 0xbb, 0xbf].into_iter().chain(text.bytes()).collect();
    for bytes in [le.clone(), be, utf8, text.as_bytes().to_vec()] {
        assert_eq!(decode_text(&bytes).map_err(Unread::Error).and_then(|t| parse_installation(&t)), Ok((Some(false), vec![])));
    }
    // As Windows PowerShell 5.1 writes it.
    let dir = temp("installation-utf16");
    let file = dir.join(INSTALL_FILE);
    std::fs::write(&file, le).unwrap();
    assert_eq!(Installation::read(std::slice::from_ref(&file)).update_check, Some(false));
    assert!(decode_text(&[0x80, 0x81]).is_err());
}

#[test]
fn a_value_of_the_installation_file_it_does_not_know_is_told() {
    let dir = temp("installation-value");
    let file = dir.join(INSTALL_FILE);
    std::fs::write(&file, r#"{"update_check": "maybe"}"#).unwrap();
    let read = Installation::read(std::slice::from_ref(&file));
    assert_eq!((read.update_check, read.error, read.bad_value), (None, None, Some(r#""maybe""#.to_string())));
}

#[test]
fn unknown_keys_of_the_installation_file_are_told() {
    let dir = temp("installation-keys");
    let file = dir.join(INSTALL_FILE);
    for text in [r#"{"updateCheck": false}"#, r#"{"Update_Check": false}"#] {
        std::fs::write(&file, text).unwrap();
        let read = Installation::read(std::slice::from_ref(&file));
        assert_eq!(read.update_check, None, "{text}");
        assert_eq!(read.unknown.len(), 1, "{text}");
    }
}

/// What an update downloads is run: a certificate the user trusted does not count.
#[test]
fn updates_take_no_certificate_the_user_trusted() {
    use openecraft_client::pins;
    let app = axum::Router::new().route("/", axum::routing::get(|| async { "setup" }));
    let (site, fingerprint) = openecraft_auth::tls::self_signed_test_server("updater", app);
    pins::server(&site);
    let ask = || super::fetch(&ehttp::Request::get(format!("{site}/")));
    assert!(ask().is_err());
    assert!(pins::pending().is_none_or(|q| q.origin != site), "no question");
    pins::trust(&site, &fingerprint);
    assert!(ask().is_err());
}
