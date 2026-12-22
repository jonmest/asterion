//! What each name in a file stands for. This is the one search behind going to a declaration, the
//! list of all uses, and renaming, so that they always agree (PKG-24).
//!
//! A name that the module or its imports declare is looked up as the compiler does it. What follows
//! from types, such as a field or a function after a dot, is in the [`Index`](crate::Index).

use asterion_resolve::{Definition, Names};
use asterion_span::{FileId, ItemId, Span, Symbol, TextRange, TextSize, UnorderedMap};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::files::File;
use crate::project::completion::{Asked, Owner};
use crate::project::index::Spot;
use crate::project::places;

/// A name in a file, and the declaration that it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Named {
    /// Where the name is.
    pub(crate) range: TextRange,
    /// Where the name of the declaration is. For a function of an implementation, it is that of the
    /// trait, because both have one name. For a module, it is the start of its file.
    pub(crate) place: Span,
    pub(crate) form: Form,
    /// Whether it says what the declaration does: a clause for an operation, or an implementation.
    pub(crate) is_implementation: bool,
}

/// How a name is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// It stands for one thing.
    Alone,
    /// The name of the field in `Point { x }`, which is also that of a variable.
    ShortField,
    /// The name of the variable in `Point { x }`, which is also that of the field.
    ShortVariable,
    /// The parameter in `move(to:)`, which is also a variable.
    ShortParameter,
    /// The variable in `move(to:)`, which is also a parameter.
    ShortArgument,
}

/// What a path such as `shapes.Shape` leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reached {
    Module(FileId),
    Item(ItemId),
}

/// Finds out what the names in a file stand for.
pub(crate) struct Finder<'asked, 'analysis> {
    asked: &'asked Asked<'analysis>,
    /// What the checker found out about each range.
    spots: UnorderedMap<TextRange, Vec<&'analysis Spot>>,
}

impl<'asked, 'analysis> Finder<'asked, 'analysis> {
    pub(crate) fn new(asked: &'asked Asked<'analysis>) -> Self {
        let mut spots: UnorderedMap<TextRange, Vec<&Spot>> = UnorderedMap::default();
        for spot in asked.spots() {
            spots.or_default(spot.range).push(spot);
        }
        Self { asked, spots }
    }

    /// All names in the file that stand for a declaration of the program or the library, in the
    /// order of the text.
    pub(crate) fn all(&self) -> Vec<Named> {
        let Some(file) = self.asked.file(self.asked.from) else {
            return Vec::new();
        };
        let names = identifiers(file.syntax.syntax());
        names.flat_map(|token| self.named(&token)).collect()
    }

    /// The names at a place, the one that ends there if two meet.
    pub(crate) fn at(&self, offset: TextSize) -> Vec<Named> {
        let Some(file) = self.asked.file(self.asked.from) else {
            return Vec::new();
        };
        let tokens = file.syntax.syntax().token_at_offset(offset);
        let left = tokens.clone().left_biased().filter(is_identifier);
        let token = left.or_else(|| tokens.right_biased().filter(is_identifier));
        token.map_or_else(Vec::new, |token| self.named(&token))
    }

    /// What one name stands for: two things in `Point { x }`.
    fn named(&self, token: &SyntaxToken) -> Vec<Named> {
        let range = token.text_range();
        let named = |place, form| Named {
            range,
            place: self.of_trait(place),
            form,
            is_implementation: false,
        };
        let Some(parent) = token.parent() else {
            return Vec::new();
        };
        let both = |first: Option<Span>, second: Option<Span>, forms: [Form; 2]| {
            let [first_form, second_form] = forms;
            let first = first.map(|place| named(place, first_form));
            let second = second.map(|place| named(place, second_form));
            first.into_iter().chain(second).collect()
        };
        if let Some(field) = ast::RecordExprField::cast(parent.clone()) {
            let place = self.field(&parent, token);
            if field.value().is_some() {
                return place
                    .map(|place| named(place, Form::Alone))
                    .into_iter()
                    .collect();
            }
            let forms = [Form::ShortField, Form::ShortVariable];
            return both(place, self.shorthand_value(token), forms);
        }
        if let Some(field) = ast::RecordPatField::cast(parent.clone()) {
            let place = self.field(&parent, token);
            if field.pattern().is_some() {
                return place
                    .map(|place| named(place, Form::Alone))
                    .into_iter()
                    .collect();
            }
            let forms = [Form::ShortField, Form::ShortVariable];
            return both(place, Some(self.declared_variable(token)), forms);
        }
        if let Some(argument) = ast::Arg::cast(parent.clone()) {
            let place = self.parameter(&argument, token);
            if argument.value().is_some() || argument.placeholder().is_some() {
                return place
                    .map(|place| named(place, Form::Alone))
                    .into_iter()
                    .collect();
            }
            let forms = [Form::ShortParameter, Form::ShortArgument];
            return both(place, self.shorthand_value(token), forms);
        }
        let Some(place) = self.place_of(token, &parent) else {
            return Vec::new();
        };
        vec![Named {
            is_implementation: implements(token, &parent),
            ..named(place, Form::Alone)
        }]
    }

