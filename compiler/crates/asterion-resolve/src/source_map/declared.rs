//! The declarations of a file.

use std::sync::Arc;

use asterion_span::{FileId, ItemId, Symbol, SymbolTable, TextRange, UnorderedMap};
use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{self, AstNode, Item};

use crate::derive::declarations;
use crate::derive::remote::short::ApiFunction;
use crate::derive::remote::{self, Origin};
use crate::derive::signature::{AfterDeriving, Derivable, DerivedFunction};

/// What a declaration is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parent {
    File,
    ExternBlock(ast::Extern),
    Trait(ItemId, ast::Trait),
    Impl(ItemId, ast::Impl),
    Derived(Derivation),
}

/// Who wrote the code of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    /// A person, or a text that `deriving` makes and that is read like the code of a person.
    Person,
    /// `deriving`. Each failure of a call in this code goes on without a `?`.
    Deriving,
}

/// `Eq` after `deriving`. It stands for an implementation and, except for `opaque` types, each of
/// its functions, which the compiler writes. Their code is that of the type, so the places in messages
/// are right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Derivation {
    pub(crate) syntax: ast::DerivedTrait,
    /// The trait whose functions the compiler writes. An `opaque` type that wraps another has none,
    /// because it passes on the functions of the type inside, whatever the trait is (MOD-17).
    pub(crate) of: Option<Derivable>,
    /// The trait, if the code has a name for several traits, of which this is one (TYP-101).
    pub(crate) part: Option<ItemId>,
    /// The type.
    pub(crate) ty: ItemId,
    /// The implementation, if this is a function in it.
    pub(crate) implementation: Option<ItemId>,
    /// Which function it is, for one in an implementation.
    pub(crate) function: DerivedFunction,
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
    /// The type parameters of the implementation around a function.
    pub(crate) fn outer_generics(&self) -> Option<ast::GenericParams> {
        if let Parent::Impl(_, parent) = &self.parent {
            return parent.generics();
        }
        None
    }

    /// Where `deriving (Remote)` is written, if that wrote the declaration (PRG-20). Its code is
    /// not in the file.
    #[must_use]
    pub fn written_at(&self) -> Option<TextRange> {
        self.origin.as_ref().map(|origin| origin.place)
    }
}

/// All declarations of a file, in the order of the text. Those of the names for several traits after
/// `deriving` are not among them, because only the names of all modules say what these stand for.
pub fn declarations(
    source: &ast::SourceFile,
    file: FileId,
    symbols: &SymbolTable,
) -> Vec<Declaration> {
    declarations_with(source, file, symbols, &AfterDeriving::default())
}

/// The same with the implementations that `several` stands for.
pub fn declarations_with(
    source: &ast::SourceFile,
    file: FileId,
    symbols: &SymbolTable,
    several: &AfterDeriving,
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
            Item::Fn(_)
            | Item::TypeDecl(_)
            | Item::BuiltInType(_)
            | Item::Effect(_)
            | Item::Const(_)
            | Item::Test(_) => {
                let id = ids.next(&identity(&item));
                let derived = declarations::derived(&item, id, &mut ids, several);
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

/// The functions in a trait, an implementation, or an `extern` block, and the types in such a block.
fn functions(parent: &Parent, ids: &mut Ids<'_>) -> Vec<Declaration> {
    let (list, owner) = match parent {
        Parent::Trait(id, block) => (block.members(), Some(id)),
        Parent::Impl(id, block) => (block.members(), Some(id)),
        Parent::ExternBlock(block) => (block.members(), None),
        Parent::File | Parent::Derived(_) => return Vec::new(),
    };
    let owner = owner.map(|owner| ids.symbols.text(owner.name));
    let types = list.iter().filter(|_| owner.is_none());
    let types = types.flat_map(ast::MemberList::built_in);
    let types: Vec<_> = types.map(Item::BuiltInType).collect();
    let functions = list.into_iter().flat_map(|list| list.functions());
    let all = types.into_iter().chain(functions.map(Item::Fn));
    let functions = all.map(|syntax| {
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

/// The text of a node without comments and spaces.
pub(crate) fn without_spaces(node: &SyntaxNode) -> String {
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
        Item::BuiltInType(item) => item.name(),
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
