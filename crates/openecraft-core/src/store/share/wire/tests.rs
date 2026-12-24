use super::*;
use super::super::peer::{device, Device, Peer};
use std::net::{Ipv4Addr, TcpListener};

/// A host on loopback that accepts one guest with `secret` and echoes its messages back.
fn echo(secret: Secret) -> (u16, std::thread::JoinHandle<io::Result<usize>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let thread = std::thread::spawn(move || {
        let (stream, _) = listener.accept()?;
        let mut wire = accept(stream, &secret, &device().unwrap())?;
        let mut n = 0;
        while let Some(message) = wire.receive()? {
            wire.send(&message)?;
            n += 1;
        }
        Ok(n)
    });
    (port, thread)
}

#[test]
fn a_guest_with_the_key_talks_to_the_host_and_the_key_never_crosses_the_network() {
    let secret = Secret::random().unwrap();
    assert_eq!(Secret::from_hex(&secret.to_hex()), Some(secret.clone()));
    assert_ne!(Secret::random().unwrap(), secret, "a new key every time");
    let (port, host) = echo(secret.clone());
    let mut wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    for message in [&b"{\"fold\":null}"[..], &[], &vec![7u8; 100_000]] {
        wire.send(message).unwrap();
        assert_eq!(wire.receive().unwrap().as_deref(), Some(message));
    }
    drop(wire);
    assert_eq!(host.join().unwrap().unwrap(), 3);
}

#[test]
fn what_a_guest_sends_holds_neither_the_key_nor_the_message_in_plain() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (host_secret, recorded) = (secret.clone(), std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
    let record = std::sync::Arc::clone(&recorded);
    // A host that records the bytes it reads after the handshake.
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut copy = stream.try_clone().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        wire.send(b"ready").unwrap();
        let mut bytes = Vec::new();
        _ = copy.read_to_end(&mut bytes);
        record.lock().unwrap().extend(bytes);
    });
    let mut wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    assert_eq!(wire.receive().unwrap().as_deref(), Some(&b"ready"[..]));
    wire.send(b"rename_page Main circuit").unwrap();
    drop(wire);
    host.join().unwrap();
    let bytes = recorded.lock().unwrap().clone();
    assert!(!bytes.is_empty());
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(!has(b"Main circuit") && !has(&secret.0) && !has(secret.to_hex().as_bytes()));
}

#[test]
fn a_guest_without_the_key_is_refused_and_a_host_without_it_is_not_believed() {
    let (port, host) = echo(Secret::random().unwrap());
    let wrong = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &Secret::random().unwrap(), &device().unwrap());
    assert_eq!(wrong.err().map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied), "the host's proof does not hold for this key");
    assert!(host.join().unwrap().is_err(), "the host passes nothing on");
    // A guest that skips the proof (an old program speaking the protocol of one computer).
    let (port, host) = echo(Secret::random().unwrap());
    let mut plain = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    plain.write_all(b"{\"v\":1,\"key\":\"0123456789abcdef\",\"request\":\"fold\"}\n").unwrap();
    assert!(host.join().unwrap().is_err());
}

#[test]
fn a_message_changed_on_the_way_is_refused() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        wire.receive()
    });
    let mut wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    // A frame sealed for another number (replayed): its hash does not hold.
    wire.send.count = 5;
    wire.send(b"apply").unwrap();
    assert_eq!(host.join().unwrap().err().map(|e| e.kind()), Some(io::ErrorKind::InvalidData));
}

/// What a peer that never proves the key reads from the host: the host proves nothing to it.
#[test]
fn a_peer_that_does_not_prove_the_key_gets_no_proof_of_the_host() {
    let secret = Secret::random().unwrap();
    let (port, host) = echo(secret.clone());
    let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    peer.write_all(MAGIC).unwrap();
    // Its number, its public half and a proof it cannot make.
    peer.write_all(&[9u8; 96]).unwrap();
    let mut answer = Vec::new();
    _ = peer.read_to_end(&mut answer);
    assert_eq!(answer.len(), 96, "the host's number and public half and bytes in place of its proof");
    let t = transcript(answer[..64].try_into().unwrap(), &[9u8; 64]);
    assert_ne!(&answer[64..], secret.proof(HOST_PROOF, &[&t]).as_bytes(), "nothing keyed by the key");
    assert!(host.join().unwrap().is_err());
}

/// A length changed on the way is refused before the host makes room for it or waits for it.
#[test]
fn a_changed_length_is_refused_before_the_message_is_read() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        wire.stream().set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        wire.receive()
    });
    let wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    // The frame of a message of 512 MiB, of which nothing follows: the connection stays open.
    let mut raw = wire.stream().try_clone().unwrap();
    raw.write_all(&[0x1f, 0xff, 0xff, 0xff]).unwrap();
    raw.write_all(&[0u8; 16]).unwrap();
    let start = std::time::Instant::now();
    let kind = host.join().unwrap().err().map(|e| e.kind());
    assert_eq!(kind, Some(io::ErrorKind::InvalidData));
    assert!(start.elapsed() < Duration::from_secs(2));
    drop(wire);
}