    /// Where the name of the declaration of `token` is, which stands for one thing.
    fn place_of(&self, token: &SyntaxToken, parent: &SyntaxNode) -> Option<Span> {
        let kind = parent.kind();
        if kind == SyntaxKind::Import {
            return self.import(token, parent);
        }
        if kind == SyntaxKind::ImportName {
            let import = parent.ancestors().find_map(ast::Import::cast)?;
            let file = self.imported(&import)?;
            return self.item_place(self.item_of(file, token)?);
        }
        if kind == SyntaxKind::TypeName {
            return self.type_name(token, parent);
        }
        if matches!(kind, SyntaxKind::NameExpr | SyntaxKind::TemplateExpr) {
            return self.name(token, parent);
        }
        if kind == SyntaxKind::FieldExpr {
            return self.member(token, parent);
        }
        if kind == SyntaxKind::Clause {
            return self.operation(token, parent);
        }
        if kind == SyntaxKind::DerivedTrait {
            return self.function_after_deriving(token, parent);
        }
        if matches!(
            kind,
            SyntaxKind::BindPat | SyntaxKind::Param | SyntaxKind::RestPat
        ) {
            return Some(self.declared_variable(token));
        }
        let declares = matches!(
            kind,
            SyntaxKind::Fn
                | SyntaxKind::TypeDecl
                | SyntaxKind::Trait
                | SyntaxKind::Effect
                | SyntaxKind::Const
                | SyntaxKind::Field
                | SyntaxKind::Variant
                | SyntaxKind::GenericParam
        );
        declares.then(|| self.here(token))
    }

    fn here(&self, token: &SyntaxToken) -> Span {
        Span {
            file: self.asked.from,
            range: token.text_range(),
        }
    }

    /// A name that declares a variable. In `A(x) | B(x)`, the first one does.
    fn declared_variable(&self, token: &SyntaxToken) -> Span {
        self.variable(token.text_range())
            .unwrap_or_else(|| self.here(token))
    }

    /// The variable or parameter that is written at exactly `range`.
    fn variable(&self, range: TextRange) -> Option<Span> {
        let mut spots = self.spots.get(&range).into_iter().flatten();
        let spot = spots.find(|spot| spot.name.is_some())?;
        spot.referred.as_ref()?.place
    }

    /// What the checker found out that the code at exactly `range` refers to.
    fn referred(&self, range: TextRange) -> Option<Span> {
        let spots = self.spots.get(&range).into_iter().flatten();
        let mut places = spots.filter_map(|spot| spot.referred.as_ref()?.place);
        places.next()
    }

    /// The last part of the path of an import, or the name after `as`.
    fn import(&self, token: &SyntaxToken, parent: &SyntaxNode) -> Option<Span> {
        let import = ast::Import::cast(parent.clone())?;
        if path_of(&import).last() == Some(token) {
            return self.imported(&import).map(module_place);
        }
        (alias_of(&import).as_ref() == Some(token)).then(|| self.here(token))
    }

    pub(crate) fn imported(&self, import: &ast::Import) -> Option<FileId> {
        let path: Vec<_> = path_of(import)
            .iter()
            .map(|part| part.text().to_owned())
            .collect();
        let modules = &self.asked.kept.modules;
        modules.find_from(self.asked.from, &path.join("/"))
    }

    /// The name of a variable, a declaration, or a module in code.
    fn name(&self, token: &SyntaxToken, parent: &SyntaxNode) -> Option<Span> {
        let referred = self.referred(token.text_range());
        if referred.is_some() {
            return referred;
        }
        if let Some(parameter) = type_parameter(token) {
            return Some(self.here(&parameter));
        }
        // In `Circle { radius: 1.0 }`, the checker knows what the whole creates.
        if let Some(record) = record_of(parent)
            && let Some(created) = self.referred(places::trimmed(&record))
            && self.reads(created, token)
        {
            return Some(created);
        }
        self.scope_place(token)
    }

