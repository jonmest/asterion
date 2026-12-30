//! What is at each place of the code, for the language server: the type of the code there, and
//! the declaration that a name refers to. Only [`analyze`](crate::analyze) makes it.

use asterion_check::{Checked, Creator, Ty, TyId};
use asterion_resolve::{
    Body, DefaultValue, EffectRef, Expr, ExprId, LocalId, Parameter, Pattern, PatternId, Signature,
    SignatureKind, TraitNames, TypeRef,
};
use asterion_span::{
    Anchor, FileId, ItemId, NodeId, Span, Symbol, TextRange, TextSize, UnorderedMap, UnorderedSet,
};
use asterion_syntax::ast::Item;

use crate::files::File;
use crate::project::checking::{FindChecked, Known};
use crate::project::completion::{Kept, Owner};
use crate::project::editor::{self, Inlay, tokens};
use crate::project::outline::{self, Outline};
use crate::project::places::{self, Referred};
use crate::project::{Project, Resolved};

/// What the language server can ask about the code of a program.
#[derive(Debug, Default)]
pub struct Index {
    /// In the order in which they start.
    pub(crate) entries: UnorderedMap<FileId, Vec<Spot>>,
    /// The last place that each of these entries or one before it reaches.
    reach: UnorderedMap<FileId, Vec<TextSize>>,
    outlines: UnorderedMap<FileId, Vec<Outline>>,
    inlays: UnorderedMap<FileId, Vec<Inlay>>,
    /// What completion needs of the program, which only [`analyze`](crate::analyze) keeps.
    pub(crate) kept: Option<Kept>,
}

/// Something at a place in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    /// The place.
    pub range: TextRange,
    /// The name of a variable or parameter.
    pub name: Option<String>,
    /// The type of the code, as the language writes it.
    pub ty: Option<String>,
    /// The declaration or variable that it refers to.
    pub referred: Option<Referred>,
    /// The type of the code, as far as completion needs it.
    pub(crate) owner: Option<Owner>,
}

impl Index {
    /// The innermost entry at `offset` of `file`: the one with the shortest range that contains
    /// it, where the end of a range counts as inside, so that the place right after a name finds
    /// the name.
    #[must_use]
    pub fn at(&self, file: FileId, offset: TextSize) -> Option<&Spot> {
        let entries = self.entries.get(&file)?;
        let begun = entries.partition_point(|entry| entry.range.start() <= offset);
        let reach = self.reach.get(&file)?.iter();
        // From the last one that has begun back to where none reaches the place any more.
        let near = entries.iter().zip(reach).take(begun).rev();
        let near = near.take_while(|(_, reach)| **reach >= offset);
        let near = near.map(|(entry, _)| entry);
        let around = near.filter(|entry| entry.range.contains_inclusive(offset));
        around.min_by_key(|entry| entry.range.len())
    }

    /// Puts the entries of a file into order, for `at`.
    fn sort(&mut self, file: FileId) {
        let entries = self.entries.or_default(file);
        entries.sort_by_key(|entry| entry.range.start());
        let ends = entries.iter().scan(TextSize::default(), |reach, entry| {
            *reach = (*reach).max(entry.range.end());
            Some(*reach)
        });
        self.reach.insert(file, ends.collect());
    }

    /// All entries of `file`, in the order in which they start.
    #[must_use]
    pub fn spots(&self, file: FileId) -> &[Spot] {
        self.entries.get(&file).map_or(&[], Vec::as_slice)
    }

    /// The declarations of `file`, as a tree.
    #[must_use]
    pub fn outline(&self, file: FileId) -> &[Outline] {
        self.outlines.get(&file).map_or(&[], Vec::as_slice)
    }

    /// The type and effect hints of `file`, in the order of the text.
    #[must_use]
    pub fn inlays(&self, file: FileId) -> &[Inlay] {
        self.inlays.get(&file).map_or(&[], Vec::as_slice)
    }
}

/// What is known about one declaration with code while its entries are made.
pub(crate) struct Declared<'program> {
    pub(crate) file: &'program File,
    pub(crate) item: ItemId,
    pub(crate) signature: &'program Signature,
    pub(crate) context: asterion_check::Context<'program>,
    pub(crate) checked: Option<&'program Checked>,
}