#[test]
fn the_key_and_the_numbers_of_the_handshake_are_the_operating_systems_or_none() {
    assert_eq!(random_from(|bytes| {
        bytes.fill(7);
        Ok(())
    })
    .unwrap(), [7u8; 32], "the bytes of the operating system, nothing mixed in");
    // When it has none, there is no key: nothing is hosted, nobody connects.
    assert!(random_from(|_| Err(getrandom::Error::UNSUPPORTED)).is_err());
    assert_ne!(fresh().unwrap(), fresh().unwrap());
    assert_ne!(Secret::random().unwrap().name(), Secret::random().unwrap().name());
    let secret = Secret::random().unwrap();
    assert!(!secret.to_hex().contains(&secret.name()), "the name tells nothing of the key");
}

#[test]
fn a_peer_that_trickles_the_handshake_is_cut_off_at_its_deadline() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let start = std::time::Instant::now();
        let accepted = accept_within(stream, &Secret::random().unwrap(), &device().unwrap(), Duration::from_millis(400), &AtomicBool::new(false));
        (accepted.err().map(|e| e.kind()), start.elapsed())
    });
    let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    // A byte of the hello every 100 ms: each read is quick, the whole would take 1.2 s.
    for byte in MAGIC {
        if peer.write_all(&[*byte]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let (kind, took) = host.join().unwrap();
    assert_eq!(kind, Some(io::ErrorKind::TimedOut));
    assert!(took < Duration::from_millis(900), "{took:?}");
}

#[test]
fn a_guest_of_the_first_version_is_refused() {
    let (port, host) = echo(Secret::random().unwrap());
    let mut old = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    old.write_all(&[&b"OECSHARE/1\r\n"[..], &[1u8; 32]].concat()).unwrap();
    assert_eq!(host.join().unwrap().err().map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied));
}

#[test]
fn a_host_that_cuts_the_handshake_off_is_no_refusal() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // A host that makes room for other handshakes: it closes this one after its number.
    let host = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut hello = [0u8; 12];
        stream.read_exact(&mut hello).unwrap();
        stream.write_all(&[5u8; 64]).unwrap();
        _ = stream.shutdown(std::net::Shutdown::Both);
    });
    let cut = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &Secret::random().unwrap(), &device().unwrap());
    host.join().unwrap();
    let kind = cut.err().map(|e| e.kind());
    assert!(kind.is_some() && kind != Some(io::ErrorKind::PermissionDenied), "{kind:?}: the guest tries again");
}

#[test]
fn a_message_longer_than_the_host_takes_is_refused_and_one_that_trickles_is_cut_off_at_its_deadline() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        let short = wire.receive_within(16, Duration::from_secs(3)).map_err(|e| e.kind());
        let (stream, _) = listener.accept().unwrap();
        let mut wire = accept(stream, &host_secret, &device().unwrap()).unwrap();
        let start = std::time::Instant::now();
        let slow = wire.receive_by(MAX_MESSAGE, Duration::from_secs(3), |_| Duration::from_millis(300)).map_err(|e| e.kind());
        (short, slow, start.elapsed())
    });
    let mut long = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    long.send(&[1u8; 17]).unwrap();
    // A message whose bytes come one at a time, each within a wait per read of old.
    let trickle = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &device().unwrap()).unwrap();
    let len = 64u32;
    let sealed = [&len.to_be_bytes()[..], &trickle.send.head(trickle.send.count, len)].concat();
    let mut raw = trickle.stream().try_clone().unwrap();
    raw.write_all(&sealed).unwrap();
    for _ in 0..10 {
        if raw.write_all(&[0u8]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let (short, slow, took) = host.join().unwrap();
    assert_eq!(short.err(), Some(io::ErrorKind::InvalidData), "longer than it takes: refused before it is read");
    assert_eq!(slow.err(), Some(io::ErrorKind::TimedOut));
    assert!(took < Duration::from_millis(900), "cut off at the deadline of the message: {took:?}");
    drop((long, trickle));
}

#[test]
fn the_keys_of_a_connection_are_overwritten_when_they_go() {
    let mut bytes = [9u8; 40];
    wipe(&mut bytes);
    assert_eq!(bytes, [0u8; 40]);
    let mut keys = std::mem::ManuallyDrop::new(Keys::new(&Secret::random().unwrap(), GUEST_CIPHER, GUEST_MAC, &[1u8; 32], &[2u8; 32]));
    assert_ne!(keys.cipher, [0u8; 32]);
    // SAFETY: dropped once here; only its bytes, which stay in place, are read after.
    unsafe { std::mem::ManuallyDrop::drop(&mut keys) };
    assert_eq!((keys.cipher, keys.mac), ([0u8; 32], [0u8; 32]));
}

#[test]
fn each_side_learns_the_device_key_the_other_proved_and_a_connection_is_keyed_by_its_own_exchange() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_device = Device::generate("ann", "PC-1").unwrap();
    let host_key = host_device.public();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let wire = accept(stream, &host_secret, &host_device).unwrap();
        wire.peer().clone()
    });
    let guest = Device::generate("bob", "PC-2").unwrap();
    let wire = connect(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(), &secret, &guest).unwrap();
    assert_eq!(*wire.peer(), Peer { key: host_key, user: "ann".into(), computer: "PC-1".into() }, "the guest knows the host");
    assert_eq!(host.join().unwrap(), guest.peer(), "and the host the guest");
    // Of the same key of the session and the same transcript, another exchange gives other keys:
    // who recorded a connection and reads the key later cannot decrypt it.
    let t = [7u8; 32];
    let (a, b) = (Keys::new(&secret, GUEST_CIPHER, GUEST_MAC, &t, &[1u8; 32]), Keys::new(&secret, GUEST_CIPHER, GUEST_MAC, &t, &[2u8; 32]));
    assert_ne!((a.cipher, a.mac), (b.cipher, b.mac));
    // A public half that agrees on nothing (all zeros) is refused.
    let (half, _) = exchange().unwrap();
    assert_eq!(agreed(half, &[0u8; 64]).err().map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied));
}

