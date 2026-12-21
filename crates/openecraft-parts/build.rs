//! Writes the table of the bundled catalogs that `bundled` includes: every folder of `catalogs/`
//! with a `catalog.json`, and the part files below its `parts/` (plan 3.10, #1071).

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// The part files below `dir`, in the order of their paths; the models beside them left out.
fn part_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.expect("catalogs").path()).collect();
    paths.sort();
    for path in paths {
        let name = path.to_string_lossy();
        if path.is_dir() {
            part_files(&path, out);
        } else if name.ends_with(".json") && !name.ends_with(".mesh.json") {
            out.push(path);
        }
    }
}

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("catalogs");
    println!("cargo:rerun-if-changed=catalogs");
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&root).expect("catalogs").map(|entry| entry.expect("catalogs").path()).filter(|path| path.join("catalog.json").is_file()).collect();
    folders.sort();
    let mut table = String::from("&[\n");
    for folder in folders {
        let id = folder.file_name().expect("folder").to_string_lossy().to_string();
        let mut parts = Vec::new();
        part_files(&folder.join("parts"), &mut parts);
        writeln!(table, "    ({id:?}, include_str!({:?}), &[", folder.join("catalog.json")).unwrap();
        for part in parts {
            writeln!(table, "        include_str!({part:?}),").unwrap();
        }
        table.push_str("    ]),\n");
    }
    table.push(']');
    let out = Path::new(&std::env::var("OUT_DIR").expect("out dir")).join("bundled.rs");
    std::fs::write(out, table).expect("bundled.rs");
}
