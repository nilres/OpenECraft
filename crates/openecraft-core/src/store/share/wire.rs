//! The connection of a guest to the host of a project folder on a network share (ADR 0008),
//! and of a program to the host of a folder on its own computer ([`super::super::local`]):
//! authenticated both ways by the key of the host's session file and sealed, so that only who
//! can read that file joins and no other program poses as the host
//! (`docs/architecture/collaboration.md`, "Security of the connections").
//!
//! The guest opens with [`MAGIC`]; the host answers with a random number and the public half of
//! a key pair of X25519 made for this connection alone; the guest sends its own of both and a
//! proof that it knows the key (a keyed BLAKE3 hash of the transcript: [`MAGIC`], both numbers
//! and both public halves); only then does the host prove the key over the same transcript,
//! so that it answers nobody who does not hold the key with anything keyed by it. The key
//! itself never crosses the network. The key and the random numbers come from the operating
//! system ([`getrandom`]); when it gives none, nothing is hosted and nobody connects. Each
//! direction then gets its own keys, derived from the key, the transcript and the secret both
//! sides agree on with X25519, which neither sends and both forget with the connection: who
//! reads the key of the session file later cannot decrypt what was recorded (forward secrecy),
//! and who holds it cannot read a connection it does not stand in. Then each side proves the
//! key of its user on its computer over the transcript ([`super::peer::Device`]), sealed, so that
//! each learns who is at the other end ([`Sealed::peer`]). a message is a
//! frame of its length and a keyed hash of its number and length, checked before the message
//! is read (memory follows the bytes that arrive), its bytes encrypted with the BLAKE3 output
//! of the message's number as a key stream, and a keyed hash of the number, length and
//! encrypted bytes, checked before anything is passed on. The whole handshake has one deadline.
//! A key in the session file and the device keys instead of the TLS certificate of the ADR
//! (`ring` does not build for the browser that core builds for; `x25519-dalek` and
//! `ed25519-dalek` do): who reads the session file may connect and ask to join, and the host's
//! user approves the computer ([`super::peer::Approvals`]); who stands between a guest and the
//! host with the key of the session file shows other codes on both screens.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// What a guest sends first: the protocol and its version.
pub const MAGIC: &[u8; 12] = b"OECSHARE/4\r\n";
/// The longest message (a transaction that sets whole fields), as on one computer.
pub(crate) const MAX_MESSAGE: usize = 512 << 20;
/// How long the whole handshake may take, on either side: a deadline, not a wait per read,
/// so that a peer that sends a byte now and then is cut off all the same. A few seconds: a guest
/// on the network needs two round trips, and a slow peer holds one of the few places of
/// the host's handshakes ([`super::super::local::MAX_HANDSHAKES`]) no longer than that.
pub(crate) const HANDSHAKE: Duration = Duration::from_secs(3);
/// How long the host waits for the next message of a guest that proved the key: a guest sends
/// one request per connection and waits for its answer. A deadline for the whole message, not a
/// wait per read, with a second more per [`RATE`] bytes of a long one.
pub const IDLE: Duration = Duration::from_secs(60);
/// The bytes per second the rest of a message must come at least, after its length.
const RATE: u64 = 1 << 20;
/// How often a read of the handshake looks whether the host cut the connection off.
const CUT_CHECK: Duration = Duration::from_millis(50);

const HOST_PROOF: &str = "OpenECraft share 2026-12-13 host proof";
const GUEST_PROOF: &str = "OpenECraft share 2026-12-13 guest proof";
const GUEST_CIPHER: &str = "OpenECraft share 2026-12-13 guest to host cipher";
const GUEST_MAC: &str = "OpenECraft share 2026-12-13 guest to host mac";
const HOST_CIPHER: &str = "OpenECraft share 2026-12-13 host to guest cipher";
const HOST_MAC: &str = "OpenECraft share 2026-12-13 host to guest mac";
const TRANSCRIPT: &str = "OpenECraft share 2026-12-13 transcript";
const NAME: &str = "OpenECraft share 2026-12-13 name";
/// The longest proof of a device ([`Identity`]).
const IDENTITY_MAX: usize = 4096;
/// What the proof of the guest's and of the host's device are made for ([`super::peer::Device::prove`]).
const GUEST_DEVICE: &str = "guest";
const HOST_DEVICE: &str = "host";
/// The bytes of the keyed hash of the number and length of a frame.
const HEAD_TAG: usize = 16;

