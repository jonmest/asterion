//! What stands after a derived trait about the outside, as in `Codec(tag: "kind", names: "camelCase")`,
//! and what is wrong with it. So is `as` after the name of a type (TYP-67).

use asterion_diag::Report;
use asterion_span::{Symbol, SymbolTable};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::literals;
use crate::derive::signature::Derivable;
use crate::lowering::Lowering;
use crate::signature::Derived;
use crate::source_map;
use crate::types::outside::wire::NameStyle;

/// What a derived trait knows about the outside.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outside {
    /// How it writes the names in the type (TYP-67).
    pub style: Option<NameStyle>,
    /// The field that has the name of the variant (TYP-102).
    pub tag: Option<Symbol>,
    /// Whether it takes no notice of names that the type does not have (TYP-103).
    pub ignores_unknown: bool,
}

impl Outside {
    /// What stands after a derived trait. A text that means nothing is reported by the type.
    pub(crate) fn of(derived: &ast::DerivedTrait, symbols: &SymbolTable) -> Self {
        let text = |label| derived.setting(label)?.text();
        let tag = text("tag").and_then(|text| literals::plain_text(&text));
        Self {
            style: text("names").and_then(|text| NameStyle::read(&text)),
            tag: tag.map(|tag| symbols.intern(&tag)),
            ignores_unknown: derived.setting("unknown").is_some(),
        }
    }
}

/// The traits that write a type and those that read what they wrote.
const PAIRS: [[Derivable; 2]; 3] = [
    [Derivable::Encode, Derivable::Decode],
    [Derivable::ToRow, Derivable::FromRow],
    [Derivable::ToSql, Derivable::FromColumn],
];

/// The ways in which the traits after `deriving` write the names in the type, each once. Without such a
/// trait, it is that of the code.
pub(crate) fn used(derived: &[Derived]) -> Vec<Option<NameStyle>> {
    let mut styles = Vec::new();
    let users = derived.iter().filter(|one| one.uses_names);
    for one in users {
        if !styles.contains(&one.outside.style) {
            styles.push(one.outside.style);
        }
    }
    if styles.is_empty() {
        styles.push(None);
    }
    styles
}

/// The name of a derived trait.
pub(super) fn name_in(derived: &ast::DerivedTrait) -> String {
    let name = derived.name();
    name.map_or_else(String::new, |name| {
        source_map::without_spaces(name.syntax())
    })
}

/// A derived trait as it is written: `Decode(parse, names: "camelCase")`.
pub(super) fn form(
    name: &str,
    function: Option<&str>,
    outside: Outside,
    symbols: &SymbolTable,
) -> String {
    let function = function.map(str::to_owned);
    let tag = outside.tag;
    let tag = tag.map(|tag| format!("tag: \"{}\"", symbols.text(tag)));
    let style = outside.style;
    let style = style.map(|style| format!("names: \"{}\"", style.text()));
    let unknown = outside.ignores_unknown;
    let unknown = unknown.then(|| "unknown: Ignored".to_owned());
    let inside = [function, tag, style, unknown].into_iter().flatten();
    let inside: Vec<_> = inside.collect();
    if inside.is_empty() {
        name.to_owned()
    } else {
        format!("{name}({})", inside.join(", "))
    }
}

