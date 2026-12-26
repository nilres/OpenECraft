//! Who is at the other end of a connection of a share (`docs/architecture/collaboration.md`,
//! "Security of the connections"): every user of a computer has a key of its own ([`Device`]),
//! kept in the data of the program on that computer and never on the share, and proves it in the
//! handshake of every connection ([`super::wire`]). Each side keeps the keys it met, by user
//! ([`KnownPeers`]), and tells a key it has not met under a name it knows ([`Recognition`]). A host
//! lets a computer in only once its user approved it ([`Approvals`]): an editor every
//! time a program joins to edit, a reader once per project; a program of the same user on the
//! host's computer needs nobody. Both screens show the same short code of a request
//! ([`join_code`]), made of numbers neither side could choose after it saw the other's.

use crate::fsys::{self, FileSystem};
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The file of the key of this user on this computer, in [`set_device_dir`].
const DEVICE_FILE: &str = "share-device.key";
/// The file of the keys this user met, in [`set_device_dir`].
const KNOWN_FILE: &str = "share-known-x25519.json";
/// The folder of the readers a host remembers, one file per project, in [`set_device_dir`].
const READERS_DIR: &str = "share-readers-x25519";
/// The same of the programs before Noise, with the Ed25519 key of each computer: read once, as the keys
/// they convert to ([`converted`]), and moved aside ([`list_or_converted`]).
const ED25519_KNOWN_FILE: &str = "share-known.json";
const ED25519_READERS_DIR: &str = "share-readers";
/// Held locked in [`set_device_dir`] while a program changes one of these files.
const LOCK_FILE: &str = "share.lock";
const JOIN_CODE: &str = "OpenECraft share 2026-12-23 join code";
const COMMITMENT: &str = "OpenECraft share 2026-12-23 join commitment";
/// The requests to join a host keeps waiting at once, with those begun and not finished; more wait without being shown.
pub const MAX_PENDING: usize = 4;
/// The approved editors a host keeps; the one that asked longest ago goes for another. More than
/// the connections it serves at once ([`super::super::local::MAX_CONNECTIONS`]): none that works goes.
pub(crate) const MAX_EDITORS: usize = 128;
/// How long a computer whose request was denied is denied again without asking its host.
const DENIED_FOR: u64 = 60_000;
/// How long a request stays shown after the guest last asked (it went meanwhile).
const PENDING_FOR: u64 = 15_000;
/// How long an address is given no new number after a request it did not finish ([`Approvals::number`]).
const UNFINISHED_FOR: u64 = 60_000;
/// The numbers given for codes in a [`MINUTE`], by a host to all its guests and by a guest: each
/// is one try to meet a code of six digits.
pub(crate) const MAX_NUMBERS: usize = 6;
pub(crate) const MINUTE: u64 = 60_000;
/// How long an approved editor may be silent before it has to be approved again.
pub const EDITOR_FOR: u64 = 5 * 60_000;
/// The longest name of a user or a computer taken from the other side.
const MAX_NAME: usize = 64;

static DEVICE_DIR: OnceLock<PathBuf> = OnceLock::new();
/// The key, and why it is one of this run alone, if it is.
static DEVICE: OnceLock<(Arc<Device>, Option<String>)> = OnceLock::new();

/// Names the folder of the data of the program on this computer (the user's local application
/// data, never the share) that keeps the key of this user and the keys it met; called once by a
/// front end before the first connection. Without it the key lives as long as the program.
pub fn set_device_dir(dir: PathBuf) {
    _ = DEVICE_DIR.set(dir);
}

/// The folder of [`set_device_dir`].
pub fn device_dir() -> Option<&'static Path> {
    DEVICE_DIR.get().map(PathBuf::as_path)
}

/// The key of this user on this computer: read from [`set_device_dir`], made there the first
/// time; a key of this program alone when there is none or it cannot be read or written
/// ([`device_problem`]). An error when the operating system gives no random numbers: nothing is
/// hosted or joined then.
pub fn device() -> io::Result<Arc<Device>> {
    if let Some((device, _)) = DEVICE.get() {
        return Ok(Arc::clone(device));
    }
    let (user, computer) = (clean_name(&user_name()), clean_name(&super::computer()));
    let made = match device_dir().map(|dir| Device::load_or_create(dir, &user, &computer)) {
        Some(Ok(device)) => (device, None),
        Some(Err(e)) => (Device::generate(&user, &computer)?, Some(io_error(&e))),
        None => (Device::generate(&user, &computer)?, None),
    };
    Ok(Arc::clone(&DEVICE.get_or_init(|| (Arc::new(made.0), made.1)).0))
}

