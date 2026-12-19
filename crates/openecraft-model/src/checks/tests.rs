use super::*;
use crate::model::checks::Accepted;

/// Two pages, a symbol on each: their ids, the page ids first.
fn two_pages() -> (Project, [u64; 4]) {
    let mut prj = Project::default();
    prj.pages.clear();
    let mut ids = [0; 4];
    for i in 0..2 {
        let (page, sym) = (prj.new_id(), prj.new_id());
        let mut pg = Page::new(page, &(i + 1).to_string(), "", PageKind::Schematic);
        pg.symbols.push(SymbolInst { id: sym, sym: "motor3".into(), tag: format!("-M{i}"), ..Default::default() });
        prj.pages.push(pg);
        (ids[i], ids[2 + i]) = (page, sym);
    }
    (prj, ids)
}

fn accepted(prj: &mut Project, keys: &[String]) {
    prj.check_settings.accepted = keys.iter().map(|id| Accepted { id: id.clone(), ..Default::default() }).collect();
}

fn kept(prj: &Project) -> Vec<&str> {
    prj.check_settings.accepted.iter().map(|a| a.id.as_str()).collect()
}

/// The state of a finding goes with the last of its objects; one about an object left, about no
/// object or about objects gone before stays.
#[test]
fn a_finding_state_goes_with_the_last_of_its_objects() {
    let (mut prj, [p1, _, m1, m2]) = two_pages();
    let key = |ids: &str| format!("devices.3f9a1c:0000abcd:{ids}");
    accepted(&mut prj, &[key(&m1.to_string()), key(&format!("{m1}+{m2}")), key("0"), key("999")]);
    let before = prj.clone();
    prj.pages[0].symbols.clear();
    assert_eq!(follow(&mut prj, &before, Some(&[p1])), 1);
    assert_eq!(kept(&prj), [key(&format!("{m1}+{m2}")), key("0"), key("999")], "-M2 is left; no object; gone before");

    let before = prj.clone();
    prj.pages[1].symbols.clear();
    assert_eq!(follow(&mut prj, &before, None), 1, "the last object of the pair");
    assert_eq!(kept(&prj), [key("0"), key("999")]);
}

/// A message about an object on a page and one beside the pages (a plugin's, about an enclosure) stays while the
/// enclosure is there.
#[test]
fn a_finding_state_stays_while_an_object_beside_the_pages_is_left() {
    let (mut prj, [p1, _, m1, _]) = two_pages();
    let enclosure = prj.new_id();
    prj.layout.enclosures.push(crate::model::panel::Enclosure { id: enclosure, ..Default::default() });
    let key = format!("devices.3f9a1c:0000abcd:{m1}+{enclosure}");
    accepted(&mut prj, std::slice::from_ref(&key));
    let before = prj.clone();
    prj.pages[0].symbols.clear();
    assert_eq!(follow(&mut prj, &before, Some(&[p1])), 0);
    assert_eq!(kept(&prj), [key]);
}

/// A step that deletes nothing, or moves an object to another page, keeps every state.
#[test]
fn a_finding_state_stays_while_its_object_exists() {
    let (mut prj, [p1, p2, m1, _]) = two_pages();
    accepted(&mut prj, &[format!("devices.3f9a1c:0000abcd:{m1}")]);
    let before = prj.clone();
    prj.pages[0].symbols[0].tag = "-M9".into();
    assert_eq!(follow(&mut prj, &before, Some(&[p1])), 0);
    let before = prj.clone();
    let moved = prj.pages[0].symbols.remove(0);
    prj.pages[1].symbols.push(moved);
    assert_eq!(follow(&mut prj, &before, Some(&[p1, p2])), 0);
    assert_eq!(follow(&mut prj, &before, Some(&[p1])), 0, "found on the page not compared");
    // A page deleted takes the states of what it held.
    let before = prj.clone();
    prj.pages.remove(1);
    assert_eq!(follow(&mut prj, &before, None), 1);
    assert!(prj.check_settings.accepted.is_empty());
}

