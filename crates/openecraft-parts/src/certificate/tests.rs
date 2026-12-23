use super::*;

#[test]
fn short_code_is_the_first_twelve_bytes() {
    assert_eq!(short_code("AB:12:CD:34:EF:56:78:90:11:22:33:44:55"), "AB12-CD34-EF56-7890-1122-3344");
    assert_eq!(fingerprint(&[0xab, 0x01]), "AB:01");
    assert_eq!(fingerprint(&[0; 32]).len(), 32 * 3 - 1);
}

#[test]
fn a_code_matches_its_fingerprint_only() {
    let f = "AB:12:CD:34:EF:56:78:90:11:22:33:44:55";
    assert!(matches("AB12-CD34-EF56-7890-1122-3344", f));
    assert!(matches("ab12cd34ef56789011223344", f));
    assert!(matches(f, f));
    assert!(!matches("AB12-CD34-EF56-7890-1122-3345", f));
    assert!(!matches("AB12-CD34-EF56-7890-1122", f), "too short to tell certificates apart");
    assert!(!matches("", f));
}
