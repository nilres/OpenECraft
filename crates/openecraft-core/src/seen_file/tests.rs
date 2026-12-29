use super::*;
use crate::error_kind::kind_of;

fn file(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-seen-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Plant.oec");
    std::fs::write(&file, "{\"a\":1}").unwrap();
    (dir, file)
}

fn save(file: &Path, content: &str, seen: Option<&SeenFile>, overwrite: bool) -> Result<Written, String> {
    write(file, content.as_bytes(), seen, overwrite, || Ok(()))
}

#[test]
fn a_file_another_program_changed_is_written_over_only_when_told_and_then_kept() {
    let (dir, file) = file("changed");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    let first = save(&file, "{\"a\":2}", Some(&seen), false).unwrap();
    assert!(first.kept.is_none() && first.note().is_none());
    // Of the same length and time: the content tells.
    let time = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::fs::write(&file, "{\"a\":3}").unwrap();
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
    let mut backed = false;
    let e = write(&file, b"{\"a\":4}", Some(&first.seen), false, || {
        backed = true;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert!(e.contains("Plant.oec") && !backed, "no backup is taken of the file either: {e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":3}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let over = save(&file, "{\"a\":4}", Some(&first.seen), true).unwrap();
    let kept = over.kept.clone().unwrap();
    assert_eq!((std::fs::read_to_string(&kept).unwrap().as_str(), kept.ends_with("Plant.oec.replaced-1")), ("{\"a\":3}", true));
    assert!(over.note().unwrap().contains("Plant.oec.replaced-1"));
    assert_eq!(fsys::replaced_copies(&file), [kept]);
    // The next save knows the file.
    save(&file, "{\"a\":5}", Some(&over.seen), false).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_changed_while_it_is_saved_is_kept_too() {
    let (dir, file) = file("race");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    let meanwhile = || std::fs::write(&file, "{\"theirs\":1}").map_err(|e| e.to_string());
    let e = write(&file, b"{\"a\":2}", Some(&seen), false, meanwhile).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"theirs\":1}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
    let _ = std::fs::remove_dir_all(dir);
}

/// The content of the copies of `file` another program's versions are kept in.
fn copies(file: &Path) -> Vec<String> {
    fsys::replaced_copies(file).iter().map(|copy| std::fs::read_to_string(copy).unwrap()).collect()
}

/// What the other program does, what the copies hold then, and whether the file was gone.
type Case<'a> = (&'a dyn Fn(&Path), &'a [&'a str], bool);

#[test]
fn a_version_written_while_the_one_before_is_kept_is_kept_in_its_place() {
    // What the other program does right after its version `theirs` was kept, then what the copies hold.
    let cases: [Case; 4] = [
        (&|_| (), &["{\"theirs\":1}"], false),
        (&|file| std::fs::write(file, "{\"theirs\":2}").unwrap(), &["{\"theirs\":2}"], false),
        (&|file| std::fs::write(file, "{\"a\":1}").unwrap(), &[], false),
        (&|file| std::fs::remove_file(file).unwrap(), &["{\"theirs\":1}"], true),
    ];
    for (n, (then, left, gone)) in cases.into_iter().enumerate() {
        let (dir, file) = file(&format!("kept-{n}"));
        let seen = SeenFile::of(&file, b"{\"a\":1}");
        std::fs::write(&file, "{\"theirs\":1}").unwrap();
        let mut keeps = 0;
        let keep = |path: &Path, theirs: &[u8]| {
            keeps += 1;
            let copy = fsys::keep_replaced(path, theirs);
            if keeps == 1 {
                then(path);
            }
            copy
        };
        let written = write_keeping(&file, b"{\"a\":2}", Some(&seen), Some(&|_| Ok(())), || Ok(()), keep).unwrap();
        assert_eq!((std::fs::read_to_string(&file).unwrap().as_str(), written.gone), ("{\"a\":2}", gone), "{n}");
        assert_eq!(copies(&file), left, "{n}");
        assert_eq!(written.kept.into_iter().collect::<Vec<_>>(), fsys::replaced_copies(&file), "the one told is the one there: {n}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_newer_version_that_may_not_be_written_over_stays_without_a_copy_of_the_one_before() {
    let (dir, file) = file("judged-again");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    std::fs::write(&file, "{\"theirs\":1}").unwrap();
    let judge = |theirs: &[u8]| if theirs == b"{\"theirs\":1}" { Ok(()) } else { Err("not that one".to_string()) };
    let keep = |path: &Path, theirs: &[u8]| {
        let copy = fsys::keep_replaced(path, theirs);
        std::fs::write(path, "{\"theirs\":2}").unwrap();
        copy
    };
    let e = write_keeping(&file, b"{\"a\":2}", Some(&seen), Some(&judge), || Ok(()), keep).unwrap_err();
    assert_eq!((e.as_str(), std::fs::read_to_string(&file).unwrap().as_str()), ("not that one", "{\"theirs\":2}"));
    // One that never stops writing is not written over either.
    let mut n = 2;
    let keep = |path: &Path, theirs: &[u8]| {
        n += 1;
        let copy = fsys::keep_replaced(path, theirs);
        std::fs::write(path, format!("{{\"theirs\":{n}}}")).unwrap();
        copy
    };
    let e = write_keeping(&file, b"{\"a\":2}", Some(&seen), Some(&|_| Ok(())), || Ok(()), keep).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{{\"theirs\":{n}}}"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_is_gone_or_the_same_or_another_is_written() {
    let (dir, file) = file("gone");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    // Another program made the same change.
    std::fs::write(&file, "{\"a\":2}").unwrap();
    assert!(save(&file, "{\"a\":2}", Some(&seen), false).unwrap().note().is_none());
    std::fs::remove_file(&file).unwrap();
    let again = save(&file, "{\"a\":3}", Some(&seen), false).unwrap();
    assert!(again.gone && again.note().is_some() && file.is_file());
    // Another file the user chose: what is known of the first says nothing about it.
    let other = dir.join("Other.oec");
    std::fs::write(&other, "{\"b\":1}").unwrap();
    assert_eq!(save(&other, "{\"a\":3}", Some(&seen), false).unwrap().seen, SeenFile::of(&other, b"{\"a\":3}"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_is_not_written_over_when_the_other_version_cannot_be_kept() {
    let (dir, file) = file("full");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    std::fs::write(&file, "{\"theirs\":1}").unwrap();
    for n in 1..1000 {
        std::fs::write(dir.join(format!("Plant.oec.replaced-{n}")), "").unwrap();
    }
    assert!(save(&file, "{\"a\":2}", Some(&seen), true).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"theirs\":1}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_changed_or_removed_while_it_is_saved_is_noticed_by_its_content() {
    let (dir, file) = file("same-size");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    // As long as before and with the same time.
    let time = std::fs::metadata(&file).unwrap().modified().unwrap();
    let meanwhile = || {
        std::fs::write(&file, "{\"a\":9}").unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
        Ok(())
    };
    let e = write(&file, b"{\"a\":2}", Some(&seen), false, meanwhile).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":9}");
    // Removed meanwhile: written, and said.
    let seen = SeenFile::of(&file, b"{\"a\":9}");
    let written = write(&file, b"{\"a\":2}", Some(&seen), false, || std::fs::remove_file(&file).map_err(|e| e.to_string())).unwrap();
    assert!(written.gone && written.note().is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":2}");
    let _ = std::fs::remove_dir_all(dir);
}
