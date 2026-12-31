//! An address as words: `host=db user=ada password='two words'`.

use std::iter::Peekable;
use std::str::Chars;

use asterion_runtime_database::Problem;

use super::parameters::{self, Parameter};
use super::target::wrong;

/// The parameters of an address of words.
pub(super) fn read(text: &str) -> Result<Vec<Parameter>, Problem> {
    let mut found: Vec<Parameter> = Vec::new();
    let mut rest = text.chars().peekable();
    loop {
        while rest.next_if(|next| next.is_whitespace()).is_some() {}
        if rest.peek().is_none() {
            return Ok(found);
        }
        let mut name = String::new();
        while let Some(next) = rest.next_if(|&next| next != '=' && !next.is_whitespace()) {
            name.push(next);
        }
        while rest.next_if(|next| next.is_whitespace()).is_some() {}
        // What is not known can be the second word of a password, so it is not shown.
        let has_password = found.iter().any(|one| one.name == "password");
        if rest.next_if_eq(&'=').is_none() || (has_password && !parameters::is_known(&name)) {
            let message = "the address has a word that is not the name of a parameter; write a \
                           value with a space in quotes, as in `password='two words'`";
            return Err(wrong(message));
        }
        while rest.next_if(|next| next.is_whitespace()).is_some() {}
        let value = value(&mut rest)?;
        found.push(Parameter::new(&name, value));
    }
}

/// A value, which stands in `'` if it has a space.
fn value(rest: &mut Peekable<Chars<'_>>) -> Result<String, Problem> {
    let is_quoted = rest.next_if_eq(&'\'').is_some();
    let mut value = String::new();
    while let Some(next) = rest.next_if(|next| is_quoted || !next.is_whitespace()) {
        match next {
            '\'' if is_quoted => return Ok(value),
            '\\' => value.extend(rest.next()),
            _ => value.push(next),
        }
    }
    if is_quoted {
        return Err(wrong("a `'` in the address is not closed with another one"));
    }
    Ok(value)
}