    /// What a name in the module stands for: a declaration, a module, or the name that an import
    /// gives it.
    fn scope_place(&self, token: &SyntaxToken) -> Option<Span> {
        match self.in_scope(token)? {
            Reached::Item(item) => self.item_place(item),
            Reached::Module(file) => {
                let alias = self.alias(token);
                Some(alias.unwrap_or_else(|| module_place(file)))
            }
        }
    }

    /// Where an import of the file gives a module the name of `token`.
    fn alias(&self, token: &SyntaxToken) -> Option<Span> {
        let file = self.asked.file(self.asked.from)?;
        let mut aliases = file.syntax.imports().filter_map(|import| alias_of(&import));
        let alias = aliases.find(|alias| alias.text() == token.text())?;
        Some(self.here(&alias))
    }

    fn in_scope(&self, token: &SyntaxToken) -> Option<Reached> {
        let symbol = self.symbol(token)?;
        let find = |names: &Names<'_>| names.find(symbol);
        match self.asked.with_names(find).flatten()? {
            Definition::Module(file) => Some(Reached::Module(file)),
            Definition::Function(item)
            | Definition::Const(item)
            | Definition::Type(item)
            | Definition::Trait(item)
            | Definition::Effect(item) => Some(Reached::Item(item)),
            Definition::Primitive(_) | Definition::Array | Definition::Error(_) => None,
        }
    }

    fn symbol(&self, token: &SyntaxToken) -> Option<Symbol> {
        self.asked.kept.symbols.find(token.text())
    }

    /// The declaration of the module `file` with the name of `token`.
    fn item_of(&self, file: FileId, token: &SyntaxToken) -> Option<ItemId> {
        let symbol = self.symbol(token)?;
        let item = self.asked.tree(file).named(symbol)?;
        Some(item.id)
    }

    fn item_place(&self, item: ItemId) -> Option<Span> {
        places::referred(self.asked.file(item.file)?, item, None)?.place
    }

    /// A part of the path of a type, trait, effect, or variant, such as `shapes.Shape.Circle`.
    fn type_name(&self, token: &SyntaxToken, name: &SyntaxNode) -> Option<Span> {
        let words: Vec<_> = asterion_syntax::child_tokens(name)
            .filter(|token| is_identifier(token) || matches!(token.kind(), SyntaxKind::SelfTypeKw))
            .collect();
        let position = words.iter().position(|word| word == token)?;
        let is_last = position + 1 == words.len();
        let pattern = name.parent().filter(|parent| {
            matches!(
                parent.kind(),
                SyntaxKind::VariantPat | SyntaxKind::RecordPat
            )
        });
        if is_last
            && let Some(pattern) = pattern
            && let Some(expected) = self.referred(places::trimmed(&pattern))
            && self.reads(expected, token)
        {
            return Some(expected);
        }
        let Some(before) = position.checked_sub(1).and_then(|before| words.get(before)) else {
            if let Some(parameter) = type_parameter(token) {
                return Some(self.here(&parameter));
            }
            return self.scope_place(token);
        };
        // Only a module can come before the name of a type.
        if position != 1 || before.kind() != SyntaxKind::LowerIdent {
            return None;
        }
        let Reached::Module(file) = self.in_scope(before)? else {
            return None;
        };
        self.item_place(self.item_of(file, token)?)
    }

    /// The name after a dot: of a module, an effect, a type, or a value.
    fn member(&self, token: &SyntaxToken, parent: &SyntaxNode) -> Option<Span> {
        let field = ast::FieldExpr::cast(parent.clone())?;
        if let Some(ast::Expr::NameExpr(name)) = field.value()
            && let Some(before) = identifiers(name.syntax()).next()
            && self.variable(before.text_range()).is_none()
            && let Some(Reached::Module(file)) = self.in_scope(&before)
        {
            return self.item_place(self.item_of(file, token)?);
        }
        let referred = self.referred(places::trimmed(parent));
        let around = || {
            // A call of a function of a value, or a record such as `Shape.Square { side: 1 }`.
            let mut around = parent.ancestors().skip(1);
            around.find_map(|node| self.referred(places::trimmed(&node)))
        };
        let found = referred.or_else(around)?;
        (self.reads(found, token) || self.is_written_elsewhere(found)).then_some(found)
    }

