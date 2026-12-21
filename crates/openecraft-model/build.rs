//! Writes the table of the shipped symbol files that `symbols::shipped` includes: every
//! folder of `library/` with a `symbol/` folder, its `symbol.order.json` and the files in it
//! (roadmap 3.32).

use std::fmt::Write;
use std::path::{Path, PathBuf};

fn sorted(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.expect("library").path()).collect();
    paths.sort();
    paths
}

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("library");
    println!("cargo:rerun-if-changed=library");
    let mut table = String::from("&[\n");
    for folder in sorted(&root).into_iter().filter(|path| path.join("symbol").is_dir()) {
        let standard = folder.file_name().expect("folder").to_string_lossy().to_string();
        let order = folder.join("symbol.order.json");
        let order = if order.is_file() { format!("include_str!({order:?})") } else { "\"[]\"".to_string() };
        writeln!(table, "    ({standard:?}, {order}, &[").unwrap();
        for file in sorted(&folder.join("symbol")) {
            let name = file.file_name().expect("file").to_string_lossy().to_string();
            if let Some(stem) = name.strip_suffix(".json") {
                writeln!(table, "        ({stem:?}, include_str!({file:?})),").unwrap();
            }
        }
        table.push_str("    ]),\n");
    }
    table.push(']');
    let out = Path::new(&std::env::var("OUT_DIR").expect("out dir")).join("symbols.rs");
    std::fs::write(out, table).expect("symbols.rs");
}
