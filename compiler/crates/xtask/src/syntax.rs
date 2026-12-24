//! Generates `SyntaxKind` and the typed syntax tree from `syntax.toml` (PAT-08).

use std::cmp::Reverse;
use std::fmt::Write;

use crate::Result;
use crate::files::Repository;

const SCHEMA: &str = "compiler/crates/asterion-syntax/syntax.toml";
const HEADER: &str = "// Generated from `syntax.toml` by `cargo xtask codegen`. Do not edit.\n\n";

/// The names and kinds of the parts of a node.
type Parts = Vec<(String, String)>;

/// A kind of token.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: String,
    /// How it is written, or a description if it is not always written the same.
    text: String,
}

/// The content of `syntax.toml`.
pub(crate) struct Schema {
    /// Sorted by text.
    keywords: Vec<Token>,
    /// Words that are keywords only at certain places, sorted by text.
    words: Vec<Token>,
    punctuation: Vec<Token>,
    /// Tokens with a description instead of a text.
    others: Vec<Token>,
    /// Node kinds with the names and kinds of their parts.
    nodes: Vec<(String, Parts)>,
    /// Choices between nodes.
    groups: Vec<(String, Vec<String>)>,
}

impl Schema {
    /// Reads the schema of the repository.
    pub(crate) fn read(repository: &Repository) -> Result<Self> {
        Self::parse(&repository.read(SCHEMA)?)
    }

    fn parse(text: &str) -> Result<Self> {
        let table: toml::Table = text.parse()?;
        let mut nodes = Vec::new();
        for name in section(&table, "nodes")?.keys() {
            nodes.push((name.clone(), pairs(section(&table, "nodes")?, name)?));
        }
        let groups = section(&table, "groups")?;
        let groups = groups
            .keys()
            .map(|name| Ok((name.clone(), strings(groups, name)?)));
        Ok(Self {
            keywords: words(&table, "keywords")?,
            words: words(&table, "words")?,
            punctuation: tokens(&table, "punctuation")?,
            others: tokens(&table, "tokens")?,
            nodes,
            groups: groups.collect::<Result<_>>()?,
        })
    }

    /// The source of `SyntaxKind` and its tables.
    pub(crate) fn kinds(&self) -> Result<String> {
        // Each kind with the words that describe it.
        let mut kinds: Vec<(&str, String)> = Vec::new();
        for token in &self.others {
            kinds.push((&token.kind, token.text.clone()));
        }
        let words = self.keywords.iter().chain(&self.words);
        for token in self.punctuation.iter().chain(words) {
            kinds.push((&token.kind, format!("`{}`", token.text)));
        }
        let token_count = kinds.len();
        for (name, _) in &self.nodes {
            kinds.push((name, "code".to_owned()));
        }

        let mut out = String::from(HEADER);
        out.push_str("/// What a token or node is.\n");
        out.push_str("#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]\n");
        out.push_str("#[repr(u16)]\npub enum SyntaxKind {\n");
        for (index, (kind, description)) in kinds.iter().enumerate() {
            let what = if index < token_count {
                description
            } else {
                "A node."
            };
            writeln!(out, "    /// {what}\n    {kind},")?;
        }
        out.push_str("}\n\n/// All kinds in order, with the words that describe them.\n");
        out.push_str("pub(crate) const KINDS: &[(SyntaxKind, &str)] = &[\n");
        for (kind, description) in &kinds {
            writeln!(out, "    (SyntaxKind::{kind}, {description:?}),")?;
        }
        out.push_str("];\n");
        write_words(&mut out, "KEYWORDS", "Reserved words", &self.keywords)?;
        let what = "Words that are keywords only at certain places";
        write_words(&mut out, "WORDS", what, &self.words)?;
        out.push_str("\n/// Punctuation, with longer tokens before their beginnings.\n");
        out.push_str("pub(crate) const PUNCTUATION: &[(&str, SyntaxKind)] = &[\n");
        let mut punctuation = self.punctuation.clone();
        punctuation.sort_by_key(|token| Reverse(token.text.len()));
        for Token { kind, text } in punctuation {
            writeln!(out, "    ({text:?}, SyntaxKind::{kind}),")?;
        }
        out.push_str("];\n");
        Ok(out)
    }