    /// The name of an operation in a clause of `handle`.
    fn operation(&self, token: &SyntaxToken, parent: &SyntaxNode) -> Option<Span> {
        let clause = ast::Clause::cast(parent.clone())?;
        let effect = clause.effect()?.name()?;
        let effect = identifiers(effect.syntax()).last()?;
        let effect = self.type_name(&effect, &effect.parent()?)?;
        let declared = self.declaration_at(effect)?;
        member_of(effect.file, &declared, SyntaxKind::Fn, token.text())
    }

    /// The function in `Decode(parse)`, or the operation in `Remote(list)`.
    fn function_after_deriving(&self, token: &SyntaxToken, parent: &SyntaxNode) -> Option<Span> {
        let effect = parent
            .ancestors()
            .find(|node| node.kind() == SyntaxKind::Effect);
        if let Some(effect) = effect {
            let from = self.asked.from;
            return member_of(from, &effect, SyntaxKind::Fn, token.text());
        }
        self.scope_place(token)
    }

    /// The field of a record or variant that `token` names in `Point { x: 1 }`, in a pattern, or
    /// after `with`.
    fn field(&self, parent: &SyntaxNode, token: &SyntaxToken) -> Option<Span> {
        let around = parent.ancestors().skip(1).find(|node| {
            matches!(
                node.kind(),
                SyntaxKind::RecordExpr | SyntaxKind::RecordPat | SyntaxKind::UpdateExpr
            )
        })?;
        let range = places::trimmed(&around);
        let owner = if around.kind() == SyntaxKind::UpdateExpr {
            let spots = self.spots.get(&range).into_iter().flatten();
            let mut items = spots.filter_map(|spot| match spot.owner? {
                Owner::Named(item) => Some(item),
                Owner::Primitive(_) | Owner::Array => None,
            });
            self.item_place(items.next()?)?
        } else {
            self.referred(range)?
        };
        let declared = self.declaration_at(owner)?;
        member_of(owner.file, &declared, SyntaxKind::Field, token.text())
    }

    /// The variable or declaration that `x` stands for in `Point { x }`.
    fn shorthand_value(&self, token: &SyntaxToken) -> Option<Span> {
        self.referred(token.text_range())
            .or_else(|| self.scope_place(token))
    }

    /// The parameter that an argument with a name is for.
    fn parameter(&self, argument: &ast::Arg, token: &SyntaxToken) -> Option<Span> {
        let call = argument.syntax().ancestors().skip(1).find(|node| {
            matches!(
                node.kind(),
                SyntaxKind::CallExpr | SyntaxKind::PipeExpr | SyntaxKind::Stage
            )
        })?;
        let function = match ast::CallExpr::cast(call.clone()) {
            Some(call) => call.function()?.syntax().clone(),
            None => call
                .children()
                .find(|node| ast::Expr::cast(node.clone()).is_some())?,
        };
        let name = asterion_syntax::child_tokens(&function)
            .filter(is_identifier)
            .last()?;
        let declared = self.place_of(&name, &name.parent()?)?;
        let declared = self.of_trait(declared);
        let function = self.declaration_at(declared)?;
        member_of(declared.file, &function, SyntaxKind::Param, token.text())
    }

    /// The function of the trait, for the place of a function of an implementation of it.
    fn of_trait(&self, place: Span) -> Span {
        let found = self.declaration_at(place).and_then(|function| {
            let around = function
                .ancestors()
                .find(|node| node.kind() == SyntaxKind::Impl)?;
            let name = ast::Impl::cast(around)?.trait_name()?;
            let name = identifiers(name.syntax()).last()?;
            let token = self.token_at(place)?;
            let asked = self.asked.about(place.file)?;
            let finder = Finder::without_types(&asked);
            let declared = finder.type_name(&name, &name.parent()?)?;
            let node = self.declaration_at(declared)?;
            member_of(declared.file, &node, SyntaxKind::Fn, token.text())
        });
        found.unwrap_or(place)
    }

    /// For names that do not need what the checker found out.
    fn without_types(asked: &'asked Asked<'analysis>) -> Self {
        Self {
            asked,
            spots: UnorderedMap::default(),
        }
    }

    /// The declaration whose name is at `place`: of a function, type, variant, or effect.
    fn declaration_at(&self, place: Span) -> Option<SyntaxNode> {
        let parent = self.token_at(place)?.parent()?;
        let is_declaration = matches!(
            parent.kind(),
            SyntaxKind::Fn
                | SyntaxKind::TypeDecl
                | SyntaxKind::Variant
                | SyntaxKind::Effect
                | SyntaxKind::Trait
        );
        is_declaration.then_some(parent)
    }

    fn token_at(&self, place: Span) -> Option<SyntaxToken> {
        token_at(self.asked.file(place.file)?, place.range)
    }

