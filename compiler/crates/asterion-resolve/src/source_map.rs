//! The declarations of a file, and the numbers of the nodes in them.
//!
//! Nodes and names are numbered in the order of the text. Whitespace and comments have no number, so
//! changing them changes no number either.

use std::iter;
use std::sync::Arc;

use asterion_span::{Anchor, FileId, ItemId, NodeId, Symbol, SymbolTable, TextRange, UnorderedMap};
use asterion_syntax::ast::{self, AstNode, Item};
use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

use crate::derive::form;
use crate::derive::remote::short::ApiFunction;
use crate::derive::remote::{self, Origin};
use crate::derive::signature;
use crate::derive::signature::Derivable;

/// What a declaration is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parent {
    File,
    ExternBlock(ast::Extern),
    Trait(ItemId, ast::Trait),
    Impl(ItemId, ast::Impl),
    Derived(Derivation),
}

/// `Eq` after `deriving`. It stands for an implementation and, except for `opaque` types, its
/// function, which the compiler writes. Their code is that of the type, so the places in messages
/// are right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Derivation {
    pub(crate) syntax: ast::DerivedTrait,
    /// The trait whose function the compiler writes. An `opaque` type that wraps another has none,
    /// because it passes on the functions of the type inside, whatever the trait is (MOD-17).
    pub(crate) of: Option<Derivable>,
    /// The half of `Codec` that this is, if `Codec` is what the code says.
    pub(crate) part: Option<Derivable>,
    /// The type.
    pub(crate) ty: ItemId,
    /// The implementation, if this is the function in it.
    pub(crate) implementation: Option<ItemId>,
}

/// A declaration and its name in the program.
#[derive(Debug, Clone)]
pub struct Declaration {
    /// Its identity.
    pub id: ItemId,
    /// Its code. Each function in a trait, an implementation, or an `extern` block is a declaration
    /// of its own.
    pub syntax: Item,
    pub(crate) parent: Parent,
    /// The functions of a trait or an implementation.
    pub(crate) members: Vec<Member>,
    /// Where it comes from, if `deriving (Remote)` wrote it (PRG-20).
    pub(crate) origin: Option<Arc<Origin>>,
}

/// A function of a trait or an implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// Its name.
    pub name: Symbol,
    /// The function, which is a declaration of its own.
    pub item: ItemId,
    /// Whether it has code. A function of a trait without code has to be in every implementation.
    pub has_body: bool,
}

impl Declaration {
    /// All elements that have a number. A function of an implementation can also mention the type
    /// parameters and the type of the implementation. Those come before the code of the function, so
    /// that editing the code does not change their numbers (PAT-02).
    fn elements(&self) -> impl Iterator<Item = SyntaxElement> + use<> {
        let mut roots = Vec::new();
        let mut body = None;
        if let (Item::Fn(function), Parent::Impl(_, parent)) = (&self.syntax, &self.parent) {
            let generics = parent.generics().map(|generics| generics.syntax().clone());
            let target = parent.target().map(|target| target.syntax().clone());
            roots.extend(generics.into_iter().chain(target));
            body = function.body().map(|body| body.syntax().clone());
        }
        roots.extend(body.clone());
        let body = body.map(|body| body.text_range());
        let own = self.syntax.syntax().descendants_with_tokens();
        let own = own.filter(move |element| {
            !body.is_some_and(|body| body.contains_range(element.text_range()))
        });
        own.chain(
            roots
                .into_iter()
                .flat_map(|root| root.descendants_with_tokens()),
        )
    }

    /// The type parameters of the implementation around a function.
    pub(crate) fn outer_generics(&self) -> Option<ast::GenericParams> {
        if let Parent::Impl(_, parent) = &self.parent {
            return parent.generics();
        }
        None
    }

    pub(crate) fn numbers(&self) -> Numbers {
        Numbers::new(self.elements())
    }

    /// Where `deriving (Remote)` is written, if that wrote the declaration (PRG-20). Its code is
    /// not in the file.
    #[must_use]
    pub fn written_at(&self) -> Option<TextRange> {
        self.origin.as_ref().map(|origin| origin.place)
    }

    /// The places of its elements in the file.
    fn ranges(&self) -> Vec<TextRange> {
        let ranges = numbered(self.elements()).map(|(_, element)| trimmed(&element));
        match &self.origin {
            Some(origin) => ranges.map(|range| origin.source_of(range)).collect(),
            None => ranges.collect(),
        }
    }
}

