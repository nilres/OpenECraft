//! Writes the content of a file, to compare it: `compare_source <file.spl8> <out.json>`.
use openecraft_splan::{file, source};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&args[0]).unwrap();
    let start = std::time::Instant::now();
    let src = source::source(&file::read(&bytes).unwrap(), "Test");
    println!("{:?}", start.elapsed());
    std::fs::write(&args[1], serde_json::to_string(&src).unwrap()).unwrap();
}
