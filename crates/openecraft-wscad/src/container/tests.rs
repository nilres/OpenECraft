use super::*;
use aes::cipher::BlockCipherEncrypt;
use std::io::Write;

/// A file with one content section that holds `xml`.
fn file(xml: &str) -> Vec<u8> {
    let (key, iv) = ([7u8; 16], [9u8; 16]);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&[1, 0, 0, 0]).unwrap();
    gz.write_all(xml.as_bytes()).unwrap();
    let mut plain = gz.finish().unwrap();
    let pad = 16 - plain.len() % 16;
    plain.extend(std::iter::repeat_n(pad as u8, pad));
    let cipher = aes::Aes128::new_from_slice(&key).unwrap();
    let mut before = iv.to_vec();
    let mut section = vec![1, 0, 0, 0, 0, 0, 0, 0, 16, 16];
    section.extend([key, iv].concat());
    section.extend([0; 3]);
    for block in plain.chunks_exact_mut(16) {
        block.iter_mut().zip(&before).for_each(|(b, x)| *b ^= x);
        cipher.encrypt_block((&mut *block).try_into().unwrap());
        before = block.to_vec();
        section.extend_from_slice(block);
    }
    let mut out = [&SIGNATURE[..], &[0; 8]].concat();
    let at = (ENTRIES + 5 * ENTRY) as u32;
    out.extend([1, 0, CONTENT]);
    out.extend(at.to_le_bytes());
    out.extend((section.len() as u32).to_le_bytes());
    out.resize(at as usize, 0);
    out.extend(section);
    out
}

#[test]
fn the_content_of_a_file_is_unpacked() {
    let xml = "<WS><File Name=\"Übersicht\"/></WS>".repeat(9);
    let data = file(&xml);
    assert_eq!(content(&data).unwrap(), xml);
    assert_eq!(section(&data, INFO).unwrap(), None);
}

#[test]
fn a_damaged_file_is_an_error() {
    let data = file("<WS/>");
    assert!(!is_container(b"PK\x03\x04") && content(b"").is_err());
    for cut in [20, 60, 107, 115, 140, data.len() - 1] {
        assert!(content(&data[..cut]).is_err(), "cut at {cut}");
    }
    let mut wrong = data.clone();
    wrong[ENTRIES + 7..ENTRIES + 11].fill(0xff);
    assert!(content(&wrong).is_err());
    let mut other_key = data;
    other_key[ENTRIES + 5 * ENTRY + 10] ^= 1;
    assert!(content(&other_key).is_err());
}
