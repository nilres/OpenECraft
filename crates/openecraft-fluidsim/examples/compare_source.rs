//! Writes the content of a file, to compare it: `compare_source <file> <out.json>`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&args[0]).unwrap();
    let src = openecraft_fluidsim::source::source(&bytes, "Test").unwrap();
    std::fs::write(&args[1], serde_json::to_string(&src).unwrap()).unwrap();
}
