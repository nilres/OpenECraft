//! Text helpers.

/// Comparison that orders "-K2" before "-K10".
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    /// The digits or the other characters `s` starts with, whether they are digits, and what follows them. A digit
    /// is one byte, so both ends are between characters.
    fn chunk(s: &str) -> Option<(bool, &str, &str)> {
        let digits = s.as_bytes().first()?.is_ascii_digit();
        let end = s.bytes().position(|b| b.is_ascii_digit() != digits).unwrap_or(s.len());
        Some((digits, &s[..end], &s[end..]))
    }
    // Sorting calls this for every pair it compares, so it copies nothing.
    let (mut a, mut b) = (a, b);
    loop {
        let (x, y) = match (chunk(a), chunk(b)) {
            (Some(x), Some(y)) => (x, y),
            (x, y) => return x.is_some().cmp(&y.is_some()),
        };
        let number = |s: &str| s.parse::<u64>().unwrap_or(0);
        let by_value = if x.0 && y.0 { number(x.1).cmp(&number(y.1)) } else { std::cmp::Ordering::Equal };
        let ord = by_value.then_with(|| x.1.cmp(y.1));
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
        (a, b) = (x.2, y.2);
    }
}

/// A text split once for [`natural_cmp`]: sorting many texts by these keys gives the
/// same order without splitting both texts again for every comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NaturalKey(Vec<(bool, u64, String)>);

impl NaturalKey {
    pub fn new(s: &str) -> NaturalKey {
        let mut out: Vec<(bool, u64, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((ld, _, buf)) if *ld == d => buf.push(c),
                _ => out.push((d, 0, c.to_string())),
            }
        }
        for chunk in &mut out {
            if chunk.0 {
                chunk.1 = chunk.2.parse().unwrap_or(0);
            }
        }
        NaturalKey(out)
    }
}

impl Ord for NaturalKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        for (x, y) in self.0.iter().zip(other.0.iter()) {
            let ord = if x.0 && y.0 { x.1.cmp(&y.1).then_with(|| x.2.cmp(&y.2)) } else { x.2.cmp(&y.2) };
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        self.0.len().cmp(&other.0.len())
    }
}

impl PartialOrd for NaturalKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// `text` matches `pattern` with `*` (any text) and `?` (one character), case-sensitive.
/// Runs in time `pattern × text` without recursion, so long texts and many `*` stay
/// cheap (the servers match names of requests against the patterns of grants).
pub fn wildcard(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    // The last `*` and where in the text its match ends for now.
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ti));
                pi += 1;
            }
            Some(c) if *c == '?' || *c == t[ti] => {
                pi += 1;
                ti += 1;
            }
            _ => match star {
                // The `*` takes one more character.
                Some((sp, st)) => {
                    star = Some((sp, st + 1));
                    pi = sp + 1;
                    ti = st + 1;
                }
                None => return false,
            },
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Date `YYYY-MM-DD` (UTC) of a Unix time.
pub fn date_from_unix(secs: u64) -> String {
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Date and time `YYYY-MM-DD HH:MM` (UTC) of a Unix time.
pub fn date_time_from_unix(secs: u64) -> String {
    let day = secs % 86_400;
    format!("{} {:02}:{:02}", date_from_unix(secs), day / 3600, day % 3600 / 60)
}

/// Unix time of an ISO 8601 date or date and time (`2026-10-23`,
/// `2026-10-23T08:30:00+02:00`); the time zone is ignored. `None` if it is no date.
pub fn unix_from_date(text: &str) -> Option<u64> {
    let text = text.trim();
    let date = text.get(..10)?;
    let num = |s: &str| s.parse::<i64>().ok();
    let (y, m, d) = (num(date.get(..4)?)?, num(date.get(5..7)?)?, num(date.get(8..10)?)?);
    if date.as_bytes()[4] != b'-' || date.as_bytes()[7] != b'-' || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let time = text.get(11..19).and_then(|t| Some(num(t.get(..2)?)? * 3600 + num(t.get(3..5)?)? * 60 + num(t.get(6..8)?)?)).unwrap_or(0);
    // Days since 1970-01-01 of a civil date (H. Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + time).ok()
}

#[cfg(test)]
mod tests;