/// Why the key of [`device`] is one of this run alone: its file can be neither read nor made.
/// Other programs of the user then prove another key, and other computers warn of this one.
pub fn device_problem() -> Option<&'static str> {
    DEVICE.get()?.1.as_deref()
}

/// Waits for the other programs of the user that change a file of the folder `dir`; without locks
/// (a file system that has none) nobody waits.
fn hold(dir: &Path) -> Option<Box<dyn Send>> {
    fsys::Native.hold(&dir.join(LOCK_FILE)).ok()
}

/// The list kept in the file `path`, none when there is no file; an error when it cannot be read,
/// `InvalidData` when it holds no list (a power cut).
fn kept_list<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fsys::Native.read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The list of the file `path`, or, while there is none, the one a program before Noise kept in `before`,
/// changed by `convert`: written to `path` and moved aside, so that it is converted once and nobody
/// removed since comes back with it. The caller holds the folder ([`hold`]). An error when either
/// cannot be read: nothing is written then, and the old list waits for the next try.
fn list_or_converted<T: Default + Serialize + DeserializeOwned>(path: &Path, before: &Path, convert: impl FnOnce(&mut T)) -> io::Result<T> {
    if let Some(list) = kept_list(path)? {
        // Converted before, but not moved then (the program ended in between).
        if fsys::Native.exists(before) {
            _ = fsys::move_aside(&fsys::Native, before);
        }
        return Ok(list);
    }
    let Some(mut list) = kept_list(before)? else { return Ok(T::default()) };
    convert(&mut list);
    // A folder that cannot be written keeps the old one, converted again the next time.
    if write_list(path, &list).is_ok() {
        _ = fsys::move_aside(&fsys::Native, before);
    }
    Ok(list)
}

/// [`kept_list`], empty when there is no file.
fn read_list<T: Default + DeserializeOwned>(path: &Path) -> io::Result<T> {
    kept_list(path).map(Option::unwrap_or_default)
}

/// The key a computer proves now whose Ed25519 key a program before Noise met as `key` (hexadecimal):
/// both are of the same secret, so nobody else can prove it. None for a text that is no such key.
fn converted(key: &str) -> Option<String> {
    let key = ed25519_dalek::VerifyingKey::from_bytes(&super::wire::unhex(key)?).ok()?;
    Some(super::wire::hex(key.to_montgomery().as_bytes()))
}

/// Writes the list `list` to the file `path`: a file there that holds no list is kept beside it
/// ([`fsys::move_aside`]), one that cannot be read now is an error and stays.
fn write_list<T: Default + Serialize + DeserializeOwned>(path: &Path, list: &T) -> io::Result<()> {
    match read_list::<T>(path) {
        Err(e) if e.kind() == io::ErrorKind::InvalidData => fsys::move_aside(&fsys::Native, path)?,
        there => _ = there?,
    }
    fsys::write_durable(&fsys::Native, path, &serde_json::to_vec_pretty(list).map_err(io::Error::other)?)
}

/// The name of the user of this program.
pub fn user_name() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
}

/// The key of a user on a computer, and the names it shows with it.
pub struct Device {
    /// Kept as an Ed25519 key, as programs before Noise made and read it, so that a computer stays the
    /// one others met; used only as the X25519 key it converts to.
    key: ed25519_dalek::SigningKey,
    pub user: String,
    pub computer: String,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device").field("user", &self.user).field("computer", &self.computer).finish_non_exhaustive()
    }
}

impl Device {
    /// A new key of the random numbers of the operating system; an error when it gives none.
    pub fn generate(user: &str, computer: &str) -> io::Result<Device> {
        Device::of(super::wire::fresh(), user, computer)
    }

    /// The key of the random bytes `seed`: never of all zeros, a key everybody knows.
    pub(super) fn of(seed: io::Result<[u8; 32]>, user: &str, computer: &str) -> io::Result<Device> {
        let mut seed = seed?;
        if seed == [0; 32] {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a device key of zeros"));
        }
        let key = ed25519_dalek::SigningKey::from_bytes(&seed);
        super::wire::wipe(&mut seed);
        Ok(Device { key, user: user.to_string(), computer: computer.to_string() })
    }