    /// The source of the typed wrappers.
    pub(crate) fn ast(&self) -> Result<String> {
        let mut out = String::from(HEADER);
        out.push_str("use super::{AstNode, Children, support};\n");
        out.push_str("use crate::{SyntaxKind, SyntaxNode, SyntaxToken};\n");
        for (node, parts) in &self.nodes {
            writeln!(
                out,
                "\n/// A `{node}` node.\n#[derive(Debug, Clone, PartialEq, Eq, Hash)]"
            )?;
            writeln!(out, "pub struct {node} {{\n    syntax: SyntaxNode,\n}}\n")?;
            let cast =
                format!("(syntax.kind() == SyntaxKind::{node}).then_some(Self {{ syntax }})");
            write_ast_node(&mut out, node, &cast, "&self.syntax")?;
            if !parts.is_empty() {
                writeln!(out, "\nimpl {node} {{")?;
                for (name, kind) in parts {
                    out.push_str(&self.accessor(name, kind)?);
                }
                out.push_str("}\n");
            }
        }
        for (group, members) in &self.groups {
            write_group(&mut out, group, members)?;
        }
        Ok(out)
    }

    /// A method that finds one part of a node.
    fn accessor(&self, name: &str, part: &str) -> Result<String> {
        // `Block@Expr` is the first block after the first expression, which could be a block as well.
        let is_group = |name: &str| self.groups.iter().any(|(group, _)| group == name);
        let (part, behind) = match part.split_once('@') {
            Some((which, group)) if is_group(group) => (which, Some(group)),
            Some(_) | None => (part, None),
        };
        // `Block#2@1` is the second block after the first node.
        let (which, before) = match part.split_once('@') {
            Some((which, before)) => (which, before.parse::<usize>()?),
            None => (part, 0),
        };
        let (kind, position) = match which.split_once('#') {
            Some((kind, number)) => (kind, number.parse::<usize>()? - 1),
            None => (which.trim_end_matches('*'), 0),
        };
        let is_node = self.nodes.iter().any(|(node, _)| node == kind) || is_group(kind);
        let (result, body) = match (is_node, part.ends_with('*')) {
            (true, true) => (
                format!("Children<{kind}>"),
                "support::children(&self.syntax)".into(),
            ),
            (true, false) => (
                format!("Option<{kind}>"),
                if let Some(group) = behind {
                    format!("support::child_behind::<{group}, _>(&self.syntax)")
                } else if before == 0 {
                    format!("support::child(&self.syntax, {position})")
                } else {
                    format!("support::child_after(&self.syntax, {before}, {position})")
                },
            ),
            (false, true) => (
                "impl Iterator<Item = SyntaxToken> + use<>".to_owned(),
                format!(
                    "support::tokens(&self.syntax, SyntaxKind::{})",
                    self.token(kind)?
                ),
            ),
            (false, false) => (
                "Option<SyntaxToken>".to_owned(),
                format!(
                    "support::token(&self.syntax, SyntaxKind::{})",
                    self.token(kind)?
                ),
            ),
        };
        let what = name.replace('_', " ");
        // Iterators have the attribute already.
        let attribute = if result.starts_with("impl ") {
            ""
        } else {
            "    #[must_use]\n"
        };
        Ok(format!(
            "    /// The {what}, if present.\n{attribute}    pub fn {name}(&self) -> {result} {{\n        {body}\n    }}\n"
        ))
    }

    /// Checks that a part which is not a node is a token.
    fn token<'a>(&self, kind: &'a str) -> Result<&'a str> {
        let lists = [&self.keywords, &self.words, &self.punctuation, &self.others];
        let mut known = lists.into_iter().flatten();
        if known.any(|token| token.kind == kind) {
            return Ok(kind);
        }
        Err(format!("{SCHEMA}: {kind} does not exist").into())
    }
}