impl Lowering<'_> {
    /// Reports what is wrong with what a type says about the outside, apart from two names that are the
    /// same.
    pub(crate) fn check_outside_of(&mut self, item: &ast::TypeDecl, derived: &[Derived]) {
        if let Some(outside) = item.outside() {
            // The parser has reported one that is no text.
            if outside.text().is_some() {
                self.name_of_type(item, &outside, derived);
            }
            return;
        }
        let list = item.deriving().into_iter().flat_map(|list| list.traits());
        let mut all_fit = true;
        for syntax in list {
            all_fit &= self.style_fits(item, &syntax, derived);
            all_fit &= self.tag_fits(item, &syntax, derived);
            all_fit &= self.unknown_fits(item, &syntax, derived);
        }
        if all_fit && self.are_pairs_alike(derived) {
            self.check_forms(item, derived);
        }
        self.check_unused(item, derived);
    }

    /// `type User as "camelCase"`, which the language had before.
    fn name_of_type(
        &mut self,
        item: &ast::TypeDecl,
        outside: &ast::OutsideName,
        derived: &[Derived],
    ) {
        let symbols = self.names.program.symbols;
        let style = outside.text().and_then(|text| NameStyle::read(&text));
        let style = Outside {
            style: Some(style.unwrap_or(NameStyle::Camel)),
            ..Outside::default()
        };
        let list = item.deriving().into_iter().flat_map(|list| list.traits());
        let mut traits = Vec::new();
        for syntax in list {
            let node = self.node(syntax.syntax().clone());
            let mut own = derived.iter().filter(|one| one.node == node);
            let uses_names = own.any(|one| one.uses_names);
            let function = syntax.function();
            let function = function.as_ref().map(SyntaxToken::text);
            let style = if uses_names {
                style
            } else {
                Outside::default()
            };
            traits.push(form(&name_in(&syntax), function, style, symbols));
        }
        let has_names = item.fields().is_some() || item.variants().next().is_some();
        let message = if has_names {
            if !derived.iter().any(|one| one.uses_names) {
                traits.push(form("Codec", None, style, symbols));
            }
            format!(
                "a type has no name outside, so it has no `as`; how the names in it are written \
                 there stands after the trait that writes them: `deriving ({})`",
                traits.join(", ")
            )
        } else {
            "a type has no name outside, so it has no `as`".to_owned()
        };
        let node = self.node(outside.syntax().clone());
        self.error(SpecRule::TYP_67, node, message);
    }

    /// Whether `names` after a trait says something, if it is there.
    fn style_fits(
        &mut self,
        item: &ast::TypeDecl,
        syntax: &ast::DerivedTrait,
        derived: &[Derived],
    ) -> bool {
        // The parser has reported one that is no text.
        let Some(style) = syntax.setting("names") else {
            return true;
        };
        let Some(text) = style.text() else {
            return false;
        };
        let node = self.node(style.syntax().clone());
        if NameStyle::read(&text).is_none() {
            self.error(SpecRule::TYP_67, node, unknown_style());
            return false;
        }
        let of = self.node(syntax.syntax().clone());
        let own: Vec<_> = derived.iter().filter(|one| one.node == of).collect();
        // A trait that could not be found is reported already.
        if own.iter().any(|one| one.uses_names || one.of.is_err()) {
            return true;
        }
        let name = name_in(syntax);
        let is_for_the_outside = |one: &&&Derived| {
            let writes = one.writes;
            writes.is_some_and(Derivable::is_for_the_outside)
        };
        let has_names = item.fields().is_some() || item.variants().next().is_some();
        let message = if !own.iter().any(|one| is_for_the_outside(&one)) {
            format!(
                "`{name}` does not use names for the outside, so `names` has no meaning here; it \
                 stands after a trait that reads or writes values, such as `Codec`"
            )
        } else if has_names {
            // Only `FromRow` leaves the names of such a type to another trait.
            "`FromRow` reads this type from one column with `FromColumn`, so `names` stands after \
             `FromColumn`"
                .to_owned()
        } else {
            "`names` says how the names in a type are written outside, and this type has no fields \
             or variants"
                .to_owned()
        };
        self.error(SpecRule::TYP_67, node, message);
        false
    }

    /// Whether each two traits of which one reads what the other one writes know the same. Reports those
    /// that do not.
    fn are_pairs_alike(&mut self, derived: &[Derived]) -> bool {
        let mut all_alike = true;
        for pair in PAIRS {
            let find = |of| {
                let mut all = derived.iter();
                all.find(|one| one.uses_names && one.writes == Some(of))
            };
            let [Some(writing), Some(reading)] = pair.map(find) else {
                continue;
            };
            let (written, read) = (writing.outside, reading.outside);
            let (rule, what, difference) = if written.style != read.style {
                (SpecRule::TYP_67, "names", "this one writes other names")
            } else if written.tag != read.tag {
                (SpecRule::TYP_102, "tag", "this one has another `tag`")
            } else {
                continue;
            };
            all_alike = false;
            let both = Outside {
                style: read.style.or(written.style),
                tag: read.tag.or(written.tag),
                ignores_unknown: read.ignores_unknown,
            };
            let [first, second] = pair.map(Derivable::name);
            let message = format!(
                "`{first}` and `{second}` of a type need the same `{what}`, or it could not read \
                 what it wrote; write `{}`",
                self.with_the_same([writing, reading], both)
            );
            let (before, after) = if writing.node.position() < reading.node.position() {
                (writing, reading)
            } else {
                (reading, writing)
            };
            let report = Report::new(rule, self.place(after.node), message);
            let before = self.place(before.node);
            self.diagnostics.error(report.label(before, difference));
        }
        all_alike
    }

    /// Two traits after `deriving` that know the same, as one name if there is one for both.
    pub(super) fn with_the_same(&self, pair: [&Derived; 2], outside: Outside) -> String {
        let program = self.names.program;
        let symbols = program.symbols;
        let functions = pair.map(|one| one.function.map(|function| self.text(function)));
        if let [Ok(first), Ok(second)] = pair.map(|one| one.of)
            && let Some(both) =
                (program.trait_names).shorter(first, &[first, second], program.modules)
        {
            let function = functions.iter().flatten().next();
            let function = function.map(String::as_str);
            return form(&self.text(both.name), function, outside, symbols);
        }
        let mut written = Vec::new();
        for (one, function) in pair.iter().zip(&functions) {
            let outside = Outside {
                ignores_unknown: outside.ignores_unknown && one.writes == Some(Derivable::Decode),
                ..outside
            };
            let name = one.writes.map_or("", Derivable::name);
            written.push(form(name, function.as_deref(), outside, symbols));
        }
        written.join(", ")
    }

    /// Reports names for the outside that nothing uses.
    fn check_unused(&mut self, item: &ast::TypeDecl, derived: &[Derived]) {
        let is_name = |kind| matches!(kind, SyntaxKind::OutsideName | SyntaxKind::OtherNames);
        let mut nodes = item.syntax().descendants();
        let Some(first) = nodes.find(|node| is_name(node.kind())) else {
            return;
        };
        let is_used = |one: &Derived| {
            let writes = one.writes;
            one.of.is_err() || writes.is_some_and(Derivable::is_for_the_outside)
        };
        if !derived.iter().any(is_used) {
            let message = "nothing reads or writes values of this type with its names for the \
                           outside; add what does, such as `deriving (Codec)`";
            self.error(SpecRule::TYP_67, self.node(first), message);
        }
    }
}

/// The message about a text after `names:` that is no style.
fn unknown_style() -> String {
    let [first, second, third, fourth, last] =
        NameStyle::ALL.map(|style| format!("`\"{}\"`", style.text()));
    format!(
        "after `names:` stands how the names in the type are written outside: {first}, {second}, \
         {third}, {fourth}, or {last}"
    )
}