/// The key of a session, written into its session file (hexadecimal); overwritten when it goes.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret([u8; 32]);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Overwrites `bytes` with zeros, also when nothing reads them again.
pub(crate) fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // SAFETY: a valid and aligned byte of `bytes`; volatile, so that the write stays.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
}

impl Secret {
    /// A new key from the random numbers of the operating system; an error when it gives none.
    pub fn random() -> io::Result<Secret> {
        fresh().map(Secret)
    }

    /// The key written as [`Secret::to_hex`]; none for another text.
    pub fn from_hex(text: &str) -> Option<Secret> {
        unhex(text).map(Secret)
    }

    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }

    /// A name of the key that tells nothing of it: what the requests a host of this program
    /// has not answered yet are counted by (`local::Awaited`).
    pub fn name(&self) -> String {
        hex(&blake3::derive_key(NAME, &self.0)[..8])
    }

    /// A keyed hash of `label` and `parts`.
    fn proof(&self, label: &str, parts: &[&[u8]]) -> blake3::Hash {
        let mut h = blake3::Hasher::new_keyed(&blake3::derive_key(label, &self.0));
        for part in parts {
            h.update(part);
        }
        h.finalize()
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The `N` bytes written as [`hex`]; none for another text.
pub(crate) fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != 2 * N || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}

/// 32 random bytes of the operating system; an error when it gives none.
pub(crate) fn fresh() -> io::Result<[u8; 32]> {
    random_from(getrandom::fill)
}

/// 32 bytes of `fill` (the random numbers of the operating system): an error when it fails,
/// never bytes of another source.
fn random_from(fill: impl FnOnce(&mut [u8]) -> Result<(), getrandom::Error>) -> io::Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    fill(&mut bytes).map_err(|e| io::Error::other(format!("the operating system gives no random numbers: {e}")))?;
    Ok(bytes)
}

/// The hash of the handshake the proofs and the keys of a connection are made of: both random
/// numbers and both public halves of the key pairs of the connection.
fn transcript(host: &[u8; 64], guest: &[u8; 64]) -> [u8; 32] {
    let mut h = blake3::Hasher::new_derive_key(TRANSCRIPT);
    h.update(MAGIC);
    h.update(host);
    h.update(guest);
    *h.finalize().as_bytes()
}

/// A key pair of X25519 for one connection: its secret half, and the random number and public
/// half this side sends.
fn exchange() -> io::Result<(x25519_dalek::StaticSecret, [u8; 64])> {
    let mut seed = fresh()?;
    let secret = x25519_dalek::StaticSecret::from(seed);
    wipe(&mut seed);
    let sent = [&fresh()?[..], x25519_dalek::PublicKey::from(&secret).as_bytes()].concat();
    Ok((secret, sent.try_into().map_err(|_| io::Error::other("64 bytes"))?))
}

/// The secret both sides agree on: of this side's secret half and the other's public half (the
/// last 32 bytes of what it sent); an error for a public half that agrees on nothing.
fn agreed(secret: x25519_dalek::StaticSecret, theirs: &[u8; 64]) -> io::Result<[u8; 32]> {
    let public: [u8; 32] = theirs[32..].try_into().map_err(io::Error::other)?;
    let shared = secret.diffie_hellman(&x25519_dalek::PublicKey::from(public));
    if !shared.was_contributory() {
        return Err(refused());
    }
    Ok(*shared.as_bytes())
}

/// The proof of a side's device over the transcript of the connection ([`super::peer::Device`]).
#[derive(serde::Serialize, serde::Deserialize)]
struct Identity {
    key: String,
    user: String,
    computer: String,
    proof: String,
}

/// The keys of one direction and the number of its next message; overwritten when they go.
struct Keys {
    cipher: [u8; 32],
    mac: [u8; 32],
    count: u64,
}

impl Keys {
    fn new(secret: &Secret, cipher: &str, mac: &str, transcript: &[u8; 32], shared: &[u8; 32]) -> Keys {
        let mut material = [&secret.0[..], transcript, shared].concat();
        let keys = Keys { cipher: blake3::derive_key(cipher, &material), mac: blake3::derive_key(mac, &material), count: 0 };
        wipe(&mut material);
        keys
    }

