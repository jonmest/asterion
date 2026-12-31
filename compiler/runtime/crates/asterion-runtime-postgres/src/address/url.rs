//! An address as a URL, read as `libpq` reads it: the password ends at the first `@`, and only `%`
//! has a meaning in it.

use asterion_runtime_database::Problem;

use super::parameters::Parameter;
use super::target::{SHAPE, wrong};

/// What a password has to write in another way.
const ESCAPED: &str = "in a password, write `@` as `%40`, `/` as `%2F`, and `%` as `%25`";

/// The parameters of what stands after `postgres://`.
pub(super) fn read(rest: &str) -> Result<Vec<Parameter>, Problem> {
    let mut parameters = Vec::new();
    let end = rest.find(['@', '/']).unwrap_or(rest.len());
    let rest = match rest.split_at_checked(end) {
        Some((who, after)) if after.starts_with('@') => {
            let (user, password) = match who.split_once(':') {
                Some((user, password)) => (user, Some(password)),
                None => (who, None),
            };
            parameters.push(Parameter::new("user", unescaped(user)?));
            if let Some(password) = password {
                parameters.push(Parameter::new("password", unescaped(password)?));
            }
            after.get(1..).unwrap_or("")
        }
        _ => rest,
    };
    // An `@` after the first one, or after a `/`, is one of a password that was not escaped. All
    // that is read then can be a part of it, so no problem below may show it.
    let (places, asked) = rest.split_once('?').unwrap_or((rest, ""));
    if places.contains('@') || (parameters.is_empty() && asked.contains('@')) {
        return Err(wrong(&format!(
            "the address has more than one `@`: {ESCAPED}"
        )));
    }
    let (hosts, name) = places.split_once('/').unwrap_or((places, ""));
    add_hosts(&mut parameters, hosts)?;
    if !name.is_empty() {
        parameters.push(Parameter::new("dbname", unescaped(name)?));
    }
    let pairs = asked.split('&').filter(|pair| !pair.is_empty());
    for pair in pairs {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        parameters.push(Parameter::new(&unescaped(name)?, unescaped(value)?));
    }
    Ok(parameters)
}

/// Reads `one:5432,two`, in which a host can stand in brackets.
fn add_hosts(parameters: &mut Vec<Parameter>, hosts: &str) -> Result<(), Problem> {
    if hosts.is_empty() {
        return Ok(());
    }
    let mut names = Vec::new();
    let mut ports = Vec::new();
    for place in hosts.split(',') {
        let (host, port) = if let Some(inside) = place.strip_prefix('[') {
            let Some((host, port)) = inside.split_once(']') else {
                let message = "the address has a `[` without a `]` after the number of the host";
                return Err(wrong(message));
            };
            (host, port.strip_prefix(':').unwrap_or(port))
        } else {
            place.split_once(':').unwrap_or((place, ""))
        };
        if !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(wrong(&format!(
                "the port in the address is not a number; {SHAPE}, and {ESCAPED}"
            )));
        }
        names.push(unescaped(host)?);
        ports.push(port);
    }
    parameters.push(Parameter::new("host", names.join(",")));
    parameters.push(Parameter::new("port", ports.join(",")));
    Ok(())
}

/// A text with `%40` for `@`.
fn unescaped(text: &str) -> Result<String, Problem> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut parts = text.split('%');
    bytes.extend(parts.next().unwrap_or("").bytes());
    for part in parts {
        let byte = part.get(..2).and_then(|digits| {
            let is_hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
            is_hex.then(|| u8::from_str_radix(digits, 16).ok())?
        });
        let Some(byte) = byte else {
            return Err(wrong(&format!(
                "a `%` in the address has no digits after it: {ESCAPED}"
            )));
        };
        bytes.push(byte);
        bytes.extend(part.bytes().skip(2));
    }
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(text),
        Ok(_) | Err(_) => Err(wrong("the `%` codes in the address are not text in UTF-8")),
    }
}
