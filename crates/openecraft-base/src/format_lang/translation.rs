//! `translation(value, language)`: a text in one language (`"de"`), from the languages the text itself has
//! (as `lang` reads them) or else from the dictionary of the model ([`Resolve::translation`]). A text
//! without a translation gives a blank, so that a format can ask for it; `lang` gives the text itself there.
//!
//! [`Resolve::translation`]: super::eval::Resolve::translation

use super::eval::{Eval, Res};
use super::functions::{find, function, scan, Function};
use super::regex::never;
use super::value::Value;

pub(super) const FUNCTIONS: &[Function] = &[function("translation", 2, Some(2), scan, never)];

/// Runs `translation`; `None` when the name is another one.
pub(super) fn call(ev: &mut Eval, name: &str, a: &[Value]) -> Option<Res> {
    (name == "translation").then(|| run(ev, a))
}

fn run(ev: &mut Eval, a: &[Value]) -> Res {
    let text = a[0].text();
    if text.trim().is_empty() {
        return Ok(Value::Empty);
    }
    if !openecraft_parts::language_entries(&text).is_empty() {
        return Ok((find("lang").expect("a function of the library").code)(a)?);
    }
    Ok(ev.resolve.translation(&text, a[1].text().trim()).map_or(Value::Empty, Value::Text))
}