    /// Encrypts or decrypts `bytes` as the message of number `count`.
    fn stream(&self, count: u64, bytes: &mut [u8]) {
        let mut key = blake3::Hasher::new_keyed(&self.cipher);
        key.update(&count.to_le_bytes());
        let mut reader = key.finalize_xof();
        let mut block = [0u8; 4096];
        for chunk in bytes.chunks_mut(block.len()) {
            let stream = &mut block[..chunk.len()];
            reader.fill(stream);
            for (b, k) in chunk.iter_mut().zip(stream.iter()) {
                *b ^= k;
            }
        }
    }

    /// The keyed hash of the number and length of a frame, sent before its message.
    fn head(&self, count: u64, len: u32) -> [u8; HEAD_TAG] {
        let mut h = blake3::Hasher::new_keyed(&self.mac);
        h.update(b"head");
        h.update(&count.to_le_bytes());
        h.update(&len.to_le_bytes());
        let mut head = [0u8; HEAD_TAG];
        head.copy_from_slice(&h.finalize().as_bytes()[..HEAD_TAG]);
        head
    }

    fn tag(&self, count: u64, sealed: &[u8]) -> blake3::Hash {
        let mut h = blake3::Hasher::new_keyed(&self.mac);
        h.update(b"body");
        h.update(&count.to_le_bytes());
        h.update(&(sealed.len() as u64).to_le_bytes());
        h.update(sealed);
        h.finalize()
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        wipe(&mut self.cipher);
        wipe(&mut self.mac);
    }
}

/// Whether `a` and `b` are equal, in a time that does not depend on where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// An authenticated and sealed connection between a guest and the host of a share.
pub struct Sealed {
    stream: TcpStream,
    send: Keys,
    receive: Keys,
    /// Who is at the other end, as its device key proved.
    peer: super::peer::Peer,
}

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "the other side does not know the key of the session file")
}

/// The time left until `limit` from now, by the monotonic clock of std: a socket is no file and
/// has no file system's clock, and the browser, which has no clock of std, has no sockets either.
fn deadline(limit: Duration) -> impl Fn() -> Duration {
    let until = std::time::Instant::now() + limit;
    move || until.saturating_duration_since(std::time::Instant::now())
}

