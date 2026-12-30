//! The length and a checksum of the content of each file: `unpack <file>…`.
fn main() {
    for path in std::env::args().skip(1) {
        let got = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| openecraft_wscad::container::content(&d));
        println!("{}", got.map_or_else(|e| format!("error {e}"), |t| format!("{} {:08x}", t.len(), t.bytes().fold(0u32, |h, b| h.rotate_left(5) ^ u32::from(b)))));
    }
}