    /// The key kept in the folder `dir`, made there when it has none. A file that holds no key (a
    /// power cut) is kept beside the new one; one that cannot be read now is an error and stays.
    pub fn load_or_create(dir: &Path, user: &str, computer: &str) -> io::Result<Device> {
        let path = dir.join(DEVICE_FILE);
        let load = || {
            let bytes = fsys::Native.read(&path)?;
            let seed = super::wire::unhex::<32>(String::from_utf8_lossy(&bytes).trim()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, path.display().to_string()));
            Device::of(seed, user, computer)
        };
        if let Ok(device) = load() {
            return Ok(device);
        }
        fsys::Native.create_dir_all(dir)?;
        let _held = hold(dir);
        match load() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) if e.kind() == io::ErrorKind::InvalidData => fsys::move_aside(&fsys::Native, &path)?,
            // Another program made it meanwhile, or it cannot be read.
            done => return done,
        }
        let device = Device::generate(user, computer)?;
        match fsys::create_private(&path, super::wire::hex(&device.key.to_bytes()).as_bytes()) {
            Ok(()) => Ok(device),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => load(),
            Err(e) => Err(e),
        }
    }

    /// The public key (hexadecimal): what the other side learns.
    pub fn public(&self) -> String {
        super::wire::hex(self.key.verifying_key().to_montgomery().as_bytes())
    }

    /// The private key of X25519 the handshake proves; to be overwritten after use ([`super::wire::wipe`]).
    pub(crate) fn exchange_key(&self) -> [u8; 32] {
        self.key.to_scalar_bytes()
    }

    /// Who this is, as the other side of a connection sees it.
    pub fn peer(&self) -> Peer {
        Peer { key: self.public(), user: self.user.clone(), computer: self.computer.clone() }
    }
}

/// Whether `key` is the one encoding of its number: X25519 takes others for the same (a number
/// from 2^255 - 19 on, or the unused top bit set), but keys are compared and kept by their text. Not that
/// the key is the only one that agrees on the same secrets: a point of small order added to it gives more,
/// which only its owner can use, who can make as many keys as they want anyway.
pub(crate) fn is_plain(key: &[u8; 32]) -> bool {
    let above = key[0] >= 0xed && key[1..31].iter().all(|b| *b == 0xff) && key[31] == 0x7f;
    key[31] & 0x80 == 0 && !above
}

/// The device keys of hosts this program's user confirmed although the keys met warn of them
/// ([`confirm_host_key`]), for this run.
static CONFIRMED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// A device key as [`Device::public`] writes it, of a text with spaces or capitals; none for
/// another text.
pub fn device_key(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    super::wire::unhex::<32>(&text).map(|key| super::wire::hex(&key))
}

/// Confirms the host of the device key `key` for this run: a guest sends to it although the keys
/// met warn of it (the command line's `--confirm-host`, the MCP tool `share_confirm_host`, the
/// editor's dialog). By its whole key: the code of a request is new each time. False for a text
/// that is no key.
pub fn confirm_host_key(key: &str) -> bool {
    device_key(key).is_some_and(|key| CONFIRMED.lock().is_ok_and(|mut confirmed| {
        confirmed.insert(key);
        true
    }))
}

/// Whether the host of the device key `key` was confirmed ([`confirm_host_key`]).
pub fn host_key_confirmed(key: &str) -> bool {
    CONFIRMED.lock().is_ok_and(|confirmed| confirmed.contains(key))
}

/// The two ends of a request to join and what is asked for: what its numbers and its code are
/// made for. The keys are the ones proved on the connection.
#[derive(Clone, Copy)]
pub(crate) struct Joining<'a> {
    pub host: &'a str,
    pub guest: &'a str,
    /// The admission the guest names; none: a reader.
    pub admission: Option<&'a str>,
}

impl Joining<'_> {
    fn hash(&self, label: &str, numbers: &[&[u8; 32]]) -> blake3::Hash {
        let mut h = blake3::Hasher::new_derive_key(label);
        for part in [self.host, self.guest, self.admission.unwrap_or_default()] {
            h.update(&(part.len() as u64).to_le_bytes());
            h.update(part.as_bytes());
        }
        h.update(&[self.admission.is_some() as u8]);
        for number in numbers {
            h.update(*number);
        }
        h.finalize()
    }

    /// What a guest sends before it learns the host's number: it binds the guest to its own.
    pub fn commitment(&self, guest: &[u8; 32]) -> [u8; 32] {
        *self.hash(COMMITMENT, &[guest]).as_bytes()
    }
}