/// Makes the index of the files that the project is about.
pub(crate) fn build<'program>(
    project: &'program Project<'program>,
    known: Known<'program>,
    declarations: &[Resolved<'program>],
    checked: &FindChecked<'program>,
) -> Index {
    let mut index = Index::default();
    let modules = project.modules();
    let mut wanted = UnorderedSet::default();
    for file in project.indexed() {
        wanted.insert(file.id);
        index.outlines.insert(file.id, outline::of(file.syntax()));
        let imports = imports(project, &modules, file);
        index.entries.insert(file.id, imports);
    }
    let mut builder = Builder {
        project,
        found: UnorderedMap::default(),
    };
    let declarations = declarations.iter();
    let wanted = declarations.filter(|declaration| wanted.contains(&declaration.item.file));
    for declaration in wanted {
        // What `deriving (Remote)` wrote has no places of its own in the file (PRG-20).
        let item = project.item(declaration.item);
        if item.is_some_and(|item| item.written_for.is_some()) {
            continue;
        }
        let file = project.file(declaration.item.file);
        let declared = Declared {
            file,
            item: declaration.item,
            signature: declaration.signature,
            context: known.context(declaration),
            checked: checked(declaration.item),
        };
        let mut entries = builder.signature(&declared);
        if let (Some(body), Some(_)) = (declaration.body, declared.checked) {
            entries.extend(builder.body(&declared, body));
        }
        let hints = editor::inlay::hints(&declared, declaration.body, &entries);
        index.entries.or_default(file.id).extend(entries);
        index.inlays.or_default(file.id).extend(hints);
    }
    for file in project.indexed() {
        index.sort(file.id);
    }
    index
}

/// The imported modules of a file, and the names that it imports from them.
fn imports(project: &Project<'_>, modules: &asterion_resolve::Modules, file: &File) -> Vec<Spot> {
    let mut entries = Vec::new();
    for import in file.syntax().imports() {
        let path = tokens::path_of(&import);
        let (Some(first), Some(last)) = (path.first(), path.last()) else {
            continue;
        };
        let range = TextRange::new(first.text_range().start(), last.text_range().end());
        let path: Vec<_> = path.iter().map(|token| token.text().to_owned()).collect();
        let path = path.join("/");
        let Some(target) = modules.find_from(file.id, &path) else {
            continue;
        };
        let target = project.file(target);
        let referred = Referred {
            place: Some(Span {
                file: target.id,
                range: TextRange::empty(TextSize::default()),
            }),
            header: format!("import {path}"),
            doc: String::new(),
        };
        entries.push(spot(range, None, None, Some(referred)));
        let names = import.names().into_iter().flat_map(|list| list.names());
        for name in names {
            let Some(token) = name.upper().or_else(|| name.lower()) else {
                continue;
            };
            let referred = declared_in(project, modules, target.id, token.text());
            entries.push(spot(token.text_range(), None, None, referred));
        }
    }
    entries
}

/// The declaration called `name` of a module, or the one that it passes on.
fn declared_in(
    project: &Project<'_>,
    modules: &asterion_resolve::Modules,
    module: FileId,
    name: &str,
) -> Option<Referred> {
    let (tree, none) = (|file| project.tree(file), TraitNames::default());
    let program = project.names(modules, &tree, &|_, _| true, &none);
    let given = program.given(module, project.symbols.find(name)?)?;
    let item = given.item.id;
    places::referred(project.file(item.file), item, None)
}

fn spot(
    range: TextRange,
    name: Option<String>,
    ty: Option<String>,
    referred: Option<Referred>,
) -> Spot {
    Spot {
        range,
        name,
        ty,
        referred,
        owner: None,
    }
}

/// Makes the entries of declarations.
struct Builder<'program> {
    project: &'program Project<'program>,
    /// What was found out about each declaration that code refers to, as many places refer to
    /// the same ones.
    found: UnorderedMap<Target, Option<Referred>>,
}

/// A declaration, or a part of it with a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Target {
    item: ItemId,
    member: Option<Symbol>,
}

