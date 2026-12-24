use super::*;
use crate::fsys::MemoryFs;

fn plant(fs: &Fs) -> PathBuf {
    let dir = PathBuf::from("/share/plant");
    fs.create_dir_all(&dir).unwrap();
    dir
}

fn me(computer: &str) -> SessionFile {
    SessionFile { computer: computer.into(), user: "ann".into(), client: 3, session: "a1b2".into(), address: "10.0.0.7:8091".into(), ..SessionFile::default() }
}

const MINUTE: u64 = 60_000;

#[test]
fn the_first_program_hosts_and_another_takes_over_only_after_the_lease() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let times = Times::default();
    let Claim::Host(mut first) = claim(fs.clone(), &dir, me("pc-1"), 0, times).unwrap() else { panic!("hosts") };
    assert_eq!((first.file().n, first.file().heartbeat), (1, 0));
    assert!(fs.is_dir(&fence(&dir, 1)));
    // Within the lease: another program joins.
    assert!(matches!(claim(fs.clone(), &dir, me("pc-2"), MINUTE, times).unwrap(), Claim::Held(f) if f.computer == "pc-1"));
    first.renew(MINUTE, 7).unwrap();
    assert!(matches!(claim(fs.clone(), &dir, me("pc-2"), 2 * MINUTE + 1, times).unwrap(), Claim::Held(_)), "renewed: the lease runs from then");
    assert!(!first.due(MINUTE + 14_000) && first.due(MINUTE + 15_000));
    // The heartbeat stops (the computer sleeps): taken over after the lease, with the next number.
    let Claim::Host(second) = claim(fs.clone(), &dir, me("pc-2"), 3 * MINUTE + 1, times).unwrap() else { panic!("takes over") };
    assert_eq!(second.file().n, 2);
    assert_eq!(current(&*fs, &dir).unwrap().and_then(|(_, f)| f).map(|f| f.computer), Some("pc-2".into()));
    // The old host wakes: it has lost the lease and writes nothing more.
    assert_eq!(first.may_write(3 * MINUTE + 2), Err(LeaseError::Stale));
    assert_eq!(first.check(), Err(LeaseError::Lost { by: 2 }));
    assert_eq!(first.renew(3 * MINUTE + 2, 8), Err(LeaseError::Lost { by: 2 }));
    assert!(!fs.is_dir(&fence(&dir, 1)) && fs.is_dir(&dir.join(SAVE_DIR).join(STALE_DIR).join("1")), "its fence is moved away: its renames find no source");
    assert_eq!(second.may_write(3 * MINUTE + 2), Ok(()));
    second.clean();
    assert_eq!(numbers(&*fs, &dir).unwrap(), [2]);
    assert!(!fs.exists(&dir.join(SAVE_DIR).join(STALE_DIR)));
}

#[test]
fn of_two_programs_that_take_over_at_once_one_wins() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    // Both saw no host and take number 1.
    let Claim::Host(first) = take(fs.clone(), &dir, 1, me("pc-1"), Vec::new(), 0, Times::default()).unwrap() else { panic!("wins") };
    assert!(matches!(take(fs.clone(), &dir, 1, me("pc-2"), Vec::new(), 0, Times::default()).unwrap(), Claim::Lost));
    assert_eq!(first.check(), Ok(()));
}

#[test]
fn a_program_that_stalls_before_its_fence_does_not_host_beside_the_one_that_took_over() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    // Program 2 stalls after its session file: program 3 takes over after the lease and finds no fence of it.
    fs.create_dir_all(&dir.join(SESSION_DIR)).unwrap();
    let Claim::Host(third) = take(fs.clone(), &dir, 3, me("pc-3"), Vec::new(), 3 * MINUTE, Times::default()).unwrap() else { panic!("hosts") };
    // A step of a host before that is left half done: only program 3 may finish it.
    let journal = dir.join(crate::store::fold::STAGED);
    fs.create_dir_all(journal.parent().unwrap()).unwrap();
    fs.write(&journal, b"left").unwrap();
    // Program 2 wakes.
    assert!(matches!(take(fs.clone(), &dir, 2, me("pc-2"), Vec::new(), 0, Times::default()).unwrap(), Claim::Lost));
    assert!(!fs.exists(&fence(&dir, 2)) && fs.is_dir(&fence(&dir, 3)));
    assert_eq!(fs.read(&journal).unwrap(), b"left");
    assert_eq!(third.check(), Ok(()));
}