/// The code of a request to join, the same on both screens, each of which makes it itself: of
/// both device keys, what is asked for, and a random number of each side. The guest committed to
/// its number before it learned the host's, and the host gave its own before it learned the
/// guest's, so nobody, a program between them included, can choose a key or a number for the
/// code it makes: another code on each side but for one try in a million.
pub(crate) fn join_code(joining: &Joining, guest: &[u8; 32], host: &[u8; 32]) -> String {
    let hash = joining.hash(JOIN_CODE, &[guest, host]);
    let n = u64::from_le_bytes(hash.as_bytes()[..8].try_into().unwrap_or_default()) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

/// Whether `a` and `b` are the same code, spaces or not.
pub fn same_code(a: &str, b: &str) -> bool {
    let digits = |code: &str| code.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    !digits(a).is_empty() && digits(a) == digits(b)
}

/// A name the other side gave, as it may be shown: at most [`MAX_NAME`] characters, without
/// control characters, those that turn the direction of the text and those nobody sees, and
/// without the brackets and quotes this program puts around names.
pub(crate) fn clean_name(name: &str) -> String {
    let hidden = |c: char| {
        matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
    };
    let frames = |c: char| matches!(c, '(' | ')' | '[' | ']' | '"' | '“' | '”' | '„' | '\u{201f}' | '«' | '»' | '（' | '）' | '［' | '］' | '\u{ff02}');
    name.chars().filter(|&c| !c.is_control() && !hidden(c) && !frames(c)).take(MAX_NAME).collect::<String>().trim().to_string()
}

/// Who is at the other end of a connection: its device key (hexadecimal) and the names it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub key: String,
    pub user: String,
    pub computer: String,
}

/// A key a user met, on the computer it named.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownKey {
    pub key: String,
    pub computer: String,
    /// When it was first and last met (milliseconds since 1970).
    pub first: u64,
    pub last: u64,
}

/// A user met with the keys of its computers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownUser {
    pub user: String,
    pub keys: Vec<KnownKey>,
}

/// The keys a user met at the other end of connections, by user ([`KnownPeers::recognize`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KnownPeers {
    pub users: Vec<KnownUser>,
}

/// What the keys met before say of a peer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recognition {
    /// Its key was met before under the names it shows, since then.
    Known { since: u64 },
    /// Its key was met before under another name: it claims to be somebody else. The name met.
    Renamed { was: String },
    /// A user met before, on a computer of a name not met with it: a note, not a warning.
    NewComputer,
    /// A key not met before under a name met with another key, or one that looks like a name
    /// met (`0` for `O`, `l` for `I`, case, spaces): the code should be compared. The name met.
    DoubleCheck { like: String },
    /// Neither the key nor the name was met.
    New,
    /// The keys met cannot be read: what they say of it is not known, so it is not taken for new.
    Unread,
}

impl Recognition {
    /// What the keys met say of `peer`, of the folder `dir` they are kept in ([`set_device_dir`]).
    pub(crate) fn of(peer: &Peer, dir: Option<&Path>) -> Recognition {
        dir.map_or(Ok(KnownPeers::default()), KnownPeers::load).map_or(Recognition::Unread, |known| known.recognize(peer))
    }

    /// What a guest is warned of before it joins a host recognised so; none: it joins without a question.
    pub fn host_warning(&self) -> Option<String> {
        match self {
            Recognition::DoubleCheck { like } => Some(tr_fmt!("This host is not the computer you connected with before as {}.", like)),
            Recognition::Renamed { was } => Some(tr_fmt!("This host was met before as {} and shows another name now.", was)),
            Recognition::Unread => Some(tr("The list of known computers cannot be read, so this host is not recognized.").to_string()),
            Recognition::Known { .. } | Recognition::NewComputer | Recognition::New => None,
        }
    }

    /// What the host's user is warned of before a computer recognised so is let in.
    pub fn request_warning(&self) -> Option<String> {
        match self {
            Recognition::DoubleCheck { like } => Some(tr_fmt!("This is not the computer you connected with before as {}. Double-check the code before approving.", like)),
            Recognition::Renamed { was } => Some(tr_fmt!("This computer was met before as {} and shows another name now. Double-check the code before approving.", was)),
            Recognition::Unread => Some(tr("The list of known computers cannot be read, so this one is not recognized. Double-check the code before approving.").to_string()),
            Recognition::Known { .. } | Recognition::NewComputer | Recognition::New => None,
        }
    }
}

