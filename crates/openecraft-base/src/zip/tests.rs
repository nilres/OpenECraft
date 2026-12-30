use super::*;

#[test]
fn zip_bombs_are_refused() {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("zeros.bin", &vec![0u8; 1 << 20]);
    z.add("small.txt", b"x");
    let bytes = z.finish();
    assert!(bytes.len() < 1 << 16, "deflated");
    assert_eq!(read_zip_limited(&bytes, (1 << 20) + 1).unwrap().len(), 2);
    let err = read_zip_limited(&bytes, 1 << 20).unwrap_err();
    assert!(err.contains("more than"), "{err}");
}

#[test]
fn one_entry_is_read_without_unpacking_the_others() {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("zeros.bin", &vec![0u8; 1 << 20]);
    z.add("manifest.json", b"{}");
    let bytes = z.finish();
    assert!(read_zip_limited(&bytes, 1 << 10).is_err());
    assert_eq!(read_zip_where(&bytes, 1 << 10, &|n| n == "manifest.json").unwrap(), [("manifest.json".to_string(), b"{}".to_vec())]);
    assert_eq!(read_entry(&bytes, "manifest.json").unwrap(), Some(b"{}".to_vec()));
    assert_eq!(read_entry(&bytes, "missing.json").unwrap(), None);
}

#[test]
fn sizes_and_places_in_the_zip64_field_are_read() {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("a.txt", b"first");
    z.add("b.txt", b"second");
    let plain = z.finish();
    let end = plain.len() - 22;
    let mut at = u32::from_le_bytes(plain[end + 16..end + 20].try_into().unwrap()) as usize;
    let (start, mut bytes) = (at, plain[..at].to_vec());
    while at < end {
        let word = |i: usize| u32::from_le_bytes(plain[at + i..at + i + 4].try_into().unwrap());
        let name = u16::from_le_bytes([plain[at + 28], plain[at + 29]]) as usize;
        let mut entry = plain[at..at + 46 + name].to_vec();
        let mut field = vec![1, 0, 24, 0];
        for i in [24, 20, 42] {
            field.extend(u64::from(word(i)).to_le_bytes());
            entry[i..i + 4].fill(0xff);
        }
        entry[30..32].copy_from_slice(&(field.len() as u16).to_le_bytes());
        bytes.extend(entry);
        bytes.extend(field);
        at += 46 + name;
    }
    let mut eocd = plain[end..].to_vec();
    let size = (bytes.len() - start) as u32;
    eocd[12..16].copy_from_slice(&size.to_le_bytes());
    bytes.extend(eocd);
    assert_eq!(read_zip(&bytes).unwrap(), read_zip(&plain).unwrap());
    let field = bytes.len() - 22 - 8;
    bytes[field..field + 8].fill(0xff);
    assert!(read_zip(&bytes).is_err(), "a place behind the end");
}
