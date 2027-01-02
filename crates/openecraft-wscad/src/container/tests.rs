use super::*;
use aes::cipher::BlockModeEncrypt;
use flate2::{write::GzEncoder, Compression};
use std::io::Write;

const PART_START: usize = 120;
const TEXT: &str = "<?xml version=\"1.0\"?><a>Gr\u{fc}n</a>";

/// Builds a file from scratch with made-up key, IV and version bytes.
fn build(inner: &[u8], announced: usize) -> Vec<u8> {
    let key: Vec<u8> = (100..132).collect();
    let iv: Vec<u8> = (200..216).collect();
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(inner).unwrap();
    let cipher = cbc::Encryptor::<aes::Aes256>::new_from_slices(&key, &iv)
        .unwrap()
        .encrypt_padded_vec::<Pkcs7>(&gz.finish().unwrap());

    let mut part = vec![9, 8, 7, 6];
    part.extend(u32::try_from(announced).unwrap().to_le_bytes());
    part.extend([32, 16]);
    part.extend(&key);
    part.extend(&iv);
    part.extend([key[0], key[1], iv[0]]);
    part.extend(cipher);

    let mut file = vec![0; PART_START];
    file[..4].copy_from_slice(&MAGIC);
    file[8] = 103;
    file[31..34].copy_from_slice(&[1, 1, 2]);
    file[34..38].copy_from_slice(&u32::try_from(PART_START).unwrap().to_le_bytes());
    file[38..42].copy_from_slice(&u32::try_from(part.len()).unwrap().to_le_bytes());
    file.extend(part);
    file
}

fn good() -> Vec<u8> {
    let inner = [&[9, 8, 7, 6], TEXT.as_bytes()].concat();
    build(&inner, inner.len())
}

#[test]
fn reads_a_made_up_file() {
    assert!(is_container(&good()));
    assert_eq!(content(&good()).unwrap(), TEXT);
}

#[test]
fn rejects_foreign_data() {
    for data in [&b""[..], b"\x01\x02\x00\x00", &[0; 500], b"<?xml ?>"] {
        assert!(!is_container(data));
        assert!(content(data).is_err());
    }
}

#[test]
fn every_cut_is_an_error() {
    let file = good();
    for end in 0..file.len() {
        assert!(content(&file[..end]).is_err(), "cut at {end}");
    }
}

#[test]
fn no_changed_byte_panics_or_yields_wrong_text() {
    let file = good();
    for at in 0..file.len() {
        for mask in [1, 0x80, 0xff] {
            let mut bad = file.clone();
            bad[at] ^= mask;
            if let Ok(text) = content(&bad) {
                assert_eq!(text, TEXT, "byte {at}");
            }
        }
    }
}

#[test]
fn wrong_or_huge_lengths_are_errors() {
    // A pack bomb that announces little must stop early.
    assert!(content(&build(&vec![0; 20_000_000], 10)).is_err());
    let mut file = good();
    file[PART_START + 4..PART_START + 8].fill(0xff);
    assert!(content(&file).unwrap_err().contains("too large"));
    let mut file = good();
    file[34..42].fill(0xff);
    assert!(content(&file).unwrap_err().contains("beyond the end"));
}

#[test]
fn text_must_be_utf8() {
    let inner = [9, 8, 7, 6, 0xff, 0xfe];
    assert!(content(&build(&inner, inner.len()))
        .unwrap_err()
        .contains("UTF-8"));
}