#[test]
fn a_host_that_closes_hands_over_at_once_and_its_number_is_never_given_again() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let Claim::Host(first) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    first.release(12).unwrap();
    let Claim::Host(second) = claim(fs.clone(), &dir, me("pc-2"), 1, Times::default()).unwrap() else { panic!("takes over at once") };
    assert_eq!(second.file().n, 2);
    // A session file being written cannot be read: it counts as a fresh heartbeat.
    fs.write(&dir.join(SESSION_DIR).join("3.json"), b"{").unwrap();
    assert!(matches!(claim(fs.clone(), &dir, me("pc-3"), 1, Times::default()).unwrap(), Claim::Held(f) if f.n == 3));
    // The files of the computer's own programs are no sessions.
    fs.write(&dir.join(SESSION_DIR).join(crate::store::local::LOCAL_FILE), b"{}").unwrap();
    assert_eq!(numbers(&*fs, &dir).unwrap(), [1, 2, 3]);
}

#[test]
fn a_session_file_left_unreadable_by_a_lost_power_is_taken_over_after_the_lease() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    // Made, but the power went before its bytes were written.
    fs.create_dir_all(&dir.join(SESSION_DIR)).unwrap();
    fs.write(&dir.join(SESSION_DIR).join("2.json"), b"").unwrap();
    assert!(matches!(claim(fs.clone(), &dir, me("pc-1"), MINUTE, Times::default()).unwrap(), Claim::Held(f) if f.n == 2), "within the lease: maybe being written");
    let Claim::Host(lease) = claim(fs.clone(), &dir, me("pc-1"), 10 * MINUTE, Times::default()).unwrap() else { panic!("takes over after the lease") };
    assert_eq!(lease.file().n, 3, "the unreadable number stays taken");
    assert_eq!(lease.check(), Ok(()));
}

