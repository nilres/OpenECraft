use super::*;
use aes::cipher::BlockCipherEncrypt;
use std::io::Write;

const TEXT: &str = "<?xml version=\"1.0\"?><a b=\"Größe\">some text</a>";

const TAG: [u8; 4] = [6, 0x14, 0, 0];

/// A section whose size field is right for `text`.
fn section(text: &[u8]) -> Vec<u8> {
    let plain = [&TAG[..], text].concat();
    encrypted_section(&plain, plain.len() as u32)
}

fn encrypted_section(plain: &[u8], announced: u32) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(plain).unwrap();
    let mut packed = gz.finish().unwrap();
    let pad = 16 - packed.len() % 16;
    packed.resize(packed.len() + pad, pad as u8);

    let key: Vec<u8> = (0..32u8).map(|i| i * 7 + 3).collect();
    let vector: Vec<u8> = (0..16u8).map(|i| i * 5 + 90).collect();
    let mut out = TAG.to_vec();
    out.extend(announced.to_le_bytes());
    out.extend([32, 16]);
    out.extend(&key);
    out.extend(&vector);
    out.extend([key[0], key[1], vector[0]]);

    let cipher = Aes256::new_from_slice(&key).unwrap();
    let mut previous = vector;
    for chunk in packed.chunks(16) {
        let mixed: Vec<u8> = chunk.iter().zip(&previous).map(|(a, b)| a ^ b).collect();
        let mut block = Array::try_from(&mixed[..]).unwrap();
        cipher.encrypt_block(&mut block);
        previous = block.to_vec();
        out.extend(&previous);
    }
    out
}

fn container(sections: [&[u8]; 3]) -> Vec<u8> {
    let mut out = [&SIGNATURE[..], &[0; 8]].concat();
    let mut offset = 107u32;
    for (i, s) in sections.iter().enumerate() {
        out.extend([1, i as u8, 0]);
        out.extend(offset.to_le_bytes());
        out.extend((s.len() as u32).to_le_bytes());
        out.extend([0; 8]);
        offset += s.len() as u32;
    }
    for i in 3..5u8 {
        out.extend([0, i]);
        out.extend([0; 17]);
    }
    for s in sections {
        out.extend(s);
    }
    out
}

fn sample(main: &[u8]) -> Vec<u8> {
    container([b"clear part", &section(main), &section(b"<second/>")])
}

/// Position of the main section in a file made by `sample`.
const MAIN_AT: usize = 107 + 10;

#[test]
fn the_page_of_a_file_is_read() {
    let file = sample(TEXT.as_bytes());
    assert!(is_container(&file));
    assert_eq!(content(&file).unwrap(), TEXT);
}

#[test]
fn a_missing_inner_tag_is_an_error() {
    let s = encrypted_section(TEXT.as_bytes(), TEXT.len() as u32);
    assert!(content(&container([b"", &s, b""])).is_err());
}

#[test]
fn other_data_is_refused() {
    for data in [&b""[..], b"\x01\x02", b"<?xml version=\"1.0\"?><WS/>"] {
        assert!(!is_container(data));
        assert!(content(data).is_err());
    }
}

#[test]
fn every_truncation_is_an_error() {
    let file = container([b"", &section(TEXT.as_bytes()), b""]);
    for length in 0..file.len() {
        assert!(content(&file[..length]).is_err(), "length {length}");
    }
}

#[test]
fn changed_bytes_never_panic() {
    let file = sample(TEXT.as_bytes());
    for at in 0..file.len() {
        for value in [0, 1, 0x7f, 0xff] {
            let mut damaged = file.clone();
            damaged[at] = value;
            let _ = content(&damaged);
        }
    }
}

#[test]
fn damaged_cipher_text_is_an_error() {
    let file = sample(TEXT.as_bytes());
    let end = file.len() - section(b"<second/>").len();
    for at in MAIN_AT + 61..end {
        let mut damaged = file.clone();
        damaged[at] ^= 0x40;
        assert!(content(&damaged).is_err(), "byte {at}");
    }
}

#[test]
fn wrong_sizes_are_errors() {
    let plain = [&TAG[..], TEXT.as_bytes()].concat();
    for announced in [0, 10, plain.len() as u32 + 1, u32::MAX] {
        let s = encrypted_section(&plain, announced);
        assert!(content(&container([b"", &s, b""])).is_err());
    }
    let s = encrypted_section(&plain, MAX_UNPACKED as u32 + 1);
    assert!(content(&container([b"", &s, b""])).unwrap_err().contains("too large"));
}

#[test]
fn a_huge_offset_is_an_error() {
    let mut file = sample(TEXT.as_bytes());
    file[TABLE + ENTRY + 3..TABLE + ENTRY + 11].fill(0xff);
    assert!(content(&file).is_err());
}

#[test]
fn text_that_is_not_utf8_is_an_error() {
    assert!(content(&sample(&[0xff, 0xfe, 0x41, 0])).is_err());
}