impl Builder<'_> {
    /// The name of a declaration, and the types and effects in its signature.
    fn signature(&mut self, declared: &Declared<'_>) -> Vec<Spot> {
        let mut entries = Vec::new();
        let mut declarations = declared.file.declarations().iter();
        let declaration = declarations.find(|declaration| declaration.id == declared.item);
        // Code that `deriving` writes has the place of the type, which has an entry of its own.
        let is_type = matches!(declared.signature.kind, SignatureKind::Type(..));
        let is_derived = declaration
            .is_some_and(|declaration| matches!(declaration.syntax, Item::TypeDecl(_)) && !is_type);
        let is_implementation = matches!(declared.signature.kind, SignatureKind::Impl(_));
        if !is_derived
            && !is_implementation
            && let Some(referred) = places::referred(declared.file, declared.item, None)
            && let Some(place) = &referred.place
        {
            let range = place.range;
            entries.push(spot(range, None, None, Some(referred)));
        }
        for (_, written) in declared.signature.types.iter() {
            entries.extend(self.written_type(declared, &written.content, written.node));
        }
        if let SignatureKind::Function(function) = &declared.signature.kind {
            for effect in &function.effects.effects {
                entries.extend(self.effect(declared, effect));
            }
            for parameter in &function.parameters {
                entries.extend(self.default_value(declared, parameter));
            }
        }
        entries
    }

    /// The name in a default value: a variant, a top-level `let`, or the function of a tag.
    // [EXP-65]
    fn default_value(&mut self, declared: &Declared<'_>, parameter: &Parameter) -> Option<Spot> {
        let default = parameter.default?;
        let referred = match default.value {
            DefaultValue::Constant(item) | DefaultValue::Tagged { tag: item, .. } => {
                self.item(item, None)
            }
            DefaultValue::Variant(name) => {
                let TypeRef::Named(of, _) = declared.signature.types[parameter.ty].content else {
                    return None;
                };
                self.item(of, Some(name))
            }
            DefaultValue::Literal(_)
            | DefaultValue::Negative(_)
            | DefaultValue::Empty
            | DefaultValue::Caller
            | DefaultValue::Error(_) => None,
        };
        Some(spot(range(declared, default.name?)?, None, None, referred))
    }

    /// A type that is written in the code, if it names a declaration.
    fn written_type(
        &mut self,
        declared: &Declared<'_>,
        ty: &TypeRef,
        node: NodeId,
    ) -> Option<Spot> {
        let TypeRef::Named(item, _) = ty else {
            return None;
        };
        let range = range(declared, node)?;
        Some(spot(range, None, None, self.item(*item, None)))
    }

    fn effect(&mut self, declared: &Declared<'_>, effect: &EffectRef) -> Option<Spot> {
        let range = range(declared, effect.node)?;
        Some(spot(range, None, None, self.item(effect.effect, None)))
    }

    /// The code of a declaration: its expressions, patterns, parameters, and written types.
    fn body(&mut self, declared: &Declared<'_>, body: &Body) -> Vec<Spot> {
        let mut entries = Vec::new();
        for (id, expression) in body.expressions.iter() {
            entries.extend(self.expression(declared, body, id, &expression.content));
            // The effects in the clauses of `handle`.
            if let Expr::Handle { clauses, .. } = &expression.content {
                let effects = clauses
                    .iter()
                    .filter_map(|clause| clause.effect.as_ref().ok());
                let effects: Vec<_> = effects.collect();
                for effect in effects {
                    entries.extend(self.effect(declared, effect));
                }
            }
        }
        for (id, pattern) in body.patterns.iter() {
            entries.extend(self.pattern(declared, body, id, &pattern.content));
        }
        for local in &body.parameters {
            entries.extend(local_entry(declared, body, *local));
        }
        for (_, written) in body.types.iter() {
            entries.extend(self.written_type(declared, &written.content, written.node));
        }
        entries
    }

    fn expression(
        &mut self,
        declared: &Declared<'_>,
        body: &Body,
        id: ExprId,
        expression: &Expr,
    ) -> Option<Spot> {
        let checked = declared.checked?;
        let range = range(declared, body.expressions[id].node)?;
        let found_ty = checked.expressions.get(&id).copied();
        let ty = found_ty.map(|ty| type_text(declared, ty));
        let owner = found_ty.and_then(|ty| owner(declared, ty));
        if let Expr::Local(local) = expression {
            let mut found = local_entry(declared, body, *local)?;
            found.range = range;
            found.ty = ty.or(found.ty);
            found.owner = owner.or(found.owner);
            return Some(found);
        }
        let referred = self.referred_by(declared, id, expression);
        let mut found = spot(range, None, ty, referred);
        found.owner = owner;
        Some(found)
    }

    /// What an expression refers to.
    fn referred_by(
        &mut self,
        declared: &Declared<'_>,
        id: ExprId,
        expression: &Expr,
    ) -> Option<Referred> {
        let checked = declared.checked?;
        let used = checked.functions.get(&id).map(|used| used.item);
        if let Expr::Function(item) | Expr::Const(item) = expression {
            return self.item(used.unwrap_or(*item), None);
        }
        if let Expr::FunctionOf { .. } | Expr::MethodCall { .. } = expression {
            return self.item(used?, None);
        }
        if let Expr::Constructor(_) | Expr::Record { .. } = expression {
            return self.creator(checked.created.get(&id)?);
        }
        if let Expr::Operation { effect, name } = expression {
            return self.item(*effect, Some(*name));
        }
        if let Expr::Field { value, name } = expression {
            let ty = checked.expressions.get(value)?;
            let Ty::Named(item, _) = checked.types.get(*ty) else {
                return None;
            };
            return self.item(*item, Some(*name));
        }
        None
    }

    fn pattern(
        &mut self,
        declared: &Declared<'_>,
        body: &Body,
        id: PatternId,
        pattern: &Pattern,
    ) -> Option<Spot> {
        let checked = declared.checked?;
        let range = range(declared, body.patterns[id].node)?;
        let found_ty = checked.patterns.get(&id).copied();
        let ty = found_ty.map(|ty| type_text(declared, ty));
        if let Pattern::Variable(local, _) = pattern {
            let mut found = local_entry(declared, body, *local)?;
            found.range = range;
            found.ty = ty.or(found.ty);
            found.owner = found_ty.and_then(|ty| owner(declared, ty)).or(found.owner);
            return Some(found);
        }
        let referred = match checked.expected.get(&id) {
            Some(creator) => self.creator(creator),
            None => None,
        };
        Some(spot(range, None, ty, referred))
    }

    /// The type or variant that creates a value.
    fn creator(&mut self, creator: &Creator) -> Option<Referred> {
        self.item(creator.item, creator.variant)
    }

    /// A declaration, or a part of it with the name `member`.
    fn item(&mut self, item: ItemId, member: Option<Symbol>) -> Option<Referred> {
        let target = Target { item, member };
        if let Some(found) = self.found.get(&target) {
            return found.clone();
        }
        let file = self.project.file(item.file);
        let member = member.map(|member| self.project.text(member));
        let found = (file.id == item.file)
            .then(|| places::referred(file, item, member.as_deref()))
            .flatten();
        self.found.insert(target, found.clone());
        found
    }
}

