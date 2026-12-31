//! Writes an EPLAN project (`.zw1` or `.edb` folder) as the text of its export, to look at what the reader gets:
//! `cargo run --release -p openecraft-eplan-db --example pxf -- <path> <file>`.

use openecraft_eplan_db::{pxf, Files};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (Some(path), Some(file)) = (args.next(), args.next()) else { return Err("give the path of the project and of the file to write".into()) };
    let path = std::path::Path::new(&path);
    let files = if path.is_dir() { Files::from_folder(path)? } else { Files::from_backup(&std::fs::read(path).map_err(|e| e.to_string())?)? };
    std::fs::write(file, pxf::export(&files)?).map_err(|e| e.to_string())
}
