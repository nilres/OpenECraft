//! Writes the parts and symbols of a package, to compare them: `compare_package <file.wspak> <out.json>`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = openecraft_wscad::package::read(&std::fs::read(&args[0]).unwrap()).unwrap();
    for l in &read.losses {
        println!("{:?} {} {} {}", l.kind, l.text, l.count, l.place);
    }
    std::fs::write(&args[1], serde_json::json!({ "parts": read.parts, "symbols": read.symbols }).to_string()).unwrap();
}
