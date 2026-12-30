//! Device tags, cores, colours and texts as the program writes them.

use openecraft_core::parts::natural_cmp;
use std::collections::HashMap;

/// The colours of IEC 60757.
const COLORS: [&str; 14] = ["BK", "BN", "RD", "OG", "YE", "GN", "BU", "VT", "GY", "WH", "PK", "GD", "TQ", "SR"];

/// The function, the location and the rest of a tag.
pub fn split_tag(label: &str) -> (Option<&str>, Option<&str>, &str) {
    let mut rest = label.trim();
    let mut part = |sign: char, end: &[char]| {
        let inner = rest.strip_prefix(sign)?;
        let (part, after) = inner.split_at(inner.find(end).unwrap_or(inner.len()));
        rest = after;
        Some(part)
    };
    let function = part('=', &['+', '-']);
    let location = part('+', &['-']);
    (function, location, rest)
}

/// The whole tag of a device: what its label does not say is that of the folio.
pub fn full_tag(label: &str, plant: &str, place: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        return String::new();
    }
    let (function, location, rest) = split_tag(label);
    let part = |sign: &str, text: &str| if text.is_empty() { String::new() } else { format!("{sign}{text}") };
    part("=", function.unwrap_or(plant)) + &part("+", location.unwrap_or(place)) + &part("-", rest.strip_prefix('-').unwrap_or(rest))
}

/// The tag without function and location.
pub fn own_part(tag: &str) -> &str {
    split_tag(tag).2.trim_start_matches('-')
}

pub fn sorted<'a>(names: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().cloned().collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    names.dedup();
    names
}

/// The names of the cores of a cable by their colours. A colour several cores have gets the number of the core.
pub fn cores(colors: &[String]) -> Vec<String> {
    let names: Vec<String> = colors.iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join("_")).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    names.iter().for_each(|n| *count.entry(n).or_default() += 1);
    let mut out: Vec<String> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let mut own = match name.as_str() {
            "" => format!("?({})", i + 1),
            n if count[n] > 1 => format!("{n}({})", i + 1),
            n => n.to_owned(),
        };
        while out.contains(&own) {
            own.push('\'');
        }
        out.push(own);
    }
    out
}

/// The code of a colour; `None` for a number of a core.
pub fn color_code(text: &str) -> Option<String> {
    let code: String = text.trim().to_uppercase().chars().filter(|c| !matches!(c, '/' | '\'')).collect();
    let pairs = code.is_ascii() && code.len().is_multiple_of(2) && !code.is_empty();
    (pairs && (0..code.len()).step_by(2).all(|i| COLORS.contains(&&code[i..i + 2]))).then_some(code)
}

/// `1,5` as `1.5 mm²`, other texts as they are.
pub fn cross_section(text: &str) -> String {
    let text = text.trim();
    let number = text.replacen(',', ".", 1);
    let plain = number.starts_with(|c: char| c.is_ascii_digit()) && number.ends_with(|c: char| c.is_ascii_digit());
    if plain && number.chars().all(|c| c.is_ascii_digit() || c == '.') && number.matches('.').count() < 2 { format!("{number} mm²") } else { text.into() }
}

/// The text of a rich text field.
pub fn plain(text: &str) -> String {
    if !text.contains('<') || !text.to_lowercase().contains("html") {
        return text.into();
    }
    let lower = text.to_ascii_lowercase();
    let body = lower.find("</head>").map_or(0, |i| i + "</head>".len());
    let mut out = String::new();
    let mut rest = &text[body..];
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else { break };
        let tag = rest[open + 1..open + close].trim().to_ascii_lowercase();
        if tag == "/p" || tag.trim_end_matches('/').trim() == "br" {
            out.push('\n');
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    let decoded = openecraft_core::xml::parse(&format!("<t>{}</t>", out.replace('<', "&lt;"))).map(|e| e.text).unwrap_or(out);
    decoded.trim_matches('\n').replace('\u{a0}', " ")
}

pub fn color(name: &str) -> Option<[u8; 3]> {
    let hex = name.strip_prefix('#').unwrap_or(name);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
        return Some([part(0), part(2), part(4)]);
    }
    Some(match name.to_lowercase().as_str() {
        "white" => [255, 255, 255],
        "red" => [200, 0, 0],
        "blue" => [0, 0, 200],
        "green" => [0, 150, 0],
        "gray" | "grey" => [128, 128, 128],
        "brun" => [139, 69, 19],
        "yellow" => [230, 200, 0],
        "cyan" => [0, 170, 170],
        "magenta" => [200, 0, 200],
        "lightgray" => [200, 200, 200],
        "orange" => [255, 140, 0],
        "purple" => [128, 0, 128],
        "darkgray" => [90, 90, 90],
        _ => return None,
    })
}
