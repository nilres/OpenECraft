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