    /// Whether the declaration at `place` has the name of `token`. The other name of a type has
    /// another one.
    fn reads(&self, place: Span, token: &SyntaxToken) -> bool {
        self.token_at(place)
            .is_some_and(|found| found.text() == token.text())
    }

    /// Whether `deriving` wrote the declaration, whose name is then in no file.
    fn is_written_elsewhere(&self, place: Span) -> bool {
        let token = self.asked.file(place.file).and_then(|file| {
            let root = file.syntax.syntax();
            root.token_at_offset(place.range.start()).right_biased()
        });
        let parents = token.into_iter().flat_map(|token| token.parent_ancestors());
        let mut kinds = parents.map(|node| node.kind());
        kinds.any(|kind| kind == SyntaxKind::DerivingClause)
    }
}

/// The part of a declaration of this kind that is called `name`.
fn member_of(file: FileId, declared: &SyntaxNode, kind: SyntaxKind, name: &str) -> Option<Span> {
    let parts = declared.descendants().filter(|node| node.kind() == kind);
    let mut names = parts.filter_map(|part| places::name_token(&part));
    let found = names.find(|token| token.text() == name)?;
    Some(Span {
        file,
        range: found.text_range(),
    })
}

/// The start of the file of a module, which stands for the module.
fn module_place(file: FileId) -> Span {
    Span {
        file,
        range: TextRange::empty(TextSize::default()),
    }
}

/// The name at exactly `range`.
pub(crate) fn token_at(file: &File, range: TextRange) -> Option<SyntaxToken> {
    let root = file.syntax.syntax();
    let token = root.token_at_offset(range.start()).right_biased()?;
    (token.text_range() == range && is_identifier(&token)).then_some(token)
}

/// The parts of the path of an import, such as `domain` and `order`.
pub(crate) fn path_of(import: &ast::Import) -> Vec<SyntaxToken> {
    let names = import.path().enumerate();
    let is_after_slash = |token: &SyntaxToken| {
        code_before(token).is_some_and(|before| before.kind() == SyntaxKind::Slash)
    };
    let path = names.take_while(|(position, token)| *position == 0 || is_after_slash(token));
    path.map(|(_, token)| token).collect()
}

/// The name after `as` in an import.
pub(crate) fn alias_of(import: &ast::Import) -> Option<SyntaxToken> {
    // The word `as` is a name everywhere else, and stands after the path.
    import.path().nth(path_of(import).len() + 1)
}

/// The token before `token` that is no comment or space.
fn code_before(token: &SyntaxToken) -> Option<SyntaxToken> {
    let mut before = token.prev_token();
    while let Some(found) = before {
        if !found.kind().is_trivia() {
            return Some(found);
        }
        before = found.prev_token();
    }
    None
}

/// The record that a name creates, as `Circle` or `Shape.Circle` before `{`.
fn record_of(name: &SyntaxNode) -> Option<SyntaxNode> {
    let parent = name.parent()?;
    (parent.kind() == SyntaxKind::RecordExpr).then_some(parent)
}

/// Whether a name says what a declaration does: a clause for an operation, or the trait or a
/// function of an implementation.
fn implements(token: &SyntaxToken, parent: &SyntaxNode) -> bool {
    if let Some(clause) = ast::Clause::cast(parent.clone()) {
        return clause.operation().as_ref() == Some(token);
    }
    if parent.kind() == SyntaxKind::Fn {
        let around = parent.ancestors().nth(2);
        return around.is_some_and(|around| around.kind() == SyntaxKind::Impl);
    }
    let implementation = parent.parent().and_then(ast::Impl::cast);
    let name = implementation.and_then(|implementation| implementation.trait_name());
    name.is_some_and(|name| name.syntax() == parent)
}

/// Where the type parameter that a name stands for is declared.
fn type_parameter(token: &SyntaxToken) -> Option<SyntaxToken> {
    if token.kind() != SyntaxKind::UpperIdent {
        return None;
    }
    let mut lists = token
        .parent_ancestors()
        .flat_map(|node| node.children().filter_map(ast::GenericParams::cast));
    lists.find_map(|list| {
        let mut names = list.params().filter_map(|parameter| parameter.name());
        names.find(|name| name.text() == token.text())
    })
}

pub(crate) fn is_identifier(token: &SyntaxToken) -> bool {
    matches!(
        token.kind(),
        SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
    )
}

/// The names in a part of a file, in the order of the text.
pub(crate) fn identifiers(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    asterion_syntax::descendant_tokens(node).filter(is_identifier)
}