#[test]
fn a_proof_of_a_device_made_for_another_connection_is_refused() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let host_secret = secret.clone();
    let host = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        accept(stream, &host_secret, &device().unwrap()).err().map(|e| e.kind())
    });
    // A guest that holds the key of the session replays the proof of a device it saw elsewhere.
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.write_all(MAGIC).unwrap();
    let mut hello = [0u8; 64];
    stream.read_exact(&mut hello).unwrap();
    let (half, guest) = exchange().unwrap();
    let t = transcript(&hello, &guest);
    stream.write_all(&[&guest[..], secret.proof(GUEST_PROOF, &[&t]).as_bytes()].concat()).unwrap();
    let mut proof = [0u8; 32];
    stream.read_exact(&mut proof).unwrap();
    let shared = agreed(half, &hello).unwrap();
    let mut sealed = Sealed { stream, send: Keys::new(&secret, GUEST_CIPHER, GUEST_MAC, &t, &shared), receive: Keys::new(&secret, HOST_CIPHER, HOST_MAC, &t, &shared), peer: device().unwrap().peer() };
    let stolen = Device::generate("bob", "PC-2").unwrap();
    sealed.show(&stolen, GUEST_DEVICE, &[3u8; 32]).unwrap();
    assert_eq!(host.join().unwrap(), Some(io::ErrorKind::PermissionDenied));
}

/// What a guest shows for its device is taken as one text for one key, and its names without what misleads.
#[test]
fn the_key_and_the_names_of_the_other_side_are_taken_in_one_plain_form() {
    let secret = Secret::random().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let guest = Device::generate(&format!("ann\u{202e}\n{}", "x".repeat(200)), "PC\u{200b}-1").unwrap();
    let (key, t, shared) = (guest.public(), [7u8; 32], [1u8; 32]);
    let showing = secret.clone();
    let sending = std::thread::spawn(move || {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let mut sealed = Sealed { stream, send: Keys::new(&showing, GUEST_CIPHER, GUEST_MAC, &t, &shared), receive: Keys::new(&showing, HOST_CIPHER, HOST_MAC, &t, &shared), peer: device().unwrap().peer() };
        let identity = Identity { key: guest.public().to_uppercase(), user: guest.user.clone(), computer: guest.computer.clone(), proof: guest.prove(GUEST_DEVICE, &t) };
        sealed.send(&serde_json::to_vec(&identity).unwrap()).unwrap();
        sealed
    });
    let (stream, _) = listener.accept().unwrap();
    let mut sealed = Sealed { stream, send: Keys::new(&secret, HOST_CIPHER, HOST_MAC, &t, &shared), receive: Keys::new(&secret, GUEST_CIPHER, GUEST_MAC, &t, &shared), peer: device().unwrap().peer() };
    let peer = sealed.proved(GUEST_DEVICE, &t, &|| Duration::from_secs(5)).unwrap();
    assert_eq!(peer, Peer { key, user: format!("ann{}", "x".repeat(61)), computer: "PC-1".into() });
    drop(sending.join().unwrap());
}