/// Writes the table `name` of words and their kinds.
fn write_words(out: &mut String, name: &str, what: &str, words: &[Token]) -> Result<()> {
    writeln!(out, "\n/// {what}, sorted by text.")?;
    writeln!(out, "pub(crate) const {name}: &[(&str, SyntaxKind)] = &[")?;
    for Token { kind, text } in words {
        writeln!(out, "    ({text:?}, SyntaxKind::{kind}),")?;
    }
    out.push_str("];\n");
    Ok(())
}

fn write_ast_node(out: &mut String, name: &str, cast: &str, syntax: &str) -> Result<()> {
    writeln!(out, "impl AstNode for {name} {{")?;
    writeln!(
        out,
        "    fn cast(syntax: SyntaxNode) -> Option<Self> {{\n        {cast}\n    }}\n"
    )?;
    writeln!(
        out,
        "    fn syntax(&self) -> &SyntaxNode {{\n        {syntax}\n    }}\n}}"
    )?;
    Ok(())
}

fn write_group(out: &mut String, group: &str, members: &[String]) -> Result<()> {
    writeln!(out, "\n/// One of several kinds of nodes.")?;
    writeln!(
        out,
        "#[derive(Debug, Clone, PartialEq, Eq, Hash)]\npub enum {group} {{"
    )?;
    for member in members {
        writeln!(out, "    /// A `{member}` node.\n    {member}({member}),")?;
    }
    out.push_str("}\n\n");
    let mut casts = String::from("None");
    for member in members {
        write!(
            casts,
            "\n            .or_else(|| {member}::cast(syntax.clone()).map(Self::{member}))"
        )?;
    }
    let mut arms = String::new();
    for member in members {
        writeln!(arms, "            Self::{member}(node) => node.syntax(),")?;
    }
    write_ast_node(
        out,
        group,
        &casts,
        &format!("match self {{\n{arms}        }}"),
    )
}

/// `fn` becomes `FnKw`, and `Self` becomes `SelfTypeKw` to differ from `self`.
fn keyword_kind(word: &str) -> String {
    if word == "Self" {
        return "SelfTypeKw".to_owned();
    }
    let mut letters = word.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first
        .into_iter()
        .chain(letters)
        .chain("Kw".chars())
        .collect()
}

fn section<'a>(table: &'a toml::Table, name: &str) -> Result<&'a toml::Table> {
    let section = table.get(name).and_then(toml::Value::as_table);
    section.ok_or_else(|| format!("{SCHEMA}: `{name}` is missing").into())
}

fn tokens(table: &toml::Table, name: &str) -> Result<Vec<Token>> {
    let pairs = pairs(table, name)?.into_iter();
    Ok(pairs.map(|(kind, text)| Token { kind, text }).collect())
}

fn pairs(table: &toml::Table, name: &str) -> Result<Vec<(String, String)>> {
    let pair = |(key, value): (&String, &toml::Value)| {
        let value = value
            .as_str()
            .ok_or_else(|| format!("{SCHEMA}: {key} is not a string"))?;
        Ok((key.clone(), value.to_owned()))
    };
    section(table, name)?.iter().map(pair).collect()
}

/// The words of a list with their kinds, sorted by text.
fn words(table: &toml::Table, name: &str) -> Result<Vec<Token>> {
    let mut words: Vec<_> = strings(table, name)?
        .into_iter()
        .map(|text| Token {
            kind: keyword_kind(&text),
            text,
        })
        .collect();
    words.sort_by(|left, right| left.text.cmp(&right.text));
    Ok(words)
}

fn strings(table: &toml::Table, name: &str) -> Result<Vec<String>> {
    let list = table.get(name).and_then(toml::Value::as_array);
    list.ok_or_else(|| format!("{SCHEMA}: `{name}` is missing"))?
        .iter()
        .map(|item| Ok(item.as_str().ok_or("expected a string")?.to_owned()))
        .collect()
}