/// A message accepted by the key it had before its check named its objects stays accepted and is not stale; following
/// the former keys rewrites it to the new key once, and drops it where the new key is accepted already.
#[test]
fn a_finding_accepted_by_its_former_key_stays_accepted_and_gets_its_new_key() {
    let (mut prj, [p1, _, m1, m2]) = two_pages();
    let found = |id: u64, pin: &str| {
        let mut i = crate::issue!(Severity::Warning, Some((0, id)), "Open connection point {} ({})", format!("-M:{pin}"), "1.A").discriminated(pin).about([p1]);
        i.check = "devices".into();
        i
    };
    let (a, b) = (found(m1, "1"), found(m2, "2"));
    let (former_a, former_b) = (a.former_key().unwrap(), b.former_key().unwrap());
    accepted(&mut prj, &[former_a.clone(), former_b, b.finding_key()]);
    let issues = apply_settings(&prj, vec![a.clone(), b.clone()]);
    assert!(issues.iter().all(|i| i.accepted));
    assert!(stale_accepted(&prj, &issues).is_empty());
    assert_eq!(follow_former_keys(&mut prj, &issues), 3, "rewritten, dropped, the new key marked");
    assert_eq!(kept(&prj), [a.finding_key(), b.finding_key()]);
    assert_eq!(follow_former_keys(&mut prj, &issues), 0, "once");
    assert!(apply_settings(&prj, vec![a.clone(), b]).iter().all(|i| i.accepted));
    assert!(!kept(&prj).contains(&former_a.as_str()));
}

/// A message accepted by a key that names the objects of its finding is written in file format 11, which the
/// builds of format 10 refuse instead of showing it as open again; one accepted by a key of the form before, and
/// a project without accepted messages, stay in the format before. The mark goes through the file.
#[test]
fn a_message_accepted_by_the_key_of_its_objects_is_written_in_format_11() {
    let (mut prj, [p1, _, m1, _]) = two_pages();
    assert_eq!(prj.file_format(), FORMAT);
    let mut keyed = crate::issue!(Severity::Warning, Some((0, m1)), "Open connection point {} ({})", "-M0:1", "1.A").discriminated("1").about([p1]);
    keyed.check = "devices".into();
    let mut plain = crate::issue!(Severity::Warning, Some((0, m1)), "Device {}", "-M0");
    plain.check = "devices".into();
    assert!(plain.former_key().is_none());
    accept(&mut prj, &plain, true, "", "", "");
    assert!(!prj.check_settings.accepted[0].keyed);
    assert_eq!(prj.file_format(), FORMAT, "a key of the form before");

    accept(&mut prj, &keyed, true, "spare", "", "");
    assert!(prj.check_settings.accepted[1].keyed);
    assert_eq!(prj.file_format(), crate::model::NEWEST_FORMAT);
    let json = prj.to_json();
    assert!(json.contains(&format!("\"format\": {},", crate::model::NEWEST_FORMAT.number())));
    let back = Project::from_json(&json).unwrap();
    assert_eq!(back.check_settings.accepted, prj.check_settings.accepted);
    assert_eq!(back.file_format(), crate::model::NEWEST_FORMAT);
    assert!(apply_settings(&back, vec![keyed.clone(), plain.clone()]).iter().all(|i| i.accepted));

    accept(&mut prj, &keyed, false, "", "", "");
    assert_eq!(prj.file_format(), FORMAT, "taken back");
}

/// Following the former keys marks the messages it rewrites, and those accepted by their new key as a fingerprint
/// (the command line): the project then needs format 11.
#[test]
fn following_the_former_keys_marks_them_for_format_11() {
    let (mut prj, [p1, _, m1, m2]) = two_pages();
    let found = |id: u64, pin: &str| {
        let mut i = crate::issue!(Severity::Warning, Some((0, id)), "Open connection point {} ({})", format!("-M:{pin}"), "1.A").discriminated(pin).about([p1]);
        i.check = "devices".into();
        i
    };
    let (a, b) = (found(m1, "1"), found(m2, "2"));
    accepted(&mut prj, &[a.former_key().unwrap(), b.finding_key()]);
    assert_eq!(prj.file_format(), FORMAT, "not known before the checks ran");
    let issues = [a.clone(), b.clone()];
    assert!(former_keys_to_follow(&prj, &issues));
    assert_eq!(follow_former_keys(&mut prj, &issues), 2);
    assert!(prj.check_settings.accepted.iter().all(|x| x.keyed));
    assert_eq!(prj.file_format(), crate::model::NEWEST_FORMAT);
    assert!(!former_keys_to_follow(&prj, &issues));
    assert_eq!(follow_former_keys(&mut prj, &issues), 0, "once");
}
