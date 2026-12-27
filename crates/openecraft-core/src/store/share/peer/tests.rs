use super::*;

fn peer(user: &str, computer: &str) -> Peer {
    Device::generate(user, computer).unwrap().peer()
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-peer-{tag}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_device_key_is_kept_by_its_user() {
    let dir = folder("device");
    let made = Device::load_or_create(&dir, "ann", "PC-1").unwrap();
    let read = Device::load_or_create(&dir, "ann", "PC-1").unwrap();
    assert_eq!(made.public(), read.public(), "the same key the next time");
    assert_ne!(Device::generate("ann", "PC-1").unwrap().public(), made.public());
    assert!(!format!("{made:?}").contains(&wire_hex_of(&made)), "the debug form hides the key");
    _ = std::fs::remove_dir_all(dir);
}

fn wire_hex_of(device: &Device) -> String {
    super::super::wire::hex(&device.key.to_bytes())
}

#[test]
fn the_keys_met_tell_a_known_key_a_new_computer_a_changed_or_lookalike_name_and_a_stranger() {
    let mut known = KnownPeers::default();
    let ann = peer("ann", "PC-1");
    assert_eq!(known.recognize(&ann), Recognition::New, "neither met: no warning");
    known.accept(&ann, 100);
    assert_eq!(known.recognize(&ann), Recognition::Known { since: 100 });
    // The same user on another computer: a note, and accepting adds the key.
    let laptop = peer("Ann", "LAPTOP-7");
    assert_eq!(known.recognize(&laptop), Recognition::NewComputer);
    known.accept(&laptop, 200);
    assert_eq!(known.users.len(), 1);
    assert_eq!(known.users[0].keys.len(), 2, "a user has several keys");
    assert_eq!(known.recognize(&ann), Recognition::Known { since: 100 }, "the first key stays");
    // Another key under a name met: double-check, also for a name that only looks the same.
    for (user, computer) in [("ann", "PC-1"), ("ann", "pc 1"), ("ann", "PC-l"), ("ANN", "PC-I")] {
        assert_eq!(known.recognize(&peer(user, computer)), Recognition::DoubleCheck { like: "ann (PC-1)".into() }, "{user} {computer}");
    }
    assert!(matches!(known.recognize(&peer("a nn", "PC-9")), Recognition::DoubleCheck { .. }), "a user that looks like one met");
    assert!(matches!(known.recognize(&peer("bob", "PC-1")), Recognition::New), "another user on a computer of the same name is a stranger");
    // Accepting a doubted key adds it; the old one stays until removed.
    let other = peer("ann", "PC-1");
    known.accept(&other, 300);
    assert_eq!(known.recognize(&other), Recognition::Known { since: 300 });
    assert_eq!(known.recognize(&ann), Recognition::Known { since: 100 });
    known.remove_key(&ann.key);
    assert!(matches!(known.recognize(&ann), Recognition::DoubleCheck { .. }));
    known.remove_user("ANN");
    assert!(known.users.is_empty() && known.recognize(&ann) == Recognition::New);
    // Kept in the folder of the program's data.
    let dir = folder("known");
    known.accept(&ann, 400);
    KnownPeers::change(&dir, |kept| *kept = known.clone()).unwrap();
    assert_eq!(KnownPeers::load(&dir).unwrap(), known);
    _ = std::fs::remove_dir_all(dir);
}

/// A new request of `peer` at `approvals`, begun and shown as the listener does it.
fn begin(approvals: &Approvals, peer: &Peer, admission: Option<&str>, from: Option<IpAddr>, now: u64) -> JoinRequest {
    assert_eq!(approvals.decide(peer, admission, from, None, now), Decision::Open);
    let host = approvals.number(peer, from, now).unwrap();
    let joining = Joining { host: "own", guest: &peer.key, admission };
    assert!(approvals.show(peer, admission, from, &host, &join_code(&joining, &[1; 32], &host), now));
    approvals.pending(now).pop().unwrap()
}

fn at(n: u8) -> Option<IpAddr> {
    Some(IpAddr::from([10, 0, 0, n]))
}

#[test]
fn a_host_lets_in_its_own_user_asks_for_an_editor_each_time_and_remembers_readers() {
    let dir = folder("approvals");
    let project = Path::new("/share/plant");
    let host = Device::generate("ann", "PC-1").unwrap();
    let approvals = Approvals::new(&host.public(), project, Some(&dir));
    // A program of the same user (the same key) needs nobody.
    assert_eq!(approvals.decide(&host.peer(), Some("a1"), None, None, 0), Decision::Admit);
    // A reader waits once, is approved and remembered for the project.
    let bob = peer("bob", "PC-2");
    let request = begin(&approvals, &bob, None, at(2), 0);
    assert_eq!(approvals.decide(&bob, None, at(2), Some(request.id()), 10), Decision::Waiting, "asked again: one request");
    assert_eq!(approvals.pending(10).len(), 1);
    assert_eq!((request.recognition.clone(), request.role), (Recognition::New, Role::Reader));
    assert!(approvals.approve(&request, 20));
    assert!(!approvals.approve(&request, 20), "once");
    assert_eq!(approvals.decide(&bob, None, at(2), None, 30), Decision::Admit);
    // To edit it asks again, and in every run.
    let request = begin(&approvals, &bob, Some("a1"), at(2), 40);
    assert_eq!((request.recognition.clone(), request.role), (Recognition::Known { since: 20 }, Role::Editor), "its key was added to the keys met");
    assert!(approvals.approve(&request, 50));
    assert_eq!(approvals.decide(&bob, Some("a1"), at(2), None, 60), Decision::Admit);
    assert_eq!(approvals.decide(&bob, Some("b2"), at(2), None, 61), Decision::Open, "another run");
    assert_eq!(approvals.decide(&peer("bob", "PC-2"), Some("a1"), at(2), None, 62), Decision::Open, "another key with the admission approved");
    let next = Approvals::new(&host.public(), project, Some(&dir));
    assert_eq!(next.decide(&bob, None, at(2), None, 70), Decision::Admit, "the reader is remembered for the project");
    assert_eq!(next.decide(&bob, Some("a1"), at(2), None, 70), Decision::Open, "an editor is not remembered");
    assert_eq!(Approvals::new(&host.public(), Path::new("/share/other"), Some(&dir)).decide(&bob, None, at(2), None, 70), Decision::Open, "per project");
    next.forget_reader(&bob.key).unwrap();
    assert!(Approvals::new(&host.public(), project, Some(&dir)).remembered_readers().is_empty());
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_denied_computer_and_the_unknown_ones_of_its_address_stay_silent_for_a_minute() {
    let dir = folder("denied");
    let approvals = Approvals::new("own", Path::new("/share/plant"), Some(&dir));
    let colleague = peer("carol", "PC-3");
    KnownPeers::change(&dir, |known| known.accept(&colleague, 1)).unwrap();
    let eve = peer("eve", "PC-6");
    let request = begin(&approvals, &eve, Some("a1"), at(6), 0);
    assert!(approvals.deny(&request, 0));
    assert_eq!(approvals.decide(&eve, Some("a1"), at(6), None, 1_000), Decision::Denied);
    assert_eq!(approvals.decide(&eve, None, at(9), None, 1_000), Decision::Denied, "nor from another address");
    assert_eq!(approvals.decide(&peer("x", "PC-7"), None, at(6), None, 1_000), Decision::Later, "a new key of the address asks nobody, but was not denied itself");
    assert_eq!(approvals.decide(&colleague, None, at(6), None, 1_000), Decision::Open, "a computer met before does");
    assert!(approvals.pending(1_000).is_empty());
    assert_eq!(approvals.decide(&eve, None, at(9), None, DENIED_FOR + 1), Decision::Open, "it may ask again later");
    assert_eq!(approvals.number(&peer("x", "PC-7"), at(6), DENIED_FOR + 1).map(|n| n.len()), Some(32), "and so may the other key");
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn one_request_waits_per_address_few_in_all_and_one_nobody_asks_for_goes() {
    let approvals = Approvals::new("own", Path::new("/share/plant"), None);
    for n in 0..MAX_PENDING as u8 {
        begin(&approvals, &peer("x", &format!("PC-{n}")), None, at(n), 0);
        assert_eq!(approvals.decide(&peer("y", "PC-Y"), None, at(n), None, 1), Decision::Later, "another key of the address waits its turn");
        assert_eq!(approvals.number(&peer("y", "PC-Y"), at(n), 1), None);
    }
    assert_eq!(approvals.decide(&peer("z", "PC-Z"), None, at(200), None, 1), Decision::Later, "no more in all");
    // The dialog goes with the guest that stopped asking, without another one asking.
    assert_eq!(approvals.pending(PENDING_FOR - 1).len(), MAX_PENDING);
    assert!(approvals.pending(PENDING_FOR).is_empty());
}

#[test]
fn requests_begun_and_not_finished_take_the_room_of_shown_ones() {
    let approvals = Approvals::new("own", Path::new("/share/plant"), None);
    let guest = |n: u8| peer("x", &format!("PC-{n}"));
    let begun: Vec<_> = (0..=MAX_PENDING as u8).filter_map(|n| approvals.number(&guest(n), at(n), 0).map(|number| (n, number))).collect();
    assert_eq!(begun.len(), MAX_PENDING);
    assert_eq!(approvals.decide(&guest(9), None, at(9), None, 0), Decision::Later);
    for (n, number) in &begun {
        assert!(approvals.show(&guest(*n), None, at(*n), number, &format!("{n}"), 0));
    }
    assert_eq!(approvals.pending(0).len(), MAX_PENDING, "never more on the screen");
}

#[test]
fn the_numbers_a_host_gives_are_few_in_a_minute_and_an_unfinished_request_gets_no_other() {
    let approvals = Approvals::new("own", Path::new("/share/plant"), None);
    // A program that begins a request, computes its code and goes before it shows its number.
    let mallory = peer("m", "PC-6");
    assert!(approvals.number(&mallory, at(6), 0).is_some());
    assert_eq!(approvals.decide(&peer("m2", "PC-6"), None, at(6), None, 1), Decision::Later, "another key does not help");
    assert_eq!(approvals.number(&mallory, at(6), UNFINISHED_FOR - 1), None);
    assert!(approvals.number(&mallory, at(6), UNFINISHED_FOR).is_some());
    // From many addresses: a few in all, and the next minute again.
    let finished = |n: u8| {
        let guest = peer("m", &format!("PC-{n}"));
        let Some(number) = approvals.number(&guest, at(n), UNFINISHED_FOR) else { return false };
        assert!(approvals.show(&guest, None, at(n), &number, &format!("{n}"), UNFINISHED_FOR));
        approvals.approve(&approvals.pending(UNFINISHED_FOR)[0], UNFINISHED_FOR)
    };
    assert_eq!((10..100).filter(|&n| finished(n)).count(), MAX_NUMBERS - 1);
    assert!(approvals.number(&peer("m", "PC"), at(101), UNFINISHED_FOR + MINUTE).is_some());
}

#[test]
fn the_code_is_the_same_on_both_screens_and_bound_to_the_keys_the_role_and_both_numbers() {
    let (host, guest, between) = (peer("ann", "PC-1").key, peer("bob", "PC-2").key, peer("eve", "PC-6").key);
    let of = |host: &str, guest: &str, admission: Option<&str>, a: u8, b: u8| join_code(&Joining { host, guest, admission }, &[a; 32], &[b; 32]);
    let code = of(&host, &guest, Some("a1"), 1, 2);
    assert_eq!(code, of(&host, &guest, Some("a1"), 1, 2));
    assert!(code.len() == 7 && code.chars().filter(|c| c.is_ascii_digit()).count() == 6, "{code}");
    assert!(same_code(&code, &code.replace(' ', "")) && !same_code("", "") && !same_code(&code, "1"));
    for other in [of(&host, &between, Some("a1"), 1, 2), of(&between, &guest, Some("a1"), 1, 2), of(&host, &guest, None, 1, 2), of(&host, &guest, Some("a2"), 1, 2), of(&host, &guest, Some("a1"), 3, 2), of(&host, &guest, Some("a1"), 1, 3)] {
        assert_ne!(code, other);
    }
    // What the guest sends first binds it to one number, for one host, key, admission.
    let joining = Joining { host: &host, guest: &guest, admission: Some("a1") };
    assert_ne!(joining.commitment(&[1; 32]), joining.commitment(&[2; 32]));
    assert_ne!(joining.commitment(&[1; 32]), Joining { host: &between, ..joining }.commitment(&[1; 32]));
    assert_ne!(joining.commitment(&[1; 32]), Joining { admission: None, ..joining }.commitment(&[1; 32]));
}

#[test]
fn an_answer_is_for_exactly_the_request_that_was_shown() {
    let approvals = Approvals::new("own", Path::new("/share/plant"), None);
    let (bob, eve) = (peer("bob", "PC-2"), peer("eve", "PC-6"));
    let request = begin(&approvals, &bob, None, at(2), 0);
    // Another one with the same code is not shown: it begins again with other numbers.
    let number = approvals.number(&eve, at(6), 0).unwrap();
    assert!(!approvals.show(&eve, None, at(6), &number, &request.code, 0));
    assert_eq!(approvals.pending(0).len(), 1);
    // Nor does an answer reach one that only looks like the one shown.
    let forged = [
        JoinRequest { peer: eve.clone(), ..request.clone() },
        JoinRequest { role: Role::Editor, ..request.clone() },
        JoinRequest { admission: Some("a1".into()), ..request.clone() },
        JoinRequest { number: "00".into(), ..request.clone() },
    ];
    for other in &forged {
        assert!(!approvals.approve(other, 1) && !approvals.deny(other, 1));
    }
    // A request that ended and was begun again is another one: a late click answers nothing.
    let later = PENDING_FOR;
    let again = begin(&approvals, &bob, None, at(2), later);
    assert_ne!((again.id(), &again.code), (request.id(), &request.code));
    assert!(!approvals.approve(&request, later));
    assert!(approvals.approve(&again, later));
}

#[test]
fn an_approved_editor_is_no_remembered_reader_and_goes_with_its_admission() {
    let approvals = Approvals::new("own", Path::new("/share/plant"), None);
    let bob = peer("bob", "PC-2");
    let let_in = |approvals: &Approvals, id: &str, now: u64| {
        let request = begin(approvals, &bob, Some(id), at(2), now);
        assert!(approvals.approve(&request, now));
    };
    let_in(&approvals, "a1", 0);
    assert!(approvals.remembered_readers().is_empty());
    assert_eq!(approvals.decide(&bob, None, at(2), None, 1), Decision::Open, "asked for as a reader too");
    // This program hosts again: the run it let in goes on, its admission not looked for before it shows it.
    let again = Approvals::new("own", Path::new("/share/plant"), None);
    again.take_editors(&approvals);
    again.drop_ended(|_, _| false);
    assert_eq!(again.decide(&bob, Some("a1"), at(2), None, 5), Decision::Admit);
    again.drop_ended(|id, key| (id, key) == ("a1", bob.key.as_str()));
    assert_eq!(again.decide(&bob, Some("a1"), at(2), None, 6), Decision::Admit);
    again.drop_ended(|_, _| false);
    assert_eq!(again.decide(&bob, Some("a1"), at(2), None, 7), Decision::Open, "its admission ended");
    // Bounded: the one that asked longest ago goes.
    let many = Approvals::new("own", Path::new("/share/plant"), None);
    for n in 0..=MAX_EDITORS {
        let now = 1_000 + n as u64;
        many.state().numbers.clear();
        let_in(&many, &format!("{n}"), now);
    }
    assert_eq!(many.state().editors.len(), MAX_EDITORS);
    assert_ne!(many.decide(&bob, Some("0"), at(2), None, 2_000), Decision::Admit);
    assert_eq!(many.decide(&bob, Some("1"), at(2), None, 2_000), Decision::Admit);
}

#[test]
fn an_editor_that_is_silent_for_a_while_or_whose_stay_the_host_ends_asks_again() {
    let approvals = Approvals::new("own", Path::new("/share/plant"), None);
    let bob = peer("bob", "PC-2");
    let request = begin(&approvals, &bob, Some("a1"), at(2), 0);
    assert!(approvals.approve(&request, 0));
    // Each request keeps it, silence ends it.
    let mut now = 0;
    for _ in 0..3 {
        now += EDITOR_FOR - 1;
        assert_eq!(approvals.decide(&bob, Some("a1"), at(2), None, now), Decision::Admit);
    }
    assert!(approvals.editors(now + EDITOR_FOR).is_empty());
    now += EDITOR_FOR;
    let request = begin(&approvals, &bob, Some("a1"), at(2), now);
    assert!(approvals.approve(&request, now));
    // The host ends it: its next request is denied, later it may ask again.
    let editors = approvals.editors(now);
    assert_eq!((editors.len(), &editors[0].peer), (1, &bob));
    assert!(approvals.end_editor(&editors[0], now));
    assert!(approvals.editors(now).is_empty());
    assert_eq!(approvals.decide(&bob, Some("a1"), at(2), None, now + 1), Decision::Denied);
    assert_eq!(approvals.decide(&bob, Some("a1"), at(2), None, now + DENIED_FOR), Decision::Open);
}

#[test]
fn a_device_key_is_random_or_none() {
    let failing = || Err(io::Error::other("no random numbers"));
    assert!(Device::of(failing(), "ann", "PC-1").is_err());
    assert!(Device::of(Ok([0; 32]), "ann", "PC-1").is_err(), "a key everybody knows");
    let dir = folder("zeros");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(DEVICE_FILE), "00".repeat(32)).unwrap();
    let zeros = Device { key: ed25519_dalek::SigningKey::from_bytes(&[0; 32]), user: String::new(), computer: String::new() };
    assert_ne!(Device::load_or_create(&dir, "ann", "PC-1").unwrap().public(), zeros.public(), "nor one from the disk");
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_key_is_written_one_way_and_an_entry_that_is_none_is_not_read() {
    let key = peer("ann", "PC-1").key;
    let spaced = format!(" {} {}", key[..16].to_uppercase(), &key[16..]);
    assert_eq!(device_key(&spaced).as_deref(), Some(key.as_str()));
    for no_key in ["", "123 456", &key[1..], &format!("{key}00"), &"é".repeat(32)] {
        assert_eq!(device_key(no_key), None, "{no_key}");
        assert!(!confirm_host_key(no_key));
    }
    assert!(!host_key_confirmed(&key) && confirm_host_key(&spaced) && host_key_confirmed(&key));
    let dir = folder("bad-keys");
    let good = KnownKey { key: key.clone(), computer: "PC-1".into(), first: 1, last: 1 };
    let bad = |key: String| KnownKey { key, ..good.clone() };
    let known = KnownPeers { users: vec![KnownUser { user: "ann".into(), keys: vec![bad("é".repeat(20)), good.clone(), bad(key.to_uppercase())] }, KnownUser { user: "eve".into(), keys: vec![bad("x".into())] }] };
    KnownPeers::change(&dir, |kept| *kept = known).unwrap();
    assert_eq!(KnownPeers::load(&dir).unwrap().users, [KnownUser { user: "ann".into(), keys: vec![good] }]);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_name_of_the_other_side_is_short_and_holds_nothing_hidden() {
    assert_eq!(clean_name(" Ann\u{202e}\u{200b} \n\t(PC)\u{0} "), "Ann PC");
    assert_eq!(clean_name("Ann (PC-1), \"known\" „since“ «2024» [1f3a]"), "Ann PC-1, known since 2024 1f3a", "nothing that ends the frame of a name");
    assert_eq!(clean_name("O'Brien"), "O'Brien");
    assert_eq!(clean_name("Jürgen Müller 工場"), "Jürgen Müller 工場");
    assert_eq!(clean_name(&"é".repeat(1_000)).chars().count(), MAX_NAME);
    assert_eq!(clean_name("\u{feff}\u{2066}\u{e0041}"), "");
}

#[test]
fn a_key_met_that_claims_another_name_is_not_shown_as_known() {
    let (ann, eve) = (peer("ann", "PC-1"), peer("eve", "EVE-PC"));
    let mut known = KnownPeers::default();
    known.accept(&ann, 100);
    known.accept(&eve, 200);
    let claims = |user: &str, computer: &str| Peer { key: eve.key.clone(), user: user.into(), computer: computer.into() };
    let renamed = Recognition::Renamed { was: "eve (EVE-PC)".into() };
    for (user, computer) in [("ann", "PC-1"), ("bob", "EVE-PC"), ("eve", "PC-1")] {
        assert_eq!(known.recognize(&claims(user, computer)), renamed, "{user} ({computer})");
    }
    assert_eq!(known.recognize(&claims("Eve", "eve-pc")), Recognition::Known { since: 200 }, "the same name");
    assert!(renamed.host_warning().is_some_and(|why| why.contains("eve (EVE-PC)")), "a host is held for it too");
    // Let in under the new name after the warning: it is known by that one from then on, once.
    known.accept(&claims("ann", "PC-1"), 300);
    assert_eq!(known.recognize(&claims("ann", "PC-1")), Recognition::Known { since: 300 });
    assert_eq!(known.recognize(&eve), Recognition::Renamed { was: "ann (PC-1)".into() });
    assert_eq!(known.users.iter().map(|u| u.keys.len()).collect::<Vec<_>>(), [2], "one key, one place");
    // The request a host shows says so.
    let dir = folder("renamed");
    KnownPeers::change(&dir, |known| known.accept(&eve, 200)).unwrap();
    let approvals = Approvals::new("own", Path::new("/share/plant"), Some(&dir));
    assert_eq!(begin(&approvals, &claims("ann", "PC-1"), Some("a1"), at(6), 0).recognition, renamed);
    _ = std::fs::remove_dir_all(dir);
}

/// The files beside `name` in `dir` that were moved aside, with what they hold.
fn aside(dir: &Path, name: &str) -> Vec<Vec<u8>> {
    let beside = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().starts_with(&format!("{name}-"));
    std::fs::read_dir(dir).unwrap().flatten().filter(beside).map(|e| std::fs::read(e.path()).unwrap()).collect()
}

#[test]
fn a_list_of_known_keys_that_cannot_be_read_warns_and_is_never_written_over() {
    let dir = folder("unread");
    let list = dir.join(KNOWN_FILE);
    let (ann, bob) = (peer("ann", "PC-1"), peer("bob", "PC-2"));
    assert_eq!(Recognition::of(&bob, Some(&dir)), Recognition::New, "a missing list is an empty one");
    for damaged in [vec![], vec![0; 64]] {
        _ = std::fs::remove_dir_all(&dir);
        KnownPeers::change(&dir, |known| known.accept(&ann, 1)).unwrap();
        std::fs::write(&list, &damaged).unwrap();
        assert_eq!(Recognition::of(&bob, Some(&dir)), Recognition::Unread);
        assert!(Recognition::Unread.host_warning().is_some(), "a guest waits for its user");
        // The approval starts a new list and keeps the damaged one.
        let approvals = Approvals::new("own", Path::new("/share/plant"), Some(&dir));
        let request = begin(&approvals, &bob, Some("a1"), at(2), 0);
        assert_eq!(request.recognition, Recognition::Unread);
        assert!(approvals.approve(&request, 2));
        assert_eq!(aside(&dir, KNOWN_FILE), [damaged]);
        assert_eq!(Recognition::of(&bob, Some(&dir)), Recognition::Known { since: 2 });
    }
    // One that cannot be read now (here a folder) stays where it is.
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&list).unwrap();
    assert_eq!(Recognition::of(&bob, Some(&dir)), Recognition::Unread);
    assert!(KnownPeers::change(&dir, |known| known.accept(&bob, 3)).is_err());
    assert!(list.is_dir() && aside(&dir, KNOWN_FILE).is_empty());
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_list_of_readers_that_cannot_be_read_is_kept_beside_the_new_one() {
    let dir = folder("unread-readers");
    let approvals = Approvals::new("own", Path::new("/share/plant"), Some(&dir));
    let name = approvals.keep.as_ref().unwrap().1.clone();
    let readers = dir.join(READERS_DIR);
    std::fs::create_dir_all(&readers).unwrap();
    std::fs::write(readers.join(&name), b"[{").unwrap();
    let request = begin(&approvals, &peer("bob", "PC-2"), None, at(2), 0);
    assert!(approvals.approve(&request, 1));
    assert_eq!(aside(&readers, &name), [b"[{".to_vec()]);
    assert_eq!(Approvals::new("own", Path::new("/share/plant"), Some(&dir)).remembered_readers().len(), 1);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_device_key_that_was_not_written_whole_is_kept_beside_a_new_one_that_stays() {
    let dir = folder("half-a-key");
    let file = dir.join(DEVICE_FILE);
    for half in [vec![], vec![0; 64], b"1f3a".to_vec()] {
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, &half).unwrap();
        let made = Device::load_or_create(&dir, "ann", "PC-1").unwrap();
        assert_eq!(Device::load_or_create(&dir, "ann", "PC-1").unwrap().public(), made.public(), "the same key in the next run");
        assert_eq!(aside(&dir, DEVICE_FILE), [half]);
    }
    // One that cannot be read now (here a folder) stays where it is.
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&file).unwrap();
    assert!(Device::load_or_create(&dir, "ann", "PC-1").is_err());
    assert!(file.is_dir() && aside(&dir, DEVICE_FILE).is_empty());
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn programs_that_start_at_once_prove_the_same_key() {
    let dir = folder("at-once");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(DEVICE_FILE), b"half").unwrap();
    let starting: Vec<_> = (0..8).map(|_| (dir.clone(), std::thread::Builder::new())).map(|(dir, thread)| thread.spawn(move || Device::load_or_create(&dir, "ann", "PC-1").unwrap().public()).unwrap()).collect();
    let keys: BTreeSet<String> = starting.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(keys.len(), 1);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_reader_that_cannot_be_forgotten_is_an_error_and_stays_in_the_list() {
    let dir = folder("unforgotten");
    let approvals = Approvals::new("own", Path::new("/share/plant"), Some(&dir));
    let bob = peer("bob", "PC-2");
    let request = begin(&approvals, &bob, None, at(2), 0);
    assert!(approvals.approve(&request, 1));
    // A folder in the place of the file: it can be neither read nor replaced.
    let (keep, file) = approvals.keep.as_ref().unwrap();
    let file = keep.join(READERS_DIR).join(file);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(approvals.forget_reader(&bob.key).is_err());
    assert_eq!(approvals.remembered_readers().len(), 1, "it can be tried again");
    std::fs::remove_dir(&file).unwrap();
    approvals.forget_reader(&bob.key).unwrap();
    assert!(approvals.remembered_readers().is_empty());
    _ = std::fs::remove_dir_all(dir);
}

/// A folder a program before Noise wrote: its keys are the Ed25519 ones, and everybody stays known.
#[test]
fn the_computers_met_by_a_program_before_noise_stay_known_by_the_key_they_prove_now() {
    let dir = folder("converts");
    let project = Path::new("/share/plant");
    let ed25519 = |device: &Device| super::super::wire::hex(device.key.verifying_key().as_bytes());
    let own = Device::generate("ann", "PC-1").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(DEVICE_FILE), wire_hex_of(&own)).unwrap();
    assert_eq!(Device::load_or_create(&dir, "ann", "PC-1").unwrap().public(), own.public(), "the key file stays");
    let (bob, carol) = (Device::generate("bob", "PC-2").unwrap(), Device::generate("carol", "PC-3").unwrap());
    assert_ne!(ed25519(&bob), bob.public());
    let key = |key: String, computer: &str| KnownKey { key, computer: computer.into(), first: 5, last: 6 };
    let old = KnownPeers { users: vec![KnownUser { user: "bob".into(), keys: vec![key(ed25519(&bob), "PC-2"), key("no key".into(), "PC-9")] }, KnownUser { user: "carol".into(), keys: vec![key(ed25519(&carol), "PC-3")] }] };
    let written = serde_json::to_vec(&old).unwrap();
    std::fs::write(dir.join("share-known.json"), &written).unwrap();
    let file = Approvals::new("own", project, Some(&dir)).keep.unwrap().1;
    std::fs::create_dir_all(dir.join("share-readers")).unwrap();
    std::fs::write(dir.join("share-readers").join(file), serde_json::to_vec(&[Peer { key: ed25519(&bob), ..bob.peer() }]).unwrap()).unwrap();
    // Known without a question, a reader still let in, and a key that is not theirs is warned of.
    assert_eq!(KnownPeers::load(&dir).unwrap().recognize(&bob.peer()), Recognition::Known { since: 5 });
    assert_eq!(KnownPeers::load(&dir).unwrap().users[0].keys.len(), 1, "what is no key is left out");
    assert!(matches!(KnownPeers::load(&dir).unwrap().recognize(&peer("bob", "PC-2")), Recognition::DoubleCheck { .. }));
    let approvals = Approvals::new("own", project, Some(&dir));
    assert_eq!(approvals.decide(&bob.peer(), None, at(2), None, 0), Decision::Admit);
    assert_eq!(approvals.decide(&peer("bob", "PC-2"), None, at(3), None, 0), Decision::Open);
    // Converted once, and the list of the program before moved aside: who is removed stays removed, also
    // when the new list is lost.
    let aside = |of: &Path, name: &str| std::fs::read_dir(of).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{name}-"))).count();
    let readers = approvals.keep.as_ref().unwrap().1.clone();
    assert!(!dir.join("share-known.json").exists() && !dir.join("share-readers").join(&readers).exists());
    assert_eq!((aside(&dir, "share-known.json"), aside(&dir.join("share-readers"), &readers)), (1, 1));
    KnownPeers::change(&dir, |known| known.remove_user("bob")).unwrap();
    approvals.forget_reader(&bob.public()).unwrap();
    assert_eq!(KnownPeers::load(&dir).unwrap().users.len(), 1);
    assert!(Approvals::new("own", project, Some(&dir)).remembered_readers().is_empty());
    std::fs::remove_file(dir.join(KNOWN_FILE)).unwrap();
    std::fs::remove_file(dir.join(READERS_DIR).join(&readers)).unwrap();
    assert!(KnownPeers::load(&dir).unwrap().users.is_empty());
    assert!(Approvals::new("own", project, Some(&dir)).remembered_readers().is_empty());
    // An empty list is converted too.
    std::fs::write(dir.join("share-known.json"), br#"{"users":[]}"#).unwrap();
    assert!(KnownPeers::load(&dir).unwrap().users.is_empty());
    assert!(dir.join(KNOWN_FILE).exists() && !dir.join("share-known.json").exists());
    // One left beside the new list (the program ended before it was moved) is not read, and moved aside
    // then: it brings nobody back when the new list is lost later.
    let bobs = serde_json::to_vec(&[Peer { key: ed25519(&bob), ..bob.peer() }]).unwrap();
    Approvals::new("own", project, Some(&dir)).forget_reader("").unwrap();
    std::fs::write(dir.join("share-known.json"), &written).unwrap();
    std::fs::write(dir.join("share-readers").join(&readers), &bobs).unwrap();
    for _ in 0..2 {
        assert!(KnownPeers::load(&dir).unwrap().users.is_empty());
        assert!(Approvals::new("own", project, Some(&dir)).remembered_readers().is_empty());
        assert!(!dir.join("share-known.json").exists() && !dir.join("share-readers").join(&readers).exists());
        _ = std::fs::remove_file(dir.join(KNOWN_FILE));
        _ = std::fs::remove_file(dir.join(READERS_DIR).join(&readers));
    }
    std::fs::write(dir.join(KNOWN_FILE), br#"{"users":[]}"#).unwrap();
    // One that cannot be read now (a folder in its place) is no empty one: nothing is written over it or
    // instead of it, and it is converted once it can be read.
    std::fs::remove_file(dir.join(KNOWN_FILE)).unwrap();
    for (old, new) in [("share-known.json".into(), KNOWN_FILE.into()), (format!("share-readers/{readers}"), format!("{READERS_DIR}/{readers}"))] {
        let (old, new): (PathBuf, PathBuf) = (dir.join::<String>(old), dir.join::<String>(new));
        std::fs::create_dir(&old).unwrap();
        let approvals = Approvals::new("own", project, Some(&dir));
        let dan = peer("dan", "PC-4");
        let request = begin(&approvals, &dan, None, at(4), 0);
        assert!(approvals.approve(&request, 1));
        assert!(!new.exists() && old.is_dir(), "{}", old.display());
        std::fs::remove_dir(&old).unwrap();
        _ = std::fs::remove_file(dir.join(READERS_DIR).join(&readers));
    }
    assert!(KnownPeers::load(&dir).unwrap().users.iter().all(|u| u.user != "bob"));
    std::fs::write(dir.join("share-readers").join(&readers), bobs).unwrap();
    change_readers(&dir, &readers, |kept| kept.push(carol.peer())).unwrap();
    assert_eq!(Approvals::new("own", project, Some(&dir)).remembered_readers().len(), 2, "the old one is added to, not replaced");
    _ = std::fs::remove_dir_all(dir);
}