/// Reads all of `buf` from `stream` by the deadline whose time `left` gives: an error when it has not come by then,
/// however it trickles in, or once `cut` is set (on the host; looked at every [`CUT_CHECK`]: a read that
/// waits is not woken by a shutdown of the connection on every system).
fn read_by(stream: &mut TcpStream, buf: &mut [u8], left: &dyn Fn() -> Duration, cut: Option<&AtomicBool>) -> io::Result<()> {
    let mut filled = 0;
    while filled < buf.len() {
        if cut.is_some_and(|cut| cut.load(Ordering::SeqCst)) {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "the handshake was cut off"));
        }
        let left = left();
        if left.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the other side took too long"));
        }
        stream.set_read_timeout(Some(if cut.is_some() { left.min(CUT_CHECK) } else { left }))?;
        match stream.read(&mut buf[filled..]) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(n) => filled += n,
            Err(e) if matches!(e.kind(), io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The guest's side of the handshake on `stream`: [`io::ErrorKind::PermissionDenied`] when the
/// host does not prove that it knows `secret` (another program, an old session file) or
/// refuses the guest's proof (it answers that with bytes that are no proof); a connection the
/// host closed or cut off before (a host that makes room for other handshakes, one that goes)
/// is another error, worth a new try.
pub fn connect(stream: TcpStream, secret: &Secret, device: &super::peer::Device) -> io::Result<Sealed> {
    connect_within(stream, secret, device, HANDSHAKE)
}

fn connect_within(mut stream: TcpStream, secret: &Secret, device: &super::peer::Device, limit: Duration) -> io::Result<Sealed> {
    let left = deadline(limit);
    stream.set_write_timeout(Some(limit))?;
    stream.write_all(MAGIC)?;
    stream.flush()?;
    let mut host = [0u8; 64];
    read_by(&mut stream, &mut host, &left, None)?;
    let (half, guest) = exchange()?;
    let t = transcript(&host, &guest);
    stream.write_all(&[&guest[..], secret.proof(GUEST_PROOF, &[&t]).as_bytes()].concat())?;
    stream.flush()?;
    let mut proof = [0u8; 32];
    read_by(&mut stream, &mut proof, &left, None)?;
    if !same(&proof, secret.proof(HOST_PROOF, &[&t]).as_bytes()) {
        return Err(refused());
    }
    let mut shared = agreed(half, &host)?;
    let mut sealed = Sealed { stream, send: Keys::new(secret, GUEST_CIPHER, GUEST_MAC, &t, &shared), receive: Keys::new(secret, HOST_CIPHER, HOST_MAC, &t, &shared), peer: super::peer::Peer { key: String::new(), user: String::new(), computer: String::new() } };
    wipe(&mut shared);
    sealed.show(device, GUEST_DEVICE, &t)?;
    sealed.peer = sealed.proved(HOST_DEVICE, &t, &left)?;
    sealed.stream.set_read_timeout(Some(IDLE))?;
    sealed.stream.set_write_timeout(Some(IDLE))?;
    Ok(sealed)
}

/// The host's side of the handshake on `stream`: an error, nothing keyed by `secret` sent and
/// nothing passed on, when the guest does not prove that it knows `secret` within [`HANDSHAKE`].
pub fn accept(stream: TcpStream, secret: &Secret, device: &super::peer::Device) -> io::Result<Sealed> {
    accept_within(stream, secret, device, HANDSHAKE, &AtomicBool::new(false))
}

/// [`accept`] that ends as soon as `cut` is set (the host made room for another handshake).
pub(crate) fn accept_unless(stream: TcpStream, secret: &Secret, device: &super::peer::Device, cut: &AtomicBool) -> io::Result<Sealed> {
    accept_within(stream, secret, device, HANDSHAKE, cut)
}

fn accept_within(mut stream: TcpStream, secret: &Secret, device: &super::peer::Device, limit: Duration, cut: &AtomicBool) -> io::Result<Sealed> {
    let left = deadline(limit);
    stream.set_write_timeout(Some(limit))?;
    let mut hello = [0u8; 12];
    read_by(&mut stream, &mut hello, &left, Some(cut))?;
    if &hello != MAGIC {
        return Err(refused());
    }
    let (half, host) = exchange()?;
    stream.write_all(&host)?;
    stream.flush()?;
    let mut answer = [0u8; 96];
    read_by(&mut stream, &mut answer, &left, Some(cut))?;
    let guest: [u8; 64] = answer[..64].try_into().map_err(io::Error::other)?;
    let t = transcript(&host, &guest);
    if !same(&answer[64..], secret.proof(GUEST_PROOF, &[&t]).as_bytes()) {
        // Random bytes where the proof would be: the guest learns that it was refused (not cut
        // off, which it would try again), and nothing keyed by the key.
        _ = fresh().and_then(|noise| stream.write_all(&noise));
        return Err(refused());
    }
    stream.write_all(secret.proof(HOST_PROOF, &[&t]).as_bytes())?;
    stream.flush()?;
    let mut shared = agreed(half, &guest)?;
    let mut sealed = Sealed { stream, send: Keys::new(secret, HOST_CIPHER, HOST_MAC, &t, &shared), receive: Keys::new(secret, GUEST_CIPHER, GUEST_MAC, &t, &shared), peer: super::peer::Peer { key: String::new(), user: String::new(), computer: String::new() } };
    wipe(&mut shared);
    sealed.peer = sealed.proved(GUEST_DEVICE, &t, &left)?;
    sealed.show(device, HOST_DEVICE, &t)?;
    sealed.stream.set_read_timeout(Some(IDLE))?;
    sealed.stream.set_write_timeout(Some(IDLE))?;
    Ok(sealed)
}

impl Sealed {
    /// The connection the messages go over (timeouts).
    pub fn stream(&self) -> &TcpStream {
        &self.stream
    }

    /// Who is at the other end: the device key it proved over this connection and its names.
    pub fn peer(&self) -> &super::peer::Peer {
        &self.peer
    }

    /// Sends the proof of `device` over the transcript `t` as the side `role`.
    fn show(&mut self, device: &super::peer::Device, role: &str, t: &[u8; 32]) -> io::Result<()> {
        let identity = Identity { key: device.public(), user: device.user.clone(), computer: device.computer.clone(), proof: device.prove(role, t) };
        self.send(&serde_json::to_vec(&identity).map_err(io::Error::other)?)
    }

    /// The other side's proof of its device over the transcript `t` as the side `role`, by the
    /// deadline of the handshake: [`io::ErrorKind::PermissionDenied`] when it does not hold.
    fn proved(&mut self, role: &str, t: &[u8; 32], left: &dyn Fn() -> Duration) -> io::Result<super::peer::Peer> {
        let bytes = self.receive_by(IDENTITY_MAX, left(), |_| left())?.ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
        let identity: Identity = serde_json::from_slice(&bytes).map_err(|_| refused())?;
        // One key has one text: it is compared and kept by it.
        let key = super::peer::device_key(&identity.key).ok_or_else(refused)?;
        if !super::peer::proves(&key, role, t, &identity.proof) {
            return Err(refused());
        }
        Ok(super::peer::Peer { key, user: super::peer::clean_name(&identity.user), computer: super::peer::clean_name(&identity.computer) })
    }

    /// Seals and sends `message`.
    pub fn send(&mut self, message: &[u8]) -> io::Result<()> {
        let len = u32::try_from(message.len()).ok().filter(|&n| n as usize <= MAX_MESSAGE).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "message too long"))?;
        let count = self.send.count;
        self.send.count += 1;
        let mut sealed = message.to_vec();
        self.send.stream(count, &mut sealed);
        let tag = self.send.tag(count, &sealed);
        let mut frame = Vec::with_capacity(sealed.len() + 4 + HEAD_TAG + 32);
        frame.extend_from_slice(&len.to_be_bytes());
        frame.extend_from_slice(&self.send.head(count, len));
        frame.extend_from_slice(&sealed);
        frame.extend_from_slice(tag.as_bytes());
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    /// The next message, its length come within the read timeout of the connection.
    pub fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        let wait = self.stream.read_timeout()?.unwrap_or(IDLE);
        self.receive_within(MAX_MESSAGE, wait)
    }

    /// The next message of at most `max` bytes, its length come within `wait`; none when the
    /// other side closed between two. An error for a message whose hashes do not hold (changed
    /// on the way, replayed, of another connection) or that is longer; a length that does not
    /// hold is refused before the message is read. The rest of the message has one deadline:
    /// [`IDLE`], and a second per [`RATE`] bytes, however it trickles in.
    pub(crate) fn receive_within(&mut self, max: usize, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        self.receive_by(max, wait, |len| IDLE + Duration::from_secs(len as u64 / RATE))
    }

    /// [`Sealed::receive_within`] where the rest of a message of `len` bytes has `rest(len)`.
    fn receive_by(&mut self, max: usize, wait: Duration, rest: impl Fn(usize) -> Duration) -> io::Result<Option<Vec<u8>>> {
        let mut head = [0u8; 4 + HEAD_TAG];
        match read_by(&mut self.stream, &mut head, &deadline(wait), None) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
        let changed = || io::Error::new(io::ErrorKind::InvalidData, "a message of the connection was changed");
        let count = self.receive.count;
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        if !same(&head[4..], &self.receive.head(count, len)) {
            return Err(changed());
        }
        let len = len as usize;
        if len > max {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "message too long"));
        }
        let left = deadline(rest(len));
        // Grown as the bytes come, not made room for at once.
        let mut sealed = Vec::new();
        while sealed.len() < len {
            let from = sealed.len();
            sealed.resize(len.min(from + (64 << 10)), 0);
            read_by(&mut self.stream, &mut sealed[from..], &left, None)?;
        }
        let mut tag = [0u8; 32];
        read_by(&mut self.stream, &mut tag, &left, None)?;
        if !same(&tag, self.receive.tag(count, &sealed).as_bytes()) {
            return Err(changed());
        }
        self.receive.count += 1;
        self.receive.stream(count, &mut sealed);
        Ok(Some(sealed))
    }
}

#[cfg(test)]
mod tests;