/// All declarations of a file, in the order of the text.
pub fn declarations(
    source: &ast::SourceFile,
    file: FileId,
    symbols: &SymbolTable,
) -> Vec<Declaration> {
    let mut ids = Ids {
        file,
        symbols,
        counts: UnorderedMap::default(),
    };
    let api = ApiFunction::of(source);
    let mut found = Vec::new();
    for item in source.items() {
        let parent = match &item {
            Item::Extern(block) => Parent::ExternBlock(block.clone()),
            Item::Trait(block) => Parent::Trait(ids.next(&identity(&item)), block.clone()),
            Item::Impl(block) => Parent::Impl(ids.next(&identity(&item)), block.clone()),
            Item::Fn(_) | Item::TypeDecl(_) | Item::Effect(_) | Item::Const(_) | Item::Test(_) => {
                let id = ids.next(&identity(&item));
                let derived = derived(&item, id, &mut ids);
                let written = remote::declarations(&item, id, api, &mut ids);
                found.push(Declaration {
                    id,
                    syntax: item,
                    parent: Parent::File,
                    members: Vec::new(),
                    origin: None,
                });
                found.extend(derived);
                found.extend(written);
                continue;
            }
        };
        found.extend(with_functions(item, &parent, &mut ids));
    }
    found
}

/// The declarations of a trait, an implementation, or an `extern` block: the block itself, except
/// for an `extern` block, and its functions.
pub(crate) fn with_functions(item: Item, parent: &Parent, ids: &mut Ids<'_>) -> Vec<Declaration> {
    let functions = functions(parent, ids);
    let mut found = Vec::new();
    if let Parent::Trait(id, _) | Parent::Impl(id, _) = parent {
        found.push(Declaration {
            id: *id,
            syntax: item,
            parent: Parent::File,
            members: functions
                .iter()
                .filter_map(|function| member(function, ids.symbols))
                .collect(),
            origin: None,
        });
    }
    found.extend(functions);
    found
}

/// Gives each declaration of a file its identity.
pub(crate) struct Ids<'symbols> {
    file: FileId,
    pub(crate) symbols: &'symbols SymbolTable,
    /// How often each name occurred.
    counts: UnorderedMap<Symbol, u32>,
}

impl Ids<'_> {
    pub(crate) fn next(&mut self, name: &str) -> ItemId {
        let name = self.symbols.intern(name);
        let earlier_duplicates = self.counts.get(&name).copied().unwrap_or(0);
        self.counts
            .insert(name, earlier_duplicates.saturating_add(1));
        ItemId {
            file: self.file,
            name,
            earlier_duplicates,
        }
    }
}

/// The functions in a trait, an implementation, or an `extern` block.
fn functions(parent: &Parent, ids: &mut Ids<'_>) -> Vec<Declaration> {
    let (list, owner) = match parent {
        Parent::Trait(id, block) => (block.members(), Some(id)),
        Parent::Impl(id, block) => (block.members(), Some(id)),
        Parent::ExternBlock(block) => (block.members(), None),
        Parent::File | Parent::Derived(_) => return Vec::new(),
    };
    let owner = owner.map(|owner| ids.symbols.text(owner.name));
    let functions = list.into_iter().flat_map(|list| list.functions());
    let functions = functions.map(Item::Fn).map(|syntax| {
        let name = identity(&syntax);
        Declaration {
            // Only tests have a dot in their name as well, so no other code finds these.
            id: ids.next(
                &owner
                    .as_ref()
                    .map_or(name.clone(), |owner| format!("{owner}.{name}")),
            ),
            syntax,
            parent: parent.clone(),
            members: Vec::new(),
            origin: None,
        }
    });
    functions.collect()
}

