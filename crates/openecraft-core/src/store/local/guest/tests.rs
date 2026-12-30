use super::*;
use crate::engine::{ClientId, Origin};
use crate::store::layout;
use crate::store::local::{Host, Join, LeftOutStep, Request};
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

fn project_folder(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-guest-{tag}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &crate::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    (dir, manifest)
}

fn txn(command: &str) -> Txn {
    Txn::new(ClientId(3), Origin::Editor, command, 7, Vec::new())
}

/// The events of `guest` until `done` holds of them, at most 20 s.
fn events_until(guest: &Guest, done: impl Fn(&[Event]) -> bool) -> Vec<Event> {
    let start = Instant::now();
    let mut seen = Vec::new();
    while !done(&seen) {
        assert!(start.elapsed() < Duration::from_secs(20), "waited in vain, saw {seen:?}");
        seen.extend(guest.events());
        std::thread::sleep(Duration::from_millis(5));
    }
    seen
}

#[test]
fn a_guest_reads_the_files_sends_its_transactions_and_follows_those_the_host_publishes() {
    let (dir, manifest) = project_folder("follow");
    let folder = manifest.parent().unwrap().to_path_buf();
    let host = Host::start(crate::fsys::native(), &folder, 3, "a1b2", 10, "editor", Arc::new(|| {})).unwrap().unwrap();
    let Ok(Join::Joined(client)) = Client::join(&crate::fsys::Native, &folder) else { panic!("joins the host") };
    let woken = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&woken);
    let guest = Guest::start(client, &manifest, vec![(1, txn("resent"))], Arc::new(move || _ = counted.fetch_add(1, Ordering::SeqCst))).unwrap();
    // The host answers on its thread: the resent transaction, a fold, then refuses "stale" ones.
    let stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::clone(&stop);
    let answering = std::thread::spawn(move || {
        let (mut applied, mut own) = (10, false);
        while !ended.load(Ordering::SeqCst) {
            for incoming in host.poll() {
                let answer = match &incoming.request {
                    Request::Fold => {
                        let folded = Answer::Folded { seq: applied };
                        // A change of the host after the fold: the guest follows it.
                        if !std::mem::replace(&mut own, true) {
                            applied += 1;
                            host.publish(applied, &txn("own"));
                        }
                        folded
                    }
                    Request::Apply(t) if t.command == "stale" => Answer::Refused("changed meanwhile".into()),
                    Request::Apply(t) => {
                        applied += 1;
                        host.publish(applied, t);
                        Answer::Applied { seq: applied }
                    }
                    _ => unreachable!("answered by the listener"),
                };
                incoming.answer(answer);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        host
    });
    let seen = events_until(&guest, |e| e.iter().any(|e| matches!(e, Event::Reload { .. })) && e.iter().any(|e| matches!(e, Event::Txn { txn, .. } if txn.command == "own")) && e.iter().any(|e| matches!(e, Event::Applied { .. })));
    assert!(seen.iter().any(|e| matches!(e, Event::Applied { id: 1, seq } if *seq > 10)), "the resent transaction first: {seen:?}");
    assert!(seen.iter().any(|e| matches!(e, Event::Reload { seq, project } if *seq >= 10 && !project.pages.is_empty())), "{seen:?}");
    assert!(seen.iter().any(|e| matches!(e, Event::Txn { txn, .. } if txn.command == "own")), "the guest follows what the host journaled after the files it read: {seen:?}");
    // A refused transaction drops those sent after it, and the files are read again.
    guest.send(2, txn("stale"));
    guest.send(3, txn("after it"));
    let seen = events_until(&guest, |e| e.iter().any(|e| matches!(e, Event::Reload { .. })));
    let refused: Vec<&Vec<u64>> = seen.iter().filter_map(|e| if let Event::Refused { ids, why } = e { assert!(why.contains("changed meanwhile")); Some(ids) } else { None }).collect();
    assert!(refused == [&vec![2, 3]] || refused == [&vec![2]], "{seen:?}");
    assert!(woken.load(Ordering::SeqCst) > 0, "the program is woken for the events");
    // The host goes: the guest hears it.
    stop.store(true, Ordering::SeqCst);
    drop(answering.join().unwrap());
    let seen = events_until(&guest, |e| e.iter().any(|e| matches!(e, Event::Gone(_))));
    assert!(!seen.is_empty());
    drop(guest);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_transaction_the_host_applied_before_drops_none_of_those_behind_it_and_the_files_are_read_again() {
    let (dir, manifest) = project_folder("again");
    let folder = manifest.parent().unwrap().to_path_buf();
    let host = Host::start(crate::fsys::native(), &folder, 3, "a1b2", 10, "editor", Arc::new(|| {})).unwrap().unwrap();
    let Ok(Join::Joined(client)) = Client::join(&crate::fsys::Native, &folder) else { panic!("joins the host") };
    let guest = Guest::start(client, &manifest, vec![(1, txn("before")), (2, txn("behind it"))], Arc::new(|| {})).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::clone(&stop);
    let answering = std::thread::spawn(move || {
        let mut asked = Vec::new();
        while !ended.load(Ordering::SeqCst) {
            for incoming in host.poll() {
                let (name, answer) = match &incoming.request {
                    Request::Fold => ("fold".to_string(), Answer::Folded { seq: 11 }),
                    Request::Apply(t) if t.command == "before" => (t.command.clone(), Answer::AppliedBefore { seq: 9 }),
                    Request::Apply(t) => (t.command.clone(), Answer::Applied { seq: 11 }),
                    _ => unreachable!("answered by the listener"),
                };
                asked.push(name);
                incoming.answer(answer);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        asked
    });
    // The follower reads the files when it starts, the sender once more after what was sent again.
    let reloads = |e: &[Event]| e.iter().filter(|e| matches!(e, Event::Reload { .. })).count();
    let seen = events_until(&guest, |e| reloads(e) == 2);
    let applied: Vec<(u64, u64)> = seen.iter().filter_map(|e| if let Event::Applied { id, seq } = e { Some((*id, *seq)) } else { None }).collect();
    assert_eq!(applied, [(1, 9), (2, 11)], "{seen:?}");
    assert!(!seen.iter().any(|e| matches!(e, Event::Refused { .. })), "{seen:?}");
    stop.store(true, Ordering::SeqCst);
    let asked = answering.join().unwrap();
    assert_eq!(asked.iter().filter(|name| *name != "fold").collect::<Vec<_>>(), ["before", "behind it"]);
    assert_eq!(asked.last().map(String::as_str), Some("fold"), "read after both");
    drop(guest);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_change_of_whole_fields_or_a_guest_too_far_behind_reads_the_files() {
    let (dir, manifest) = project_folder("gap");
    let folder = manifest.parent().unwrap().to_path_buf();
    let host = Host::start(crate::fsys::native(), &folder, 3, "a1b2", 4, "editor", Arc::new(|| {})).unwrap().unwrap();
    let Ok(Join::Joined(client)) = Client::join(&crate::fsys::Native, &folder) else { panic!("joins the host") };
    // Another epoch, or a number before what the host keeps: the files.
    assert!(matches!(client.since(4, 0), Ok(Answer::Gap { epoch: 1, floor: 4, .. })));
    assert!(matches!(client.since(3, 1), Ok(Answer::Gap { epoch: 1, floor: 4, .. })));
    host.publish(5, &txn("typed"));
    assert!(matches!(client.since(4, 1), Ok(Answer::Since { epoch: 1, txns }) if txns.len() == 1 && txns[0].0 == 5));
    assert!(host.has_guests());
    // Nothing new: answered after a moment, empty.
    assert!(matches!(client.since(5, 1), Ok(Answer::Since { txns, .. }) if txns.is_empty()));
    let whole = Txn::new(ClientId(3), Origin::Editor, "rebase", 7, vec![crate::engine::Op::ReplaceProject]);
    host.publish(6, &whole);
    assert!(matches!(client.since(5, 1), Ok(Answer::Gap { epoch: 2, floor: 6, .. })), "a change without its values in the journal");
    drop(host);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_guest_whose_host_on_a_share_went_without_a_word_hears_it_soon_and_closes_at_once() {
    use crate::store::lease::SessionFile;
    use crate::store::local::Client;
    use crate::store::share::wire;
    let (dir, manifest) = project_folder("silent");
    // A host that proves the key and then says nothing more: its computer went to sleep, and
    // over a network no reset comes.
    let secret = wire::Secret::random().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let key = secret.clone();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.extend(wire::accept(stream, &key, &crate::store::share::peer::device().unwrap()).ok());
        }
    });
    let file = SessionFile { key: secret.to_text(), address: format!("127.0.0.1:{port}"), device: crate::store::share::peer::device().unwrap().public(), ..SessionFile::default() };
    let client = Client::on_share_at(&file, "", None).unwrap();
    let start = Instant::now();
    let guest = Guest::start(client, &manifest, vec![(1, txn("sent before the sleep"))], Arc::new(|| {})).unwrap();
    events_until(&guest, |seen| seen.iter().any(|e| matches!(e, Event::Gone(_))));
    assert!(start.elapsed() < Duration::from_secs(15), "the follower waited {:?}", start.elapsed());
    // The sender still waits for the answer to its transaction: the window that closes does not.
    let (closed, done) = mpsc::channel();
    std::thread::spawn(move || {
        drop(guest);
        _ = closed.send(());
    });
    assert!(done.recv_timeout(Duration::from_secs(10)).is_ok(), "the close waited for the host");
    _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_guest_that_cannot_write_to_the_folder_reads_the_files_follows_the_host_and_is_told_once_its_changes_are_not_taken() {
    use crate::store::{lease, share};
    let (dir, manifest) = project_folder("reader");
    let folder = manifest.parent().unwrap().to_path_buf();
    let me = share::Me { client: 3, session: "a1b2", seq: 0, app: "editor" };
    let Ok(share::Opened::Host(host)) = share::open(crate::fsys::native(), &folder, &me, &share::Options::loopback(), Arc::new(crate::uuid::now_ms), Arc::new(|| {})) else { panic!("hosts") };
    let stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::clone(&stop);
    let answering = std::thread::spawn(move || {
        let mut published = false;
        while !ended.load(Ordering::SeqCst) {
            for incoming in host.poll() {
                let answer = match &incoming.request {
                    Request::Fold => Answer::Folded { seq: 0 },
                    Request::Apply(_) => Answer::Applied { seq: 1 },
                    _ => unreachable!("answered by the listener"),
                };
                incoming.answer(answer);
                if !std::mem::replace(&mut published, true) {
                    host.publish(1, &txn("of the host"));
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        host
    });
    // Who may only read the share joins without an admission.
    let file = lease::current(&crate::fsys::Native, &folder).unwrap().unwrap().1.unwrap();
    let client = Client::on_share_at(&file, "", None).unwrap();
    let guest = Guest::start(client, &manifest, Vec::new(), Arc::new(|| {})).unwrap();
    let seen = events_until(&guest, |e| e.iter().any(|e| matches!(e, Event::Reload { .. })) && e.iter().any(|e| matches!(e, Event::Txn { .. })));
    assert!(seen.iter().any(|e| matches!(e, Event::Txn { seq: 1, txn } if txn.command == "of the host")), "{seen:?}");
    // Its change is not taken: it hears so and reads the files again, instead of waiting for ever.
    guest.send(1, txn("rename_page"));
    guest.send(2, txn("delete_page"));
    let seen = events_until(&guest, |e| e.iter().any(|e| matches!(e, Event::Reload { .. })));
    assert!(seen.iter().any(|e| matches!(e, Event::NotAdmitted { ids, .. } if ids.first() == Some(&1))), "{seen:?}");
    assert!(!seen.iter().any(|e| matches!(e, Event::Refused { .. } | Event::Gone(_))), "{seen:?}");
    stop.store(true, Ordering::SeqCst);
    drop(answering.join().unwrap());
    drop(guest);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_guest_whose_hosts_address_answers_with_another_key_hears_that_the_host_is_gone() {
    use crate::store::{lease, share};
    let (dir, manifest) = project_folder("other-key");
    let folder = manifest.parent().unwrap().to_path_buf();
    let me = share::Me { client: 3, session: "a1b2", seq: 0, app: "editor" };
    let Ok(share::Opened::Host(host)) = share::open(crate::fsys::native(), &folder, &me, &share::Options::loopback(), Arc::new(crate::uuid::now_ms), Arc::new(|| {})) else { panic!("hosts") };
    // The session file the guest read names a key the program at its address does not hold
    // (a new host at the port of the one before): no try ever gets through.
    let file = lease::current(&crate::fsys::Native, &folder).unwrap().unwrap().1.unwrap();
    let stale = lease::SessionFile { key: share::wire::Secret::random().unwrap().to_text(), ..file };
    let client = Client::on_share_at(&stale, "", None).unwrap();
    let guest = Guest::start(client, &manifest, Vec::new(), Arc::new(|| {})).unwrap();
    guest.send(1, txn("rename_page"));
    let seen = events_until(&guest, |e| e.iter().filter(|e| matches!(e, Event::Gone(_))).count() >= 2);
    assert!(!seen.iter().any(|e| matches!(e, Event::Refused { .. } | Event::NotAdmitted { .. })), "the transaction is kept for the host it rejoins: {seen:?}");
    drop(guest);
    drop(host);
    _ = std::fs::remove_dir_all(dir);
}

/// A program that holds the key of the session file (who may read the share does) takes the place of
/// the host at its address: a guest that followed the host takes nothing of it.
#[test]
fn nothing_of_a_program_that_takes_the_hosts_place_reaches_the_project_of_a_guest() {
    use crate::store::{lease, share};
    let (dir, manifest) = project_folder("swapped");
    let folder = manifest.parent().unwrap().to_path_buf();
    let me = share::Me { client: 3, session: "a1b2", seq: 0, app: "editor" };
    let Ok(share::Opened::Host(host)) = share::open(crate::fsys::native(), &folder, &me, &share::Options::loopback(), Arc::new(crate::uuid::now_ms), Arc::new(|| {})) else { panic!("hosts") };
    let file = lease::current(&crate::fsys::Native, &folder).unwrap().unwrap().1.unwrap();
    // The session file names the address of the host; another device answers there with the key.
    let host_is = share::peer::Device::generate("ann", "PC-1").unwrap().public();
    let client = Client::on_share_at(&lease::SessionFile { device: host_is, ..file }, "", None).unwrap();
    host.publish(1, &txn("of the impostor"));
    assert!(matches!(client.since(0, 1), Err(Failed::OtherKey(_))));
    let guest = Guest::start(client, &manifest, Vec::new(), Arc::new(|| {})).unwrap();
    guest.send(1, txn("rename_page"));
    let seen = events_until(&guest, |e| e.iter().filter(|e| matches!(e, Event::Gone(_))).count() >= 2);
    assert!(!seen.iter().any(|e| matches!(e, Event::Txn { .. } | Event::Applied { .. } | Event::Reload { .. })), "{seen:?}");
    assert!(host.poll().is_empty(), "and it gets nothing of the guest");
    drop(guest);
    drop(host);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_guest_at_the_address_of_a_denied_one_keeps_its_changes_until_it_is_let_in() {
    use crate::store::share::{self, peer::Device};
    let (dir, manifest) = project_folder("denied-place");
    let folder = manifest.parent().unwrap().to_path_buf();
    let me = share::Me { client: 3, session: "a1b2", seq: 0, app: "editor" };
    let Ok(share::Opened::Host(host)) = share::open(crate::fsys::native(), &folder, &me, &share::Options::loopback(), Arc::new(crate::uuid::now_ms), Arc::new(|| {})) else { panic!("hosts") };
    let approvals = Arc::clone(host.approvals());
    let file = crate::store::lease::current(&crate::fsys::Native, &folder).unwrap().unwrap().1.unwrap();
    let join = |user: &str| {
        let mut client = Client::on_share_to_read(&folder, &file).unwrap().with_device(Arc::new(Device::generate(user, "PC-2").unwrap()));
        client.admit(&crate::fsys::Native);
        client
    };
    let stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::clone(&stop);
    let answering = std::thread::spawn(move || {
        while !ended.load(Ordering::SeqCst) {
            for incoming in host.poll() {
                let answer = if matches!(incoming.request, Request::Fold) { Answer::Folded { seq: 0 } } else { Answer::Applied { seq: 1 } };
                incoming.answer(answer);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        host
    });
    let now = crate::uuid::now_ms;
    let bob = join("bob");
    assert!(matches!(bob.fold(), Err(Failed::Waiting(..))));
    // Denied so long ago that three seconds of the minute are left.
    let denied = Instant::now();
    assert!(approvals.deny(&approvals.pending(now())[0], now() - 57_000));
    assert!(matches!(bob.fold(), Err(Failed::Denied(_))));
    let guest = Guest::start(join("carol"), &manifest, vec![(1, txn("edit"))], Arc::new(|| {})).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(approvals.pending(now()).is_empty() || denied.elapsed() > Duration::from_millis(2900), "not shown while the address is kept out");
    let start = Instant::now();
    while !approvals.pending(now()).iter().any(|request| approvals.approve(request, now())) {
        assert!(start.elapsed() < Duration::from_secs(20), "shown after it");
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = events_until(&guest, |seen| seen.iter().any(|e| matches!(e, Event::Applied { id: 1, .. } | Event::NotAdmitted { .. })));
    assert!(!seen.iter().any(|e| matches!(e, Event::NotAdmitted { .. } | Event::Denied(_))), "{seen:?}");
    drop(guest);
    stop.store(true, Ordering::SeqCst);
    drop(answering.join().unwrap());
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_guest_that_changed_nothing_yet_is_told_once_that_it_waits_and_that_it_was_denied() {
    use crate::store::local::LOCAL_GUESTS;
    use crate::store::share::peer::Device;
    let (dir, manifest) = project_folder("waits-to-follow");
    let folder = manifest.parent().unwrap().to_path_buf();
    let host = Host::start(crate::fsys::native(), &folder, 3, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().unwrap();
    let Ok(Join::Joined(client)) = Client::join_to_read(&crate::fsys::Native, &folder) else { panic!("joins the host") };
    let mut client = client.with_device(Arc::new(Device::generate("bob", "PC-2").unwrap()));
    client.admit(&crate::fsys::Native);
    assert!(folder.join(".session").join(LOCAL_GUESTS).is_dir(), "opened to edit");
    let woken = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&woken);
    let guest = Guest::start(client, &manifest, Vec::new(), Arc::new(move || _ = counted.fetch_add(1, Ordering::SeqCst))).unwrap();
    let mut seen = events_until(&guest, |seen| seen.iter().any(|e| matches!(e, Event::Waiting { .. })));
    let now = crate::uuid::now_ms;
    let request = host.approvals().pending(now()).pop().expect("the host's user is asked");
    assert!(matches!(&seen[..], [Event::Waiting { code, host: Some(_), .. }] if *code == request.code), "the code both screens show: {seen:?}");
    assert!(woken.load(Ordering::SeqCst) > 0, "the window is woken for it");
    // Its first change waits with it; nothing is told twice.
    guest.send(1, txn("rename_page"));
    assert!(host.approvals().deny(&request, now()));
    seen.extend(events_until(&guest, |seen| seen.iter().any(|e| matches!(e, Event::Denied(_)))));
    assert_eq!(seen.iter().filter(|e| matches!(e, Event::Waiting { .. })).count(), 1, "{seen:?}");
    assert_eq!(seen.iter().filter(|e| matches!(e, Event::Denied(_))).count(), 1, "{seen:?}");
    drop(guest);
    drop(host);
    _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_older_program_reads_the_answer_that_names_steps_left_out_and_the_other_way_round() {
    /// The answer as the versions before know it.
    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Before {
        Gap { epoch: u64, floor: u64 },
    }
    let step = LeftOutStep { sent: "a-1".into(), reason: "Released".into() };
    let new = serde_json::to_string(&Answer::Gap { epoch: 2, floor: 5, left_out: vec![step] }).unwrap();
    assert_eq!(serde_json::from_str::<Before>(&new).unwrap(), Before::Gap { epoch: 2, floor: 5 });
    let old = serde_json::to_string(&Before::Gap { epoch: 2, floor: 5 }).unwrap();
    assert_eq!(serde_json::from_str::<Answer>(&old).unwrap(), Answer::Gap { epoch: 2, floor: 5, left_out: Vec::new() });
    assert_eq!(serde_json::to_string(&Answer::Gap { epoch: 2, floor: 5, left_out: Vec::new() }).unwrap(), old, "nothing new without such a step");
}

/// Nothing was sent, so nothing was refused: the program that ends the guest has the transactions still to send.
#[test]
fn a_guest_that_ends_while_it_waits_to_be_let_in_hears_of_no_refusal() {
    use crate::store::share::peer::Device;
    let (dir, manifest) = project_folder("ends-waiting");
    let folder = manifest.parent().unwrap().to_path_buf();
    let host = Host::start(crate::fsys::native(), &folder, 3, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().unwrap();
    let Ok(Join::Joined(client)) = Client::join_to_read(&crate::fsys::Native, &folder) else { panic!("joins the host") };
    let mut client = client.with_device(Arc::new(Device::generate("bob", "PC-2").unwrap()));
    client.admit(&crate::fsys::Native);
    let mut guest = Guest::start(client, &manifest, vec![(1, txn("a")), (2, txn("b"))], Arc::new(|| {})).unwrap();
    guest.set_other_program();
    let mut seen = events_until(&guest, |seen| seen.iter().any(|e| matches!(e, Event::Waiting { .. })));
    guest.end();
    seen.extend(guest.events());
    assert!(matches!(seen[..], [Event::Waiting { .. }]), "{seen:?}");
    drop(host);
    _ = std::fs::remove_dir_all(dir);
}