/// A name as it looks: lower case, without spaces and punctuation, characters that look alike as one.
fn looks(name: &str) -> String {
    let flat: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            '0' => 'o',
            '1' | 'i' | '|' => 'l',
            '5' => 's',
            '8' => 'b',
            c => c,
        })
        .collect();
    flat.replace("rn", "m").replace("vv", "w")
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl KnownPeers {
    /// The keys kept in the folder `dir` ([`set_device_dir`]); none when there are none, an
    /// error when they cannot be read. An entry that is no key is left out.
    pub fn load(dir: &Path) -> io::Result<KnownPeers> {
        let _held = fsys::Native.exists(&dir.join(ED25519_KNOWN_FILE)).then(|| hold(dir));
        KnownPeers::load_held(dir)
    }

    /// [`KnownPeers::load`] of a caller that holds the folder ([`hold`]).
    fn load_held(dir: &Path) -> io::Result<KnownPeers> {
        list_or_converted(&dir.join(KNOWN_FILE), &dir.join(ED25519_KNOWN_FILE), |before: &mut KnownPeers| {
            for key in before.users.iter_mut().flat_map(|u| &mut u.keys) {
                key.key = converted(&key.key).unwrap_or_default();
            }
            *before = KnownPeers::plain(std::mem::take(before));
        })
        .map(KnownPeers::plain)
    }

    /// `known` without the entries that are no key.
    fn plain(mut known: KnownPeers) -> KnownPeers {
        for user in &mut known.users {
            user.keys.retain(|k| device_key(&k.key).as_ref() == Some(&k.key));
        }
        known.users.retain(|u| !u.keys.is_empty());
        known
    }

    fn holds(&self, key: &str) -> bool {
        self.users.iter().flat_map(|u| &u.keys).any(|k| k.key == key)
    }

    /// Changes the keys kept in the folder `dir`, one program at a time. A file that holds no list
    /// is kept beside the new one; one that cannot be read now is an error and stays as it is.
    pub fn change(dir: &Path, change: impl FnOnce(&mut KnownPeers)) -> io::Result<()> {
        fsys::Native.create_dir_all(dir)?;
        let _held = hold(dir);
        let mut known = match KnownPeers::load_held(dir) {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => KnownPeers::default(),
            known => known?,
        };
        change(&mut known);
        write_list(&dir.join(KNOWN_FILE), &known)
    }

    /// What the keys met say of `peer` ([`Recognition`]).
    pub fn recognize(&self, peer: &Peer) -> Recognition {
        let named = |u: &KnownUser, c: &str| format!("{} ({c})", u.user);
        if let Some((user, key)) = self.users.iter().find_map(|u| u.keys.iter().find(|k| k.key == peer.key).map(|k| (u, k))) {
            return match same(&user.user, &peer.user) && same(&key.computer, &peer.computer) {
                true => Recognition::Known { since: key.first },
                false => Recognition::Renamed { was: named(user, &key.computer) },
            };
        }
        if let Some(user) = self.users.iter().find(|u| same(&u.user, &peer.user)) {
            return match user.keys.iter().find(|k| looks(&k.computer) == looks(&peer.computer)) {
                Some(k) => Recognition::DoubleCheck { like: named(user, &k.computer) },
                None => Recognition::NewComputer,
            };
        }
        match self.users.iter().find(|u| !looks(&u.user).is_empty() && looks(&u.user) == looks(&peer.user)) {
            Some(user) => Recognition::DoubleCheck { like: named(user, user.keys.first().map_or("", |k| k.computer.as_str())) },
            None => Recognition::New,
        }
    }

    /// Adds the key of `peer` to its user, met `now`; one met before is marked met again, and one
    /// met under another name ([`Recognition::Renamed`]: its user was told) goes to the new one.
    pub fn accept(&mut self, peer: &Peer, now: u64) {
        if let Recognition::Known { .. } = self.recognize(peer) {
            for key in self.users.iter_mut().flat_map(|u| &mut u.keys).filter(|k| k.key == peer.key) {
                key.last = now;
            }
            return;
        }
        self.remove_key(&peer.key);
        let key = KnownKey { key: peer.key.clone(), computer: peer.computer.clone(), first: now, last: now };
        match self.users.iter_mut().find(|u| same(&u.user, &peer.user)) {
            Some(user) => user.keys.push(key),
            None => self.users.push(KnownUser { user: peer.user.clone(), keys: vec![key] }),
        }
    }

    /// Removes the key `key`, and its user with its last key.
    pub fn remove_key(&mut self, key: &str) {
        for user in &mut self.users {
            user.keys.retain(|k| k.key != key);
        }
        self.users.retain(|u| !u.keys.is_empty());
    }

    /// Removes the user `user` with all its keys.
    pub fn remove_user(&mut self, user: &str) {
        self.users.retain(|u| !same(&u.user, user));
    }
}

/// What a guest asks for: to follow the project, or to change it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Reader,
    Editor,
}

/// A request to join a host that waits for its user ([`Approvals::approve`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinRequest {
    /// The code both screens show ([`join_code`]): what people compare and type, never what
    /// names the request.
    pub code: String,
    pub peer: Peer,
    pub role: Role,
    pub recognition: Recognition,
    /// The admission of an editor ([`super::Admission`]).
    admission: Option<String>,
    /// The number the host gave for its code (hexadecimal), new for each request.
    number: String,
    /// Where it comes from ([`place`]).
    place: String,
    /// When the guest last asked (milliseconds since 1970).
    asked: u64,
}

