use super::*;

fn files(all: &[(&str, &str)]) -> HashMap<String, Vec<u8>> {
    all.iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec())).collect()
}

#[test]
fn parts_named_again_and_again_are_put_in_to_a_limit() {
    let part = "<element/>";
    let files = files(&[("a.xml", part)]);
    let root = || xml(br#"<project><qetz-part file="a.xml"/><list><qetz-part file="a.xml"/></list></project>"#).unwrap();
    let mut whole = root();
    let mut left = 2 * part.len();
    assert_eq!(put_parts(&mut whole, &files, &mut left), Ok(true));
    assert_eq!((left, whole.children[0].name.as_str(), whole.children[1].children[0].name.as_str()), (0, "element", "element"));
    assert!(put_parts(&mut root(), &files, &mut (2 * part.len() - 1)).unwrap_err().contains("take more than"));
}