/// The implementations after `deriving`, each with its function if it has one.
pub(crate) fn derived(item: &Item, ty: ItemId, ids: &mut Ids<'_>) -> Vec<Declaration> {
    let Item::TypeDecl(declared) = item else {
        return Vec::new();
    };
    let target = identity(item) + &form::names_of(declared.generics().as_ref());
    let mut found = Vec::new();
    let lists = declared.deriving().into_iter();
    let traits = lists.flat_map(|list| list.traits());
    for syntax in traits {
        let Some(name) = syntax.name() else { continue };
        let name = without_spaces(name.syntax());
        for part in signature::parts(&name) {
            let name = match part {
                Some(part) => part.name(),
                None => name.as_str(),
            };
            let of = match source(name, &syntax, declared) {
                Source::Written(of) => Some(of),
                Source::PassedOn => None,
                Source::Nobody => continue,
            };
            let derivation = Derivation {
                syntax: syntax.clone(),
                of,
                part: *part,
                ty,
                implementation: None,
            };
            let name = format!("impl {name} for {target}");
            found.extend(implementation(item, derivation, &name, ids));
        }
    }
    found
}

/// Who provides the functions of a trait after `deriving`.
enum Source {
    /// The compiler writes the function.
    Written(Derivable),
    /// The type inside has them, and the `opaque` type passes them on (MOD-17).
    PassedOn,
    /// Nobody: the checker reports that the trait cannot be derived.
    Nobody,
}

/// Who provides the functions of the trait `name` after `deriving`.
fn source(name: &str, syntax: &ast::DerivedTrait, declared: &ast::TypeDecl) -> Source {
    let is_wrapper = form::is_wrapper(declared);
    // `Decode(parse)` is written also for a type that wraps another (MOD-21). `Codec(parse)` gives
    // the function to `Decode`.
    let stated = syntax.name().map(|stated| without_spaces(stated.syntax()));
    let is_half = stated.is_some_and(|stated| stated != name);
    let has_function = syntax.function().is_some() && !is_half;
    let of = Derivable::named(name).filter(|of| match of {
        // Without a function, an `opaque` type gets a message that asks for one.
        Derivable::Decode | Derivable::FromAttribute => true,
        // Nor can it be read without a check, so it gets a message that says so.
        Derivable::Arguments | Derivable::Arbitrary => !has_function,
        Derivable::Eq
        | Derivable::Ord
        | Derivable::Debug
        | Derivable::Display
        | Derivable::Encode
        | Derivable::FromRow
        | Derivable::FromCsv
        | Derivable::ToAttribute => !is_wrapper && !has_function,
    });
    match of {
        Some(of) => Source::Written(of),
        None if is_wrapper && !has_function => Source::PassedOn,
        None => Source::Nobody,
    }
}

/// The declarations that stand for one derived implementation.
fn implementation(
    item: &Item,
    derivation: Derivation,
    name: &str,
    ids: &mut Ids<'_>,
) -> Vec<Declaration> {
    let implementation = ids.next(name);
    let function = derivation.of.map(|of| Member {
        name: ids.symbols.intern(of.function()),
        item: ids.next(&format!("{name}.{}", of.function())),
        has_body: true,
    });
    let mut found = vec![Declaration {
        id: implementation,
        syntax: item.clone(),
        parent: Parent::Derived(derivation.clone()),
        members: function.into_iter().collect(),
        origin: None,
    }];
    found.extend(function.map(|function| Declaration {
        id: function.item,
        syntax: item.clone(),
        parent: Parent::Derived(Derivation {
            implementation: Some(implementation),
            ..derivation
        }),
        members: Vec::new(),
        origin: None,
    }));
    found
}

/// The text of a node without comments and spaces.
fn without_spaces(node: &SyntaxNode) -> String {
    asterion_syntax::descendant_tokens(node)
        .filter(|token| !token.kind().is_trivia())
        .map(|token| token.text().to_owned())
        .collect()
}

fn member(function: &Declaration, symbols: &SymbolTable) -> Option<Member> {
    let Item::Fn(syntax) = &function.syntax else {
        return None;
    };
    Some(Member {
        name: symbols.intern(syntax.name()?.text()),
        item: function.id,
        has_body: syntax.body().is_some(),
    })
}

/// Stands for the imports of a file, which belong to no declaration. No declaration has this name,
/// because names have no spaces.
pub(crate) fn imports_id(file: FileId, symbols: &SymbolTable) -> ItemId {
    ItemId {
        file,
        name: symbols.intern("the imports"),
        earlier_duplicates: 0,
    }
}

