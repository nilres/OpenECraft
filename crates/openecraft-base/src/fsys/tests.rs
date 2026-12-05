use super::*;

/// A fresh folder of `fs` for one test: a temporary folder for [`Native`], a path for [`MemoryFs`].
fn folder(fs: &dyn FileSystem, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oec-fsys-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    fs.create_dir_all(&dir).unwrap();
    dir
}

/// The behaviour every implementation shares.
fn contract(fs: &dyn FileSystem, name: &str) {
    let dir = folder(fs, name);
    let a = dir.join("a.json");
    assert!(!fs.exists(&a));
    assert_eq!(fs.read(&a).unwrap_err().kind(), ErrorKind::NotFound);
    fs.write(&a, b"one").unwrap();
    assert_eq!(fs.read(&a).unwrap(), b"one");
    assert!(fs.is_file(&a) && !fs.is_dir(&a) && fs.is_dir(&dir));
    assert_eq!(fs.stat(&a).unwrap().len, 3);

    fs.write(&a, b"three").unwrap();
    assert_eq!(fs.read(&a).unwrap(), b"three", "a write replaces the content");
    assert_eq!(fs.create_new(&a, b"x").unwrap_err().kind(), ErrorKind::AlreadyExists, "create_new never replaces");
    assert_eq!(fs.read(&a).unwrap(), b"three");

    assert!(fs.write(&dir.join("missing").join("b.json"), b"").is_err(), "a write needs its folder");
    let sub = dir.join("pages").join("deep");
    fs.create_dir_all(&sub).unwrap();
    fs.create_dir_all(&sub).unwrap();
    fs.write(&sub.join("p.json"), b"p").unwrap();

    let mut names: Vec<_> = fs.list(&dir).unwrap().into_iter().map(|e| (e.name, e.stat.is_dir)).collect();
    names.sort();
    assert_eq!(names, vec![("a.json".to_string(), false), ("pages".to_string(), true)], "a listing holds the direct entries only");

    let b = dir.join("b.json");
    fs.rename(&a, &b).unwrap();
    assert!(!fs.exists(&a) && fs.read(&b).unwrap() == b"three");
    fs.write(&a, b"new").unwrap();
    fs.rename(&a, &b).unwrap();
    assert_eq!(fs.read(&b).unwrap(), b"new", "a rename replaces the file at its target");

    fs.write_atomic(&b, b"atomic").unwrap();
    assert_eq!(fs.read(&b).unwrap(), b"atomic");
    assert!(!fs.exists(&dir.join("b.json.tmp")));
    assert_eq!(fs.copy(&b, &a).unwrap(), 6);
    assert_eq!(fs.read(&a).unwrap(), b"atomic");
    fs.flush(&a).unwrap();
    fs.flush(&dir).unwrap();

    let moved = dir.join("moved");
    fs.rename(&dir.join("pages"), &moved).unwrap();
    assert_eq!(fs.read(&moved.join("deep").join("p.json")).unwrap(), b"p", "a folder moves with its content");

    assert!(fs.remove_dir(&moved).is_err(), "a folder with files is not removed");
    fs.remove_file(&moved.join("deep").join("p.json")).unwrap();
    fs.remove_dir(&moved.join("deep")).unwrap();
    fs.remove_dir(&moved).unwrap();
    assert!(!fs.exists(&moved));
    assert_eq!(fs.remove_file(&moved).unwrap_err().kind(), ErrorKind::NotFound);
}

fn locks(fs: Fs, name: &str) {
    let dir = folder(&*fs, name);
    let path = dir.join(".lock");
    let lock = Lock::take(&fs, &path, "first").unwrap();
    assert_eq!(Lock::take(&fs, &path, "second").unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert_eq!(Lock::holder(&*fs, &path).as_deref(), Some("first"));
    drop(lock);
    assert!(!fs.exists(&path), "dropping the lock removes its file");
    let _again = Lock::take(&fs, &path, "second").unwrap();
}

#[test]
fn native_keeps_the_contract() {
    contract(&Native, "contract");
    locks(native(), "locks");
}

#[test]
fn memory_keeps_the_contract() {
    contract(&MemoryFs::new(), "contract");
    locks(MemoryFs::shared(), "locks");
}

#[test]
fn memory_times_count_up_with_each_write() {
    let fs = MemoryFs::new();
    fs.write(Path::new("a"), b"1").unwrap();
    let first = fs.stat(Path::new("a")).unwrap().modified;
    fs.write(Path::new("a"), b"2").unwrap();
    assert!(fs.stat(Path::new("a")).unwrap().modified > first);
    assert_eq!(fs.files(), vec![PathBuf::from("a")]);
}
