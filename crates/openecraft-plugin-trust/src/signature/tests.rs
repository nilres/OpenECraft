use super::*;
use crate::files::tests::Temp;

/// A key of the tests, made of a number.
pub(crate) fn test_key(n: u8) -> SecretKey {
    SecretKey::new([n; 32])
}

fn signer_of(tmp: &Temp) -> Result<Option<PublicKey>, String> {
    signer(&tmp.0, &Files::read(&tmp.0).unwrap())
}

#[test]
fn a_signature_names_its_key_until_a_file_changes() {
    let tmp = Temp::new("signed");
    assert_eq!(signer_of(&tmp), Ok(None));
    sign(&tmp.0, &test_key(1)).unwrap();
    assert_eq!(signer_of(&tmp), Ok(Some(test_key(1).public())));
    tmp.write("lib/main.txt", "two");
    assert!(signer_of(&tmp).is_err(), "changed");
    tmp.write("lib/main.txt", "one");
    tmp.write("lib/new.txt", "");
    assert!(signer_of(&tmp).is_err(), "added");
    std::fs::remove_file(tmp.0.join("lib/new.txt")).unwrap();
    assert!(signer_of(&tmp).is_ok());
    std::fs::remove_file(tmp.0.join("lib/main.txt")).unwrap();
    assert!(signer_of(&tmp).is_err(), "removed");
}

#[test]
fn a_broken_or_borrowed_signature_is_never_taken_for_a_missing_one() {
    let tmp = Temp::new("broken");
    sign(&tmp.0, &test_key(1)).unwrap();
    let text = std::fs::read_to_string(tmp.0.join(SIGNATURE)).unwrap();
    // The signature of one key under the name of another.
    tmp.write(SIGNATURE, &text.replace(&test_key(1).public().text(), &test_key(2).public().text()));
    assert!(signer_of(&tmp).is_err());
    // The key of order one, for which some checks take any signature.
    let mut weak = [0; 32];
    weak[0] = 1;
    tmp.write(SIGNATURE, &text.replace(&test_key(1).public().text(), &BASE64_STANDARD.encode(weak)));
    assert!(signer_of(&tmp).is_err());
    for broken in ["", "{}", "not json", r#"{ "key": "AAAA", "signature": "AAAA" }"#] {
        tmp.write(SIGNATURE, broken);
        assert!(signer_of(&tmp).is_err(), "{broken}");
    }
    std::fs::remove_file(tmp.0.join(SIGNATURE)).unwrap();
    std::fs::create_dir(tmp.0.join(SIGNATURE)).unwrap();
    assert!(signer_of(&tmp).is_err(), "a folder in its place");
}

#[test]
fn keys_are_read_as_they_are_written() {
    let key = test_key(7);
    assert_eq!(SecretKey::parse(&key.text()).unwrap().public(), key.public());
    assert_eq!(PublicKey::parse(&key.public().text()), Ok(key.public()));
    assert!(SecretKey::parse(&key.public().text()).is_err(), "a public key signs nothing");
    let refused = PublicKey::parse(&key.text()).unwrap_err();
    assert!(PublicKey::parse("").is_err() && !refused.is_empty());
}