impl JoinRequest {
    /// What tells it from every other request: the host's random number.
    pub fn id(&self) -> &str {
        &self.number
    }

    /// Whether this is the request `other`, asked again or not: of the same key for the same role
    /// and admission, with the same code.
    pub fn is(&self, other: &JoinRequest) -> bool {
        (&self.peer.key, self.role, &self.admission, &self.number, &self.code) == (&other.peer.key, other.role, &other.admission, &other.number, &other.code)
    }
}

/// Where a request comes from: the address of a guest of the network, of which one request waits
/// at a time; on the host's own computer, where every program has the same, its key.
fn place(peer: &Peer, from: Option<IpAddr>) -> String {
    from.map_or_else(|| peer.key.clone(), |ip| ip.to_string())
}

/// What a host answers a peer that asks to join ([`Approvals::decide`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decision {
    Admit,
    /// Its request is shown to the host's user, with the code of the number the guest named.
    Waiting,
    /// Its request is not shown yet: it asks again.
    Later,
    /// A new request: the two sides make its code ([`Approvals::number`]).
    Open,
    Denied,
}

/// An approved editor.
#[derive(Clone)]
struct Approved {
    peer: Peer,
    /// When it last asked (milliseconds since 1970).
    asked: u64,
    /// It showed its admission to this host, not only to the one the approval comes from
    /// ([`Approvals::take_editors`]).
    here: bool,
}

/// An editor the host's user let in ([`Approvals::editors`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub peer: Peer,
    admission: String,
}

impl Editor {
    /// What tells it from the others: its key and its admission.
    pub fn id(&self) -> (&str, &str) {
        (&self.peer.key, &self.admission)
    }
}

#[derive(Default)]
struct State {
    /// The editors approved, by their device key and admission: another run of the program has
    /// another admission and asks again.
    editors: BTreeMap<(String, String), Approved>,
    /// The readers approved and remembered for the project.
    readers: BTreeMap<String, Peer>,
    pending: Vec<JoinRequest>,
    /// The keys and the addresses denied, until when.
    denied: BTreeMap<String, u64>,
    /// When the last numbers were given ([`MAX_NUMBERS`]).
    numbers: VecDeque<u64>,
    /// Where a request was begun and not finished, until when it is given no other number.
    unfinished: BTreeMap<String, u64>,
}

impl State {
    /// Forgets what is over at `now`.
    fn prune(&mut self, now: u64) {
        self.pending.retain(|r| now.saturating_sub(r.asked) < PENDING_FOR);
        self.denied.retain(|_, until| now < *until);
        self.unfinished.retain(|_, until| now < *until);
        self.numbers.retain(|given| now.saturating_sub(*given) < MINUTE);
        self.editors.retain(|_, editor| now.saturating_sub(editor.asked) < EDITOR_FOR);
    }

    /// Whether a new request may be begun at `place`.
    fn has_room(&self, peer: &Peer, place: &str) -> bool {
        let taken = |r: &JoinRequest| r.place == place || r.peer.key == peer.key;
        self.pending.len() + self.unfinished.len() < MAX_PENDING && !self.pending.iter().any(taken) && !self.unfinished.contains_key(place) && self.numbers.len() < MAX_NUMBERS
    }
}

/// The readers kept in the file `file` of the folder `dir`, which the caller holds ([`hold`]).
fn readers_of(dir: &Path, file: &str) -> io::Result<Vec<Peer>> {
    list_or_converted(&dir.join(READERS_DIR).join(file), &dir.join(ED25519_READERS_DIR).join(file), |before: &mut Vec<Peer>| {
        *before = std::mem::take(before).into_iter().filter_map(|p| Some(Peer { key: converted(&p.key)?, ..p })).collect();
    })
}

/// Changes the readers kept in `file` of `dir`, one program at a time: what the file holds now, not what
/// this program read when it started, so that a list it could not read then is not lost. One that holds
/// no list is kept beside the new one; one that cannot be read now is an error and stays.
fn change_readers(dir: &Path, file: &str, change: impl FnOnce(&mut Vec<Peer>)) -> io::Result<()> {
    fsys::Native.create_dir_all(dir)?;
    let _held = hold(dir);
    let mut readers = match readers_of(dir, file) {
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Vec::new(),
        readers => readers?,
    };
    change(&mut readers);
    write_list(&dir.join(READERS_DIR).join(file), &readers)
}

/// The approvals of a host ([`Approvals::decide`]): see the module.
pub struct Approvals {
    own: String,
    /// The folder of the program's data ([`set_device_dir`]) and the name of the file of the
    /// project's remembered readers; none: nothing is kept (tests).
    keep: Option<(PathBuf, String)>,
    state: Mutex<State>,
}