#[test]
fn a_held_lease_renews_when_due_and_gives_its_number_to_a_save_while_fresh() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let Claim::Host(lease) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    let clock = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let time = clock.clone();
    let held = Held::with_clock(lease, move || time.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(held.may_save(), Ok(1));
    assert!(!held.renew_if_due(3).unwrap(), "not due yet");
    clock.store(MINUTE, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(held.may_save(), Err(LeaseError::Stale), "half the lease since the last renewal");
    assert!(held.renew_if_due(3).unwrap());
    assert_eq!(current(&*fs, &dir).unwrap().and_then(|(_, f)| f).map(|f| (f.heartbeat, f.folded)), Some((MINUTE, 3)));
    assert_eq!(held.clone().may_save(), Ok(1), "a clone shares the lease");
    // Taken over: the renewal and the save are refused.
    let Claim::Host(_) = claim(fs.clone(), &dir, me("pc-2"), 4 * MINUTE, Times::default()).unwrap() else { panic!("takes over") };
    clock.store(MINUTE + 20_000, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(held.may_save(), Err(LeaseError::Lost { by: 2 }));
    assert_eq!(held.renew_if_due(4), Err(LeaseError::Lost { by: 2 }));
}

#[test]
fn a_held_lease_takes_the_time_of_the_share_not_that_of_the_computer() {
    // The clock of the memory file system starts in 1970, far from that of this computer.
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let Claim::Host(lease) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    let held = Held::new(lease);
    assert_eq!(held.may_save(), Ok(1));
    assert!(!fs.exists(&dir.join(SAVE_DIR).join(crate::storage::stamps::CLOCK)), "the file the time was taken with is gone");
}

/// A file system on which the first renames of a folder fail as held by another
/// program (a file of a host still open in its fence on Windows or SMB).
#[derive(Debug)]
struct Busy {
    fs: Fs,
    refusals: Mutex<u32>,
    /// Reads of session files that fail as the share does for a moment.
    unreadable: Mutex<u32>,
    /// Nothing can be removed.
    fixed: bool,
}

impl FileSystem for Busy {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mut unreadable = self.unreadable.lock().unwrap();
        if *unreadable > 0 && path.parent().is_some_and(|dir| dir.ends_with(SESSION_DIR)) {
            *unreadable -= 1;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the share does not answer"));
        }
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut refusals = self.refusals.lock().unwrap();
        if self.fs.is_dir(from) && *refusals > 0 {
            *refusals -= 1;
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        if self.fixed { Err(io::ErrorKind::PermissionDenied.into()) } else { self.fs.remove_file(path) }
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        if self.fixed { Err(io::ErrorKind::PermissionDenied.into()) } else { self.fs.remove_dir(path) }
    }
    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.fs.link_target(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<crate::fsys::Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<crate::fsys::Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
}

#[test]
fn a_fence_held_open_for_a_moment_is_moved_aside_when_it_is_free_again() {
    let memory = MemoryFs::shared();
    let busy = Arc::new(Busy { fs: memory.clone(), refusals: Mutex::new(0), unreadable: Mutex::new(0), fixed: false });
    let fs: Fs = busy.clone();
    let dir = plant(&fs);
    let Claim::Host(first) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    // The old host writes a staged file in its fence while the new one moves it.
    *busy.refusals.lock().unwrap() = 2;
    let Claim::Host(second) = claim(fs.clone(), &dir, me("pc-2"), 10 * MINUTE, Times::default()).unwrap() else { panic!("takes over") };
    assert_eq!(second.check(), Ok(()));
    assert_eq!(first.check(), Err(LeaseError::Lost { by: 2 }));
    assert!(!memory.is_dir(&fence(&dir, 1)) && memory.is_dir(&dir.join(SAVE_DIR).join(STALE_DIR).join("1")));
}

#[test]
fn a_host_cleans_only_the_fences_of_the_hosts_before_it_and_none_of_a_step_to_finish() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let Claim::Host(_first) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    let Claim::Host(second) = claim(fs.clone(), &dir, me("pc-2"), 10 * MINUTE, Times::default()).unwrap() else { panic!("takes over") };
    let Claim::Host(third) = claim(fs.clone(), &dir, me("pc-3"), 20 * MINUTE, Times::default()).unwrap() else { panic!("takes over") };
    let stale = dir.join(SAVE_DIR).join(STALE_DIR);
    fs.write(&stale.join("2").join("w0"), b"staged").unwrap();
    // The second host, which lost the lease, removes nothing: the fence of its step is the third host's to finish.
    second.clean();
    assert!(fs.is_file(&stale.join("2").join("w0")) && fs.is_dir(&stale.join("1")));
    assert_eq!(numbers(&*fs, &dir).unwrap(), [1, 2, 3]);
    // While a save journal waits to be finished, the fences stay.
    fs.write(&dir.join(super::super::fold::JOURNAL), b"{}").unwrap();
    third.clean();
    assert!(fs.is_file(&stale.join("2").join("w0")));
    fs.remove_file(&dir.join(super::super::fold::JOURNAL)).unwrap();
    third.clean();
    assert!(!fs.exists(&stale));
    assert_eq!(numbers(&*fs, &dir).unwrap(), [3]);
}

#[test]
fn the_lease_names_the_host_it_took_over_from_as_it_read_it_just_before_its_own_number() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let times = Times::default();
    let Claim::Host(first) = claim(fs.clone(), &dir, me("pc-1"), 0, times).unwrap() else { panic!("hosts") };
    assert!(first.previous().is_empty(), "the first host takes over from nobody");
    let Claim::Host(second) = claim(fs.clone(), &dir, me("pc-2"), 3 * MINUTE, times).unwrap() else { panic!("takes over") };
    let Claim::Host(third) = claim(fs.clone(), &dir, me("pc-3"), 6 * MINUTE, times).unwrap() else { panic!("takes over") };
    assert_eq!(second.previous().iter().map(|f| (f.n, f.computer.as_str())).collect::<Vec<_>>(), [(1, "pc-1")]);
    assert_eq!(third.previous().iter().map(|f| (f.n, f.computer.as_str())).collect::<Vec<_>>(), [(1, "pc-1"), (2, "pc-2")], "the numbers before its own whose files are there");
}

#[test]
fn the_debug_form_of_a_session_file_hides_its_key() {
    let file = SessionFile { key: "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff".into(), ..me("pc-1") };
    let shown = format!("{file:?}");
    assert!(!shown.contains(&file.key) && shown.contains("pc-1"), "{shown}");
}

#[test]
fn the_holder_of_the_lease_is_the_host_that_renewed_within_it_and_did_not_hand_over() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let times = Times::default();
    assert!(holder(&*fs, &dir, 0, times).is_none(), "nobody hosts it");
    let Claim::Host(first) = claim(fs.clone(), &dir, me("pc-1"), 0, times).unwrap() else { panic!("hosts") };
    assert_eq!(holder(&*fs, &dir, MINUTE, times).map(|f| f.n), Some(1));
    assert!(holder(&*fs, &dir, 3 * MINUTE, times).is_none(), "after the lease");
    first.release(0).unwrap();
    assert!(holder(&*fs, &dir, MINUTE, times).is_none(), "handed over");
}

