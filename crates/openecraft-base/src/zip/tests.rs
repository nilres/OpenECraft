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
