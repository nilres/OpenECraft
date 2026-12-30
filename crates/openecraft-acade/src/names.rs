//! What the names of attributes, layers, wire types and PLC addresses say.

fn is_word(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// `X4TERM01`: the direction the wire comes from and the number of the connection point.
pub fn connection_point(tag: &str) -> Option<(u8, &str)> {
    let rest = tag.strip_prefix('X')?;
    let direction = rest.chars().next().filter(|c| matches!(c, '0' | '1' | '2' | '4' | '8'))?;
    // `X4TERMDESC01` is the place of a description.
    let number = rest[1..].strip_prefix("TERM").filter(|n| is_word(n) && !n.starts_with("DESC"))?;
    Some((direction as u8 - b'0', number))
}

/// `TERM01`: the name of a connection point or the number of a terminal.
pub fn point_name(tag: &str) -> bool {
    tag.strip_prefix("TERM").is_some_and(|n| is_word(n) && !n.starts_with("DESC"))
}

/// `CAT01`, `MFG01` or `QTY01`: further parts of a symbol.
pub fn further_part(tag: &str) -> bool {
    ["CAT", "MFG", "QTY"].iter().any(|p| tag.strip_prefix(p).is_some_and(|n| (1..=2).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())))
}

/// `TAGA03`: the channel `03` of a PLC module.
pub fn channel(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix("TAG")?;
    let number = rest.strip_prefix(|c: char| c.is_ascii_uppercase())?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(number)
}

/// Attributes the program keeps for itself, not shown as texts.
pub fn internal(tag: &str) -> bool {
    const NAMES: [&str; 19] = ["LINKTERM", "STRIPSEQ", "FAMILY", "WDTAGALT", "TAGSTRIP", "WIRENOF", "WIRECOPY", "COMMON", "CONTACT", "NO", "NC", "ASSYCODE", "MFG", "CAT", "CATDESC", "PLC_STYLE", "TAG1", "TAG1F", "TAG2"];
    let digit_after = |p: char| tag.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    NAMES.contains(&tag) || tag == "SIGCODE" || digit_after('X') || (digit_after('W') && tag.ends_with("USER") && tag.len() == 6) || tag.starts_with("XREF") || tag.starts_with("WD_") || point_name(tag)
}

/// Whether a block shows settings, a ladder, a wire number or a junction only.
pub fn is_drawing_aid(block: &str) -> bool {
    matches!(block, "WD_M" | "WD_PNLM") || ["WD_LADDER", "WD_WNH", "WD_WNV", "WDDOT"].iter().any(|p| block.starts_with(p))
}

/// A name against a pattern with `*` and `?`.
pub fn fits(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut k, mut star) = (0, 0, None);
    while k < n.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, k));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == n[k]) {
            i += 1;
            k += 1;
        } else if let Some((s, from)) = star {
            i = s + 1;
            k = from + 1;
            star = Some((s, from + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// `RED_2.5MM^2`, `BLK_14AWG`: the colour and the cross section of the wire type a layer is named after.
pub fn wire_type(layer: &str) -> Option<(String, String)> {
    let layer = layer.trim().to_uppercase();
    let (color, size) = layer.split_once('_')?;
    if !(2..=8).contains(&color.len()) || !color.starts_with(|c: char| c.is_ascii_uppercase()) || !color.chars().all(|c| c.is_ascii_uppercase() || c == '/') {
        return None;
    }
    let end = size.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')?;
    let number = size[..end].replace(',', ".");
    number.parse::<f64>().ok().filter(|_| number.starts_with(|c: char| c.is_ascii_digit()) && number.ends_with(|c: char| c.is_ascii_digit()))?;
    let unit = match size[end..].trim_start() {
        "MM^2" | "MM2" | "MM²" => "mm²",
        "AWG" => "AWG",
        _ => return None,
    };
    let color = match color {
        "BLK" => "BK",
        "BLU" => "BU",
        "BRN" => "BN",
        "GRN" => "GN",
        "GRY" => "GY",
        "ORG" => "OG",
        "PNK" => "PK",
        "RED" => "RD",
        "VIO" => "VT",
        "WHT" => "WH",
        "YEL" => "YE",
        "GRN/YEL" | "GRNYEL" => "GNYE",
        other => other,
    };
    Some((color.to_owned(), format!("{number} {unit}")))
}

/// Whether a PLC address is an input, and whether it is an analog one. What is not certain stays open: `A1`
/// is an output here and an input there.
pub fn direction(address: &str) -> (Option<bool>, bool) {
    let a = address.trim().trim_start_matches('%').to_uppercase();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(two) = a.get(..2) {
        let rest = &a[2..];
        let numbered = rest.strip_prefix([' ', ':', '.', '_', '/', '-', '\t']).unwrap_or(rest).starts_with(|c: char| c.is_ascii_digit());
        let known = match two {
            "AI" | "AE" => Some((true, true)),
            "AQ" | "AO" | "AA" => Some((false, true)),
            "DI" | "DE" => Some((true, false)),
            "DQ" | "DO" | "DA" => Some((false, false)),
            _ => None,
        };
        if let Some((input, analog)) = known.filter(|_| numbered) {
            return (Some(input), analog);
        }
    }
    let area = |s: &str| match s.chars().next() {
        Some('I' | 'E') => Some(true),
        Some('Q' | 'A') => Some(false),
        _ => None,
    };
    let word = a.strip_prefix('P').unwrap_or(&a);
    if let Some(input) = area(word) {
        if word[1..].strip_prefix(['W', 'D']).is_some_and(|n| digits(n.strip_prefix(' ').unwrap_or(n))) {
            return (Some(input), true);
        }
    }
    if let Some(input) = area(&a) {
        if a[1..].strip_prefix(' ').unwrap_or(&a[1..]).split_once('.').is_some_and(|(byte, bit)| digits(byte) && digits(bit)) {
            return (Some(input), false);
        }
    }
    (None, false)
}

/// Order numbers in a text, such as `6ES7521-1BL00-0AB0`.
pub fn order_numbers(text: &str) -> impl Iterator<Item = &str> {
    let shape = |s: &str, from: usize, to: usize| (from..=to).contains(&s.len()) && s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    text.split(|c: char| !c.is_alphanumeric() && c != '-').filter(move |word| {
        let parts: Vec<&str> = word.split('-').collect();
        let first = parts[0];
        let letters = first.chars().skip(1).take_while(char::is_ascii_uppercase).count();
        let digits = first.chars().skip(1 + letters).filter(char::is_ascii_digit).count();
        first.starts_with(|c: char| c.is_ascii_digit()) && (2..=3).contains(&letters) && (3..=4).contains(&digits) && first.chars().count() == 1 + letters + digits
            && match parts[1..] {
                [a] => shape(a, 3, 6),
                [a, b] => shape(a, 3, 6) && shape(b, 4, 5),
                _ => false,
            }
    })
}