#[test]
fn a_session_file_the_share_does_not_give_for_a_moment_is_not_taken_over_without_its_host() {
    let memory = MemoryFs::shared();
    let busy = Arc::new(Busy { fs: memory.clone(), refusals: Mutex::new(0), unreadable: Mutex::new(0), fixed: false });
    let fs: Fs = busy.clone();
    let dir = plant(&fs);
    let Claim::Host(_first) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    // After the lease the file of the host before cannot be read twice: the takeover would not
    // know whose journal it takes over.
    *busy.unreadable.lock().unwrap() = 2;
    assert!(claim(fs.clone(), &dir, me("pc-2"), 3 * MINUTE, Times::default()).is_err(), "no host without the one before");
    assert_eq!(numbers(&*fs, &dir).unwrap(), [1]);
    // Read once more after the first failure: the file was there all along.
    *busy.unreadable.lock().unwrap() = 1;
    let Claim::Host(second) = claim(fs.clone(), &dir, me("pc-2"), 3 * MINUTE, Times::default()).unwrap() else { panic!("takes over") };
    assert_eq!(second.previous().iter().map(|f| (f.n, f.computer.as_str())).collect::<Vec<_>>(), [(1, "pc-1")]);
}

#[test]
fn a_program_with_a_shorter_lease_waits_for_the_lease_of_the_host() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let long = Times { lease: 10 * MINUTE, heartbeat: 3 * MINUTE };
    let Claim::Host(_host) = claim(fs.clone(), &dir, me("pc-1"), 0, long).unwrap() else { panic!("hosts") };
    // Two and a half minutes after its last renewal: within its lease, past the default one.
    let now = 5 * MINUTE / 2;
    assert_eq!(holder(&*fs, &dir, now, Times::default()).map(|f| f.n), Some(1), "a program under the lock joins it");
    assert!(matches!(claim(fs.clone(), &dir, me("pc-2"), now, Times::default()).unwrap(), Claim::Held(_)), "nor does a program on the share take it over");
    assert!(holder(&*fs, &dir, 11 * MINUTE, Times::default()).is_none(), "after its lease");
}

#[test]
fn a_host_that_hands_over_takes_its_key_off_the_share() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let key = "ab".repeat(32);
    let Claim::Host(first) = claim(fs.clone(), &dir, SessionFile { key: key.clone(), ..me("pc-1") }, 0, Times::default()).unwrap() else { panic!("hosts") };
    assert_eq!(current(&*fs, &dir).unwrap().unwrap().1.unwrap().key, key);
    first.release(0).unwrap();
    let file = current(&*fs, &dir).unwrap().unwrap().1.unwrap();
    assert!(file.released && file.key.is_empty());
    let bytes = fs.read(&dir.join(SESSION_DIR).join("1.json")).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains(&key));
}

