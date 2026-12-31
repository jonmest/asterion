//! Names that are too long. Postgres keeps the first bytes of one and says so in a notice that nobody sees, so two long
//! names that begin in the same way would be the same table.

use asterion_runtime_database::Problem;

use super::lexer::{self, Piece};

/// How many bytes of a name Postgres keeps.
const LONGEST: usize = 63;

/// Refuses a name that is empty or would be cut. `what` says whose it is, as in `the name of a channel`.
pub(crate) fn check_name(what: &str, name: &str) -> Result<(), Problem> {
    let bytes = name.len();
    if (1..=LONGEST).contains(&bytes) {
        return Ok(());
    }
    Err(Problem::BadValue(format!(
        "{what} can have 1 to {LONGEST} bytes, but `{name}` has {bytes}"
    )))
}

/// Refuses a statement in which a name in quotes would be cut, as `Query.identifier` writes one. What the server says
/// of an empty one is clear.
pub(crate) fn check_names(text: &str) -> Result<(), Problem> {
    // Most statements have no such name.
    if !text.contains('"') {
        return Ok(());
    }
    for placed in lexer::pieces(text) {
        let inside = text
            .get(placed.start..placed.end)
            .filter(|_| placed.piece == Piece::Quoted)
            .and_then(|quoted| quoted.strip_prefix('"')?.strip_suffix('"'));
        // Two quotes are one of the name.
        let name = inside.map(|name| name.replace("\"\"", "\""));
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            check_name("a name in Postgres", &name)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_names;

    // [PRG-215]
    #[test]
    fn a_name_that_would_be_cut_is_refused() {
        let fits = "a".repeat(63);
        let quotes = "\"\"".repeat(63);
        for text in [
            format!("select \"{fits}\".\"{fits}\""),
            format!("select \"{quotes}\""),
            format!("select '{fits}b', $${fits}b$$ -- \"{fits}b\""),
            "select \"\"".to_owned(),
        ] {
            assert_eq!(check_names(&text), Ok(()), "{text}");
        }
        for text in [
            format!("select 1 from \"a\".\"{fits}b\""),
            format!("select \"{}\"", "\u{e4}".repeat(32)),
            format!("select \"{quotes}b\""),
        ] {
            assert!(check_names(&text).is_err(), "{text}");
        }
    }
}