/// A variable or parameter where it is declared.
fn local_entry(declared: &Declared<'_>, body: &Body, local: LocalId) -> Option<Spot> {
    let checked = declared.checked?;
    let variable = &body.locals[local];
    let range = range(declared, variable.node)?;
    let found_ty = checked.locals.get(&local).copied();
    let ty = found_ty.map(|ty| type_text(declared, ty));
    let referred = Referred {
        place: Some(Span {
            file: declared.file.id,
            range,
        }),
        ..Referred::default()
    };
    let name = text(declared, variable.name);
    let mut found = spot(range, Some(name), ty, Some(referred));
    found.owner = found_ty.and_then(|ty| owner(declared, ty));
    Some(found)
}

/// What completion needs to know of a type: the declaration or built-in type whose module has its
/// functions.
fn owner(declared: &Declared<'_>, ty: TyId) -> Option<Owner> {
    let types = &declared.checked?.types;
    match types.get(ty) {
        Ty::Named(item, _) => Some(Owner::Named(*item)),
        Ty::Primitive(primitive) => Some(Owner::Primitive(*primitive)),
        Ty::Array(_) => Some(Owner::Array),
        Ty::Error(_)
        | Ty::Param(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function(_)
        | Ty::Row(_)
        | Ty::Effect(..)
        | Ty::Variable(_) => None,
    }
}

/// Where a node of a declaration is.
fn range(declared: &Declared<'_>, node: NodeId) -> Option<TextRange> {
    let anchor = Anchor {
        item: declared.item,
        node,
    };
    declared.file.parsed.find(anchor)
}

/// The text of a name.
fn text(declared: &Declared<'_>, symbol: Symbol) -> String {
    declared.context.names.program.symbols.text(symbol)
}

fn type_text(declared: &Declared<'_>, ty: TyId) -> String {
    let checked = declared.checked.map(|checked| &checked.types);
    let Some(types) = checked else {
        return String::new();
    };
    asterion_check::type_text(declared.context, &declared.signature.generics, types, ty)
}