/// Links the folder `link` to `target`: a junction on Windows, which needs no right.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn a_link_put_in_the_place_of_a_folder_of_the_session_is_removed_and_what_it_leads_to_stays() {
    let root = std::env::temp_dir().join(format!("openecraft-lease-links-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&root);
    let (dir, own) = (root.join("plant"), root.join("own"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(own.join("1")).unwrap();
    let files = [own.join("photo.jpg"), own.join("1").join("letter.txt")];
    files.iter().for_each(|file| std::fs::write(file, "mine").unwrap());
    let kept = |what: &str| files.iter().for_each(|file| assert!(file.exists(), "{what}: {} is gone", file.display()));
    let fs = fsys::native();
    // At the name of the folder itself, and in it.
    link_folder(&own, &dir.join("guests"));
    remove_known(&*fs, &dir.join("guests"), |_| true);
    assert!(!dir.join("guests").exists());
    kept("the folder itself");
    std::fs::create_dir_all(dir.join("guests")).unwrap();
    link_folder(&own, &dir.join("guests").join("in"));
    remove_known(&*fs, &dir.join("guests"), |_| true);
    kept("in the folder");
    // Every folder a host cleans after its takeover.
    let times = Times::default();
    let claimed = |now: u64| match claim(fs.clone(), &dir, me("PC-1"), now, times).unwrap() {
        Claim::Host(lease) => lease,
        other => panic!("{other:?}"),
    };
    drop(claimed(0));
    link_folder(&own, &super::super::share::guests_dir(&dir, 1));
    link_folder(&own, &dir.join(SAVE_DIR).join(STALE_DIR));
    let next = claimed(10 * times.lease);
    kept("at the takeover");
    assert!(fs.link_target(&dir.join(SAVE_DIR).join(STALE_DIR)).is_none());
    std::fs::remove_dir_all(dir.join(SAVE_DIR).join(STALE_DIR)).unwrap();
    link_folder(&own, &dir.join(SAVE_DIR).join(STALE_DIR));
    next.clean();
    kept("at the cleaning");
    assert!(!super::super::share::guests_dir(&dir, 1).exists());
    // The host of one computer empties the admissions of the host before.
    let local = root.join("local");
    std::fs::create_dir_all(local.join(SESSION_DIR)).unwrap();
    link_folder(&own, &local.join(SESSION_DIR).join(super::super::local::LOCAL_GUESTS));
    let host = super::super::local::Host::start(fs.clone(), &local, 3, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().unwrap();
    kept("at the start of a host");
    drop(host);
    kept("at the end of a host");
    _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_session_file_is_never_written_or_read_through_a_link() {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let dir = plant(&fs);
    let victim = Path::new("/share/victim.json");
    fs.write(victim, b"mine").unwrap();
    let Claim::Host(mut lease) = claim(fs.clone(), &dir, me("PC-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    memory.link(&dir.join(SESSION_DIR).join("1.json.tmp"), victim).unwrap();
    lease.renew(1_000, 0).unwrap();
    assert_eq!(fs.read(victim).unwrap(), b"mine");
    assert_eq!(current(&*fs, &dir).unwrap().unwrap().1.map(|file| file.heartbeat), Some(1_000));
    // A staged file of a save.
    memory.link(&fence(&dir, 1).join("w0"), victim).unwrap();
    super::super::fold::apply_staged(&*fs, &dir, 1, &[("project.json".into(), b"{}".to_vec())], &[], &super::super::fold::Retry::default()).unwrap();
    assert_eq!(fs.read(victim).unwrap(), b"mine");
    // A link or a file far too long at the name of a session is no session file.
    memory.link(&dir.join(SESSION_DIR).join("2.json"), &dir.join(SESSION_DIR).join("1.json")).unwrap();
    assert_eq!(current(&*fs, &dir).unwrap(), Some((2, None)));
    let long = SessionFile { app: "x".repeat(SESSION_FILE_MAX as usize), ..me("PC-1") };
    fs.write(&dir.join(SESSION_DIR).join("3.json"), &serde_json::to_vec(&long).unwrap()).unwrap();
    assert_eq!(current(&*fs, &dir).unwrap(), Some((3, None)));
}

#[test]
fn what_another_user_left_in_a_folder_of_the_session_stays_and_blocks_no_host() {
    use super::super::{fold, local, share};
    let root = std::env::temp_dir().join(format!("openecraft-lease-foreign-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&root);
    let dir = root.join("plant");
    let fs = fsys::native();
    // Folders with a file, one named as a file of this program: a listing taken before a junction
    // came to its place shows the same.
    let foreign = |at: &Path, own: &str| -> Vec<PathBuf> {
        let files = [at.join("Documents").join("letter.txt"), at.join(own).join("letter.txt"), at.join("notes.txt")];
        for file in &files {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "mine").unwrap();
        }
        files.to_vec()
    };
    let kept = |files: &[PathBuf]| files.iter().for_each(|file| assert!(file.exists(), "{} is gone", file.display()));
    let id = "0123456789abcdef";
    // The admissions on one computer.
    let guests = dir.join(SESSION_DIR).join(local::LOCAL_GUESTS);
    let files = foreign(&guests, id);
    std::fs::write(guests.join("fedcba9876543210"), "old").unwrap();
    let start = || local::Host::start(fs.clone(), &dir, 3, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().expect("nobody hosts it");
    let host = start();
    kept(&files);
    assert!(!guests.join("fedcba9876543210").exists(), "the admissions of the host before go");
    let Ok(local::Join::Joined(guest)) = local::Client::join(&*fs, &dir) else { panic!("joins the host") };
    assert!(guest.edits(), "its admission is written beside them");
    drop(host);
    kept(&files);
    drop(start());
    // The admissions and the fence of a host of a share, moved aside where something lies already.
    let times = Times::default();
    let claimed = |now: u64| match claim(fs.clone(), &dir, me("PC-1"), now, times).unwrap() {
        Claim::Host(lease) => lease,
        other => panic!("{other:?}"),
    };
    drop(claimed(0));
    let stale = dir.join(SAVE_DIR).join(STALE_DIR);
    let mut files = foreign(&share::guests_dir(&dir, 1), id);
    foreign(&fence(&dir, 1), "w0");
    std::fs::write(fence(&dir, 1).join("w1"), "staged").unwrap();
    foreign(&stale.join("1"), "w0");
    let next = claimed(10 * times.lease);
    assert_eq!(next.file().n, 2);
    assert!(stale.join("1").join("w1").exists(), "the fence is where a repair looks for it");
    next.clean();
    assert!(!stale.join("1").join("w1").exists(), "its staged files go");
    files.extend(["Documents", "w0"].map(|at| stale.join("1").join(at).join("letter.txt")));
    kept(&files);
    assert_eq!(numbers(&*fs, &dir).unwrap(), [2]);
    fold::apply_staged(&*fs, &dir, 2, &[("project.json".into(), b"{}".to_vec())], &[], &fold::Retry::default()).unwrap();
    drop(next);
    let last = claimed(20 * times.lease);
    last.clean();
    assert_eq!((last.file().n, numbers(&*fs, &dir).unwrap()), (3, vec![3]));
    kept(&files);
    _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_or_folder_at_a_name_of_the_host_is_moved_aside_with_what_it_holds() {
    let fs: Fs = MemoryFs::shared();
    let dir = plant(&fs);
    let times = Times::default();
    let (saves, stale) = (dir.join(SAVE_DIR), dir.join(SAVE_DIR).join(STALE_DIR));
    let claimed = |now: u64| match claim(fs.clone(), &dir, me("PC-1"), now, times).unwrap() {
        Claim::Host(lease) => lease,
        other => panic!("{other:?}"),
    };
    // Files where the host makes a folder.
    fs.write(&saves, b"mine").unwrap();
    drop(claimed(0));
    for at in [&stale, &fence(&dir, 2)] {
        fs.write(at, b"mine").unwrap();
    }
    drop(claimed(10 * times.lease));
    // A folder where it writes a file.
    let staged = fence(&dir, 3).join("w0");
    fs.create_dir_all(&staged).unwrap();
    fs.write(&staged.join("letter"), b"mine").unwrap();
    let lease = claimed(20 * times.lease);
    assert_eq!(lease.check(), Ok(()));
    super::super::fold::apply_staged(&*fs, &dir, 3, &[("project.json".into(), b"{}".to_vec())], &[], &super::super::fold::Retry::default()).unwrap();
    lease.clean();
    let named = |at: &Path, start: &str| fs.list(at).unwrap().into_iter().filter(|e| e.name.starts_with(start)).map(|e| e.path).collect::<Vec<_>>();
    let letters = [named(&dir, ".save-"), named(&saves, "stale-"), named(&saves, "2-"), named(&saves, "3-").iter().map(|at| at.join("w0").join("letter")).collect()].concat();
    assert_eq!(letters.iter().map(|at| fs.read(at).unwrap()).collect::<Vec<_>>(), vec![b"mine".to_vec(); 4]);
}

#[test]
fn no_file_is_made_behind_a_link_at_the_folder_of_the_sessions_that_cannot_be_removed() {
    let root = std::env::temp_dir().join(format!("openecraft-lease-fixed-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&root);
    let (dir, other) = (root.join("plant"), root.join("other"));
    for folder in [&dir, &other] {
        std::fs::create_dir_all(folder).unwrap();
    }
    link_folder(&other, &dir.join(SESSION_DIR));
    let fs = Busy { fs: fsys::native(), refusals: Mutex::new(0), unreadable: Mutex::new(0), fixed: true };
    assert_eq!(share_now(&fs, &dir), 0);
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_step_writes_its_files_anew_and_what_shares_their_names_keeps_its_bytes() {
    use super::super::fold;
    let root = std::env::temp_dir().join(format!("openecraft-lease-anew-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&root);
    let dir = root.join("plant");
    std::fs::create_dir_all(&dir).unwrap();
    let victim = root.join("letter.txt");
    std::fs::write(&victim, "mine").unwrap();
    let fs = fsys::native();
    let Claim::Host(lease) = claim(fs.clone(), &dir, me("PC-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    let writes = ["a.json", "b.json"].map(|name| (name.to_string(), b"{}".to_vec()));
    // A second name of another user's file, at each name a step writes: no link, but the same bytes.
    for name in ["w0", "w1", "fold.json"] {
        std::fs::hard_link(&victim, fence(&dir, 1).join(name)).unwrap();
    }
    fold::apply_staged(&*fs, &dir, 1, &writes, &[], &fold::Retry::default()).unwrap();
    assert_eq!(std::fs::read(&victim).unwrap(), b"mine", "staged");
    for name in ["a.json.tmp", "b.json.tmp"] {
        std::fs::hard_link(&victim, dir.join(name)).unwrap();
    }
    fold::apply(&*fs, &dir, &writes, &[], &fold::Retry::default()).unwrap();
    assert_eq!(std::fs::read(&victim).unwrap(), b"mine", "beside their places");
    assert_eq!(std::fs::read(dir.join("a.json")).unwrap(), b"{}");
    drop(lease);
    _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_program_that_cannot_host_after_it_took_the_number_hands_the_folder_back() {
    let memory = MemoryFs::shared();
    let busy = Arc::new(Busy { fs: memory.clone(), refusals: Mutex::new(0), unreadable: Mutex::new(0), fixed: false });
    let fs: Fs = busy.clone();
    let dir = plant(&fs);
    let Claim::Host(_first) = claim(fs.clone(), &dir, me("pc-1"), 0, Times::default()).unwrap() else { panic!("hosts") };
    *busy.refusals.lock().unwrap() = u32::MAX;
    assert!(claim(fs.clone(), &dir, me("pc-2"), 3 * MINUTE, Times::default()).is_err(), "the fence of the first cannot be moved");
    *busy.refusals.lock().unwrap() = 0;
    // The next one waits for no lease and knows the host whose lines nobody read yet.
    let Claim::Host(third) = claim(fs.clone(), &dir, me("pc-3"), 3 * MINUTE, Times::default()).unwrap() else { panic!("takes over at once") };
    assert_eq!(third.previous().iter().map(|f| (f.n, f.released)).collect::<Vec<_>>(), [(1, false), (2, true)]);
}
