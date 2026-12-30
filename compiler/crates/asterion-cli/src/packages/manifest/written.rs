//! The line of a dependency with another list after `allows`, for a message (PKG-11).

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::packages::manifest::read::ALLOWS;

/// What to write so that the dependency `name` in the `asterion.toml` with this text may use these
/// effects, as code: its whole line, or where the list belongs if the dependency has a table of its
/// own.
pub(crate) fn line_with(text: &str, name: &str, effects: &[String]) -> String {
    let effects: Vec<_> = effects
        .iter()
        .map(|effect| format!("\"{effect}\""))
        .collect();
    let list = format!("{ALLOWS} = [{}]", effects.join(", "));
    let file = DeTable::parse(text).ok();
    let table = file.as_ref().map(Spanned::get_ref);
    let place = table.and_then(|table| {
        let mut sections = ["dependencies", "dev_dependencies"].into_iter();
        sections.find_map(|section| {
            let value = table.get(section)?.get_ref().get(name)?;
            Some((section, value))
        })
    });
    let Some((section, value)) = place else {
        return format!("`{list}`");
    };
    match changed(text, value, &list) {
        Some(line) => format!("`{name} = {line}`"),
        None => format!("`{list}` under `[{section}.{name}]`"),
    }
}

/// The table `value` on one line with this list. `None` if it is not on one line.
fn changed(text: &str, value: &Spanned<DeValue<'_>>, list: &str) -> Option<String> {
    let around = value.span();
    let written = text.get(around.clone())?;
    let inside = written.strip_prefix('{')?.strip_suffix('}')?;
    if written.contains('\n') {
        return None;
    }
    let DeValue::Table(table) = value.get_ref() else {
        return None;
    };
    let old = table.iter().find(|(key, _)| key.get_ref() == ALLOWS);
    let Some((key, old)) = old else {
        return Some(format!("{{ {}, {list} }}", inside.trim()));
    };
    let before = text.get(around.start..key.span().start)?;
    let after = text.get(old.span().end..around.end)?;
    Some(format!("{before}{list}{after}"))
}

#[cfg(test)]
mod tests {
    use super::line_with;

    // [PKG-11]
    #[test]
    fn a_message_shows_the_whole_line() {
        let line = |text: &str| line_with(text, "json", &["Http".to_owned(), "Clock".to_owned()]);
        assert_eq!(
            line("[dependencies]\njson = { path = \"../json\" } # json\n"),
            "`json = { path = \"../json\", allows = [\"Http\", \"Clock\"] }`"
        );
        assert_eq!(
            line("[dev_dependencies]\njson={allows = [ 'Http' ], path = \"../json\"}\n"),
            "`json = {allows = [\"Http\", \"Clock\"], path = \"../json\"}`"
        );
        assert_eq!(
            line("[dependencies.json]\npath = \"../json\"\n"),
            "`allows = [\"Http\", \"Clock\"]` under `[dependencies.json]`"
        );
    }
}