/// The text that identifies a declaration. A missing name becomes `?`, which nothing can refer to.
pub(crate) fn identity(item: &Item) -> String {
    let name = match item {
        Item::Fn(item) => item.name(),
        Item::TypeDecl(item) => item.name(),
        Item::Trait(item) => item.name(),
        Item::Effect(item) => item.name(),
        Item::Const(item) => item.name(),
        Item::Impl(item) => return format!("impl {}", impl_header(item)),
        Item::Test(item) => {
            let name = item.name().map(|name| name.syntax().to_string());
            return format!("test {}", name.unwrap_or_default());
        }
        Item::Extern(_) => None,
    };
    name.map_or_else(|| "?".to_owned(), |name| name.text().to_owned())
}

/// `Show for List[T]`, without comments and with one space between words.
fn impl_header(item: &ast::Impl) -> String {
    let text = |node: Option<&SyntaxNode>| {
        node.into_iter()
            .flat_map(asterion_syntax::descendant_tokens)
            .filter(|token| !token.kind().is_trivia())
            .map(|token| token.text().to_owned())
            .collect::<String>()
    };
    let trait_name = text(item.trait_name().as_ref().map(AstNode::syntax));
    let target = text(item.target().as_ref().map(AstNode::syntax));
    format!("{trait_name} for {target}")
}

/// Those of the elements that have a number.
fn numbered(
    elements: impl Iterator<Item = SyntaxElement>,
) -> impl Iterator<Item = (NodeId, SyntaxElement)> {
    let named = elements.filter(|element| match element {
        SyntaxElement::Node(_) => true,
        SyntaxElement::Token(token) => {
            matches!(
                token.kind(),
                SyntaxKind::LowerIdent | SyntaxKind::UpperIdent | SyntaxKind::SelfTypeKw
            )
        }
    });
    let numbers = iter::successors(Some(NodeId::ROOT), |node| node.next());
    numbers.zip(named)
}

/// The number of one element of a declaration. Reads the declaration only up to there.
pub(crate) fn number_in(root: &SyntaxNode, element: &SyntaxElement) -> NodeId {
    let found = numbered(root.descendants_with_tokens()).find(|(_, other)| other == element);
    found.map_or(NodeId::ROOT, |(node, _)| node)
}

/// The numbers of the nodes in one declaration.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    nodes: UnorderedMap<SyntaxElement, NodeId>,
}

impl Numbers {
    pub(crate) fn new(elements: impl Iterator<Item = SyntaxElement>) -> Self {
        let mut nodes = UnorderedMap::default();
        for (node, element) in numbered(elements) {
            nodes.insert(element, node);
        }
        Self { nodes }
    }

    /// The number of a node or name. Anything else counts as the declaration itself.
    pub(crate) fn of(&self, element: impl Into<SyntaxElement>) -> NodeId {
        let number = self.nodes.get(&element.into());
        number.copied().unwrap_or(NodeId::ROOT)
    }
}

/// Where every node of a file is. Changes whenever the text does, so only code that shows something
/// to a person should use it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMap {
    items: UnorderedMap<ItemId, Vec<TextRange>>,
}

impl SourceMap {
    /// Finds all nodes of `source`.
    pub fn new(source: &ast::SourceFile, file: FileId, symbols: &SymbolTable) -> Self {
        let mut items = UnorderedMap::default();
        let imports = source.imports();
        let imports = imports.flat_map(|import| import.syntax().descendants_with_tokens());
        items.insert(imports_id(file, symbols), ranges(imports));
        for declaration in declarations(source, file, symbols) {
            items.insert(declaration.id, declaration.ranges());
        }
        Self { items }
    }

    /// The current position of a node of this file.
    #[must_use]
    pub fn find(&self, anchor: Anchor) -> Option<TextRange> {
        let ranges = self.items.get(&anchor.item)?;
        ranges.get(anchor.node.position()).copied()
    }
}

fn ranges(elements: impl Iterator<Item = SyntaxElement>) -> Vec<TextRange> {
    numbered(elements)
        .map(|(_, element)| trimmed(&element))
        .collect()
}

/// The range of an element without whitespace and comments around it.
fn trimmed(element: &SyntaxElement) -> TextRange {
    let SyntaxElement::Node(node) = element else {
        return element.text_range();
    };
    let mut tokens =
        asterion_syntax::descendant_tokens(node).filter(|token| !token.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return TextRange::empty(node.text_range().start());
    };
    let last = iter::successors(node.last_token(), SyntaxToken::prev_token)
        .find(|token| !token.kind().is_trivia());
    let end = last.map_or(first.text_range().end(), |last| last.text_range().end());
    TextRange::new(first.text_range().start(), end)
}