impl std::fmt::Debug for Approvals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Approvals").finish_non_exhaustive()
    }
}

impl Approvals {
    /// The approvals of a host whose own key is `own`, for the project folder `project_dir`,
    /// keeping the remembered readers and the keys met in the folder `keep` ([`set_device_dir`]).
    pub fn new(own: &str, project_dir: &Path, keep: Option<&Path>) -> Approvals {
        let name = blake3::hash(project_dir.to_string_lossy().as_bytes()).to_hex()[..16].to_string();
        let keep = keep.map(|dir| (dir.to_path_buf(), format!("{name}.json")));
        let readers: Vec<Peer> = keep.as_ref().and_then(|(dir, file)| {
            let _held = fsys::Native.exists(dir).then(|| hold(dir));
            readers_of(dir, file).ok()
        }).unwrap_or_default();
        let readers = readers.into_iter().map(|p| (p.key.clone(), p)).collect();
        Approvals { own: own.to_string(), keep, state: Mutex::new(State { readers, ..State::default() }) }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether `peer`, on a connection of the network address `from` (none on this computer), may
    /// follow the project at `now`, or change it too with the `admission` that the caller checked
    /// names its key: a program of the host's own user always; an editor approved with this
    /// admission that asked within [`EDITOR_FOR`]; a remembered reader. Else its request waits for
    /// the host's user ([`Approvals::pending`]) while the guest names the number `number` of it;
    /// a new one is begun when nothing else waits at its place, at most [`MAX_PENDING`] in all. After
    /// a denial its key is denied for a while, and every key not met before at its address waits
    /// unshown: that one was not denied itself, and a guest that is drops its changes.
    pub fn decide(&self, peer: &Peer, admission: Option<&str>, from: Option<IpAddr>, number: Option<&str>, now: u64) -> Decision {
        if peer.key == self.own {
            return Decision::Admit;
        }
        let place = place(peer, from);
        let mut state = self.state();
        state.prune(now);
        match admission {
            Some(id) => {
                if let Some(editor) = state.editors.get_mut(&(peer.key.clone(), id.to_string())) {
                    (editor.asked, editor.here) = (now, true);
                    return Decision::Admit;
                }
            }
            None if state.readers.contains_key(&peer.key) => return Decision::Admit,
            None => {}
        }
        if state.denied.contains_key(&peer.key) {
            return Decision::Denied;
        }
        if state.denied.contains_key(&place) && !self.has_met(&peer.key) {
            return Decision::Later;
        }
        if let Some(waiting) = state.pending.iter_mut().find(|r| r.peer.key == peer.key && r.admission.as_deref() == admission && Some(r.number.as_str()) == number) {
            waiting.asked = now;
            return Decision::Waiting;
        }
        if state.has_room(peer, &place) { Decision::Open } else { Decision::Later }
    }

    /// The host's number for a new request of `peer`, whose guest committed to its own; none when
    /// there is no room for it now. Whoever gets a number and does not finish the request
    /// ([`Approvals::show`]) could tell its code first: its place gets no other for a while, and
    /// all together get [`MAX_NUMBERS`] in a minute.
    pub(crate) fn number(&self, peer: &Peer, from: Option<IpAddr>, now: u64) -> Option<[u8; 32]> {
        let place = place(peer, from);
        let mut state = self.state();
        state.prune(now);
        if !state.has_room(peer, &place) {
            return None;
        }
        let number = super::wire::fresh().ok()?;
        state.numbers.push_back(now);
        state.unfinished.insert(place, now + UNFINISHED_FOR);
        Some(number)
    }

    /// Shows the request of `peer` with the `code` made of the host's `number` to the host's user.
    /// False when another one waits with the same code: it is begun again with other numbers.
    pub(crate) fn show(&self, peer: &Peer, admission: Option<&str>, from: Option<IpAddr>, number: &[u8; 32], code: &str, now: u64) -> bool {
        let recognition = Recognition::of(peer, self.keep.as_ref().map(|(dir, _)| dir.as_path()));
        let place = place(peer, from);
        let mut state = self.state();
        state.unfinished.remove(&place);
        if state.pending.iter().any(|r| r.code == code) {
            return false;
        }
        let role = if admission.is_some() { Role::Editor } else { Role::Reader };
        state.pending.push(JoinRequest { code: code.to_string(), peer: peer.clone(), role, recognition, admission: admission.map(str::to_string), number: super::wire::hex(number), place, asked: now });
        true
    }

    /// Whether the key `key` was met ([`KnownPeers::load`]).
    fn has_met(&self, key: &str) -> bool {
        self.keep.as_ref().is_some_and(|(dir, _)| KnownPeers::load(dir).is_ok_and(|known| known.holds(key)))
    }

    /// The requests that wait for the host's user at `now`, oldest first; one whose guest stopped asking is gone.
    pub fn pending(&self, now: u64) -> Vec<JoinRequest> {
        let mut state = self.state();
        state.prune(now);
        state.pending.clone()
    }

    /// Approves exactly the request `shown` its user was shown ([`JoinRequest::is`]): an editor
    /// for its admission alone, never remembered; a reader remembered for the project. Its key is
    /// added to the keys met. False when it waits no more.
    pub fn approve(&self, shown: &JoinRequest, now: u64) -> bool {
        let mut state = self.state();
        state.prune(now);
        let Some(i) = state.pending.iter().position(|r| r.is(shown)) else { return false };
        let JoinRequest { peer, admission, .. } = state.pending.remove(i);
        let reads = admission.is_none();
        match admission {
            Some(id) => {
                if state.editors.len() >= MAX_EDITORS {
                    let oldest = state.editors.iter().min_by_key(|(_, editor)| editor.asked).map(|(of, _)| of.clone());
                    oldest.and_then(|of| state.editors.remove(&of));
                }
                state.editors.insert((peer.key.clone(), id), Approved { peer: peer.clone(), asked: now, here: true });
            }
            None => _ = state.readers.insert(peer.key.clone(), peer.clone()),
        }
        drop(state);
        if let Some((dir, file)) = &self.keep {
            if reads {
                _ = change_readers(dir, file, |readers| {
                    readers.retain(|r| r.key != peer.key);
                    readers.push(peer.clone());
                });
            }
            _ = KnownPeers::change(dir, |known| known.accept(&peer, now));
        }
        true
    }

    /// Denies exactly the request `shown`: its key is denied for a minute without asking, and no
    /// key not met before that comes from its address is shown.
    pub fn deny(&self, shown: &JoinRequest, now: u64) -> bool {
        let mut state = self.state();
        let Some(i) = state.pending.iter().position(|r| r.is(shown)) else { return false };
        let request = state.pending.remove(i);
        state.denied.extend([request.peer.key, request.place].map(|of| (of, now + DENIED_FOR)));
        true
    }

    /// The editors that are let in at `now`.
    pub fn editors(&self, now: u64) -> Vec<Editor> {
        let mut state = self.state();
        state.prune(now);
        state.editors.iter().map(|((_, admission), editor)| Editor { peer: editor.peer.clone(), admission: admission.clone() }).collect()
    }

    /// Ends the stay of `editor`: its next request is denied for a minute, then asked for again.
    pub fn end_editor(&self, editor: &Editor, now: u64) -> bool {
        let mut state = self.state();
        state.denied.insert(editor.peer.key.clone(), now + DENIED_FOR);
        state.editors.remove(&(editor.peer.key.clone(), editor.admission.clone())).is_some()
    }

    /// Drops the approvals of the editors whose admission ended: `holds` tells whether the
    /// admission of an id still names a key.
    pub(crate) fn drop_ended(&self, holds: impl Fn(&str, &str) -> bool) {
        // The files are read without the lock.
        let here: Vec<_> = self.state().editors.iter().filter(|(_, editor)| editor.here).map(|(of, _)| of.clone()).collect();
        for of in here.into_iter().filter(|(key, id)| !holds(id, key)) {
            self.state().editors.remove(&of);
        }
    }

    /// Takes over the editors of `before`, the approvals of this program when it hosted the
    /// folder last: a guest that joins it again in the same run is not asked for again.
    pub fn take_editors(&self, before: &Approvals) {
        let editors = before.state().editors.clone();
        self.state().editors.extend(editors.into_iter().map(|(of, editor)| (of, Approved { here: false, ..editor })));
    }

    /// The readers remembered for the project.
    pub fn remembered_readers(&self) -> Vec<Peer> {
        self.state().readers.values().cloned().collect()
    }

    /// Forgets the reader of the key `key`: it asks again. An error when that cannot be kept: the
    /// next host of the project would let it in, so it stays remembered here too.
    pub fn forget_reader(&self, key: &str) -> io::Result<()> {
        let gone = self.state().readers.remove(key);
        let kept = self.keep.as_ref().map_or(Ok(()), |(dir, file)| change_readers(dir, file, |readers| readers.retain(|r| r.key != key)));
        if let (Err(_), Some(reader)) = (&kept, gone) {
            self.state().readers.insert(key.to_string(), reader);
        }
        kept
    }
}

#[cfg(test)]
mod tests;
