//! Texts that write steps, such as `path"/orders/${id}"`, cut at each `/` (EXP-68).

/// A step of such a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// A text that is the same each time.
    Fixed(String),
    /// What is in a `${ }`, by its position among them.
    Value(usize),
}

/// Why a text writes no steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoSteps {
    /// It does not begin with `/`.
    Start,
    /// It ends with `/`.
    End,
    /// There is nothing between two `/`.
    Empty,
    /// It has a step that leads elsewhere, `.` or `..`.
    Leads(String),
    /// It has the character that ends a path in an address.
    Beyond(char),
    /// There is something else in the step of this `${ }`.
    Part(usize),
}

/// Cuts a text at each `/`. `fragments` are the pieces around each `${ }`.
///
/// # Errors
///
/// The first thing that is wrong with the text.
pub fn steps_of<T: AsRef<str>>(fragments: &[T]) -> Result<Vec<Step>, NoSteps> {
    let mut steps = Vec::new();
    // `None` before the first `/`, and otherwise what came since the last one.
    let mut open: Option<Option<Step>> = None;
    for (index, fragment) in fragments.iter().enumerate() {
        if let Some(value) = index.checked_sub(1) {
            match &mut open {
                None => return Err(NoSteps::Start),
                Some(step @ None) => *step = Some(Step::Value(value)),
                Some(Some(_)) => return Err(NoSteps::Part(value)),
            }
        }
        for (position, piece) in fragment.as_ref().split('/').enumerate() {
            if position > 0 {
                match open.replace(None) {
                    None => {}
                    Some(None) => return Err(NoSteps::Empty),
                    Some(Some(step)) => steps.push(step),
                }
            }
            if piece.is_empty() {
                continue;
            }
            if let Some(end) = piece.chars().find(|ch| matches!(ch, '?' | '#')) {
                return Err(NoSteps::Beyond(end));
            }
            if matches!(piece, "." | "..") {
                return Err(NoSteps::Leads(piece.to_owned()));
            }
            match &mut open {
                None => return Err(NoSteps::Start),
                Some(step @ None) => *step = Some(Step::Fixed(piece.to_owned())),
                Some(Some(Step::Value(value))) => return Err(NoSteps::Part(*value)),
                Some(Some(Step::Fixed(_))) => {}
            }
        }
    }
    match open {
        None => Err(NoSteps::Start),
        Some(Some(step)) => {
            steps.push(step);
            Ok(steps)
        }
        Some(None) if steps.is_empty() => Ok(steps),
        Some(None) => Err(NoSteps::End),
    }
}

/// The name in a fixed step that another language would read as one: `:id`, `*rest`, `$id`, `{id}`, and `<id>`.
#[must_use]
pub fn foreign_name(step: &str) -> Option<&str> {
    let inside = |start, end| step.strip_prefix(start)?.strip_suffix(end);
    let name = step
        .strip_prefix([':', '*', '$'])
        .or_else(|| inside('{', '}'))
        .or_else(|| inside('<', '>'))?;
    let mut letters = name.chars();
    let is_name = letters
        .next()
        .is_some_and(|ch| ch.is_ascii_lowercase() || ch == '_')
        && letters.all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    is_name.then_some(name)
}

/// The first `%` code in a fixed step, such as `%20`.
#[must_use]
pub fn code_in(step: &str) -> Option<&str> {
    step.match_indices('%').find_map(|(at, _)| {
        let code = step.get(at..at.checked_add(3)?)?;
        let digits = code.strip_prefix('%')?;
        digits
            .chars()
            .all(|ch| ch.is_ascii_hexdigit())
            .then_some(code)
    })
}

#[cfg(test)]
mod tests {
    use super::{NoSteps, Step, code_in, foreign_name, steps_of};

    fn fixed(text: &str) -> Step {
        Step::Fixed(text.to_owned())
    }

    // [EXP-68]
    #[test]
    fn a_text_is_cut_at_each_slash() {
        assert_eq!(steps_of(&["/"]), Ok(vec![]));
        assert_eq!(
            steps_of(&["/orders/new"]),
            Ok(vec![fixed("orders"), fixed("new")])
        );
        let steps = vec![fixed("a"), Step::Value(0), fixed("b"), Step::Value(1)];
        assert_eq!(steps_of(&["/a/", "/b/", ""]), Ok(steps));
        assert_eq!(steps_of(&["/", ""]), Ok(vec![Step::Value(0)]));
    }

    // [EXP-68]
    #[test]
    fn every_other_text_says_what_is_wrong() {
        for text in ["", "orders", "orders/new"] {
            assert_eq!(steps_of(&[text]), Err(NoSteps::Start), "{text}");
        }
        assert_eq!(steps_of(&["", "/a"]), Err(NoSteps::Start));
        assert_eq!(steps_of(&["/a/"]), Err(NoSteps::End));
        assert_eq!(steps_of(&["/", "/"]), Err(NoSteps::End));
        assert_eq!(steps_of(&["//a"]), Err(NoSteps::Empty));
        assert_eq!(steps_of(&["/a/../b"]), Err(NoSteps::Leads("..".to_owned())));
        assert_eq!(steps_of(&["/a?b=", ""]), Err(NoSteps::Beyond('?')));
        assert_eq!(steps_of(&["/a", ""]), Err(NoSteps::Part(0)));
        assert_eq!(steps_of(&["/", ".json"]), Err(NoSteps::Part(0)));
        assert_eq!(steps_of(&["/", "", ""]), Err(NoSteps::Part(1)));
    }

    // [EXP-68]
    #[test]
    fn names_and_codes_of_others_are_found() {
        for step in [":id", "*id", "$id", "{id}", "<id>"] {
            assert_eq!(foreign_name(step), Some("id"), "{step}");
        }
        for step in ["id", ":", "{}", "a:b", ":7", "{id"] {
            assert_eq!(foreign_name(step), None, "{step}");
        }
        assert_eq!(code_in("a%2Fb"), Some("%2F"));
        assert_eq!(code_in("100%"), None);
        assert_eq!(code_in("100% ü"), None);
    }
}
