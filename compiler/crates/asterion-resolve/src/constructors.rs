//! What creates a value, such as `Order`, `Open`, or `order.Status.Open` (TYP-40).

use std::slice;

use asterion_diag::{ErrorReported, Location, Report};
use asterion_span::{Anchor, FileId, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::paths;
use crate::lowering::{self, After, Lowering};
use crate::modules::elsewhere::Missing;
use crate::modules::item_tree::{Item, ItemKind};
use crate::modules::module_scope::ModuleScope;
use crate::modules::names::{Constructor, Definition, Names};
use crate::modules::other_names::Parts;
use crate::modules::{module_scope, other_names, suggest};
use crate::types::{Owner, TypeRef};

impl Lowering<'_> {
    pub(crate) fn constructor(
        &mut self,
        words: &[SyntaxToken],
    ) -> Result<Constructor, ErrorReported> {
        match words {
            [name] if name.kind() != SyntaxKind::SelfTypeKw => self.one_name(name),
            [module, name] if !paths::is_upper(module) => self.in_other_module(module, name),
            [owner @ .., name] if !owner.is_empty() => {
                let is_own = matches!(owner, [name] if name.kind() == SyntaxKind::SelfTypeKw);
                let owner = self.owner(owner)?;
                let found = self.variant_of(&owner, name)?;
                Ok(if is_own {
                    Constructor::Own(Some(self.symbol(name)))
                } else {
                    found
                })
            }
            [name] => self.own_type(name),
            _ => Err(self.missing(NodeId::ROOT)),
        }
    }

    /// Resolves `Self` as the name of a record, or of an `opaque` type that wraps another.
    fn own_type(&mut self, name: &SyntaxToken) -> Result<Constructor, ErrorReported> {
        let node = self.node(name.clone());
        let Some(ty) = self.self_type else {
            // In a trait, or where `Self` has no meaning.
            self.owner(slice::from_ref(name))?;
            return Err(self.unknown_self(node));
        };
        let report = match self.types[ty].content {
            TypeRef::Error(error) => return Err(error),
            TypeRef::Param(_) => return Err(self.unknown_self(node)),
            TypeRef::Named(id, _) => {
                let item = self.names.program.item(id);
                if item.is_some_and(|item| item.is_created_by_name(self.item.file)) {
                    return Ok(Constructor::Own(None));
                }
                let place = self.place(node);
                creates_nothing(Definition::Type(id), name.text(), &self.names, place)
            }
            TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Associated(..)
            | TypeRef::Chosen(..)
            | TypeRef::Own(_)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..)
            | TypeRef::Row(_) => None,
        };
        let report = report.unwrap_or_else(|| {
            let message = "`Self` is a type, not a value";
            Report::new(SpecRule::MOD_24, self.place(node), message)
        });
        Err(self.diagnostics.error(report))
    }

    fn unknown_self(&mut self, node: NodeId) -> ErrorReported {
        let message = "`Self` cannot be created here, because it can be any type that implements \
                       the trait; take the value as a parameter";
        self.error(SpecRule::TYP_19, node, message)
    }

    fn one_name(&self, name: &SyntaxToken) -> Result<Constructor, ErrorReported> {
        let name = self.symbol(name);
        let item = match self.names.find(name) {
            Some(Definition::Error(error)) => return Err(error),
            Some(Definition::Type(id)) => self.names.program.item(id),
            _ => None,
        };
        Ok(match item {
            Some(item) if item.is_created_by_name(self.item.file) => Constructor::Type(item.id),
            _ => Constructor::Unqualified {
                name,
                fallback: self.names.owner_of_variant(name),
            },
        })
    }

    /// Resolves `order.Order`.
    fn in_other_module(
        &mut self,
        module: &SyntaxToken,
        name: &SyntaxToken,
    ) -> Result<Constructor, ErrorReported> {
        let file = self.module(module)?;
        let symbol = self.symbol(name);
        let place = self.place(self.node(name.clone()));
        if self.names.program.given(file, symbol).is_none() {
            let owners = visible_types(&self.names, file, self.item.file);
            let mut owners = owners.into_iter();
            if let Some(owner) = owners.find(|item| item.variants(self.item.file).contains(&symbol))
            {
                let (module, name) = (module.text(), name.text());
                let message = format!("`{name}` is a variant, so write its type before it");
                let owner = self.text(owner.id.name);
                let report = Report::new(SpecRule::TYP_40, place, message)
                    .note(format!("write `{module}.{owner}.{name}`"));
                return Err(self.diagnostics.error(report));
            }
        }
        let item = self.item_of(module, name)?;
        if item.is_created_by_name(self.item.file) {
            return Ok(Constructor::Type(item.id));
        }
        let report = creates_nothing(
            module_scope::definition(item),
            name.text(),
            &self.names,
            place,
        );
        Err(match report {
            Some(report) => self.diagnostics.error(report),
            None => self.missing(self.node(name.clone())),
        })
    }

    fn variant_of(
        &mut self,
        owner: &Owner,
        name: &SyntaxToken,
    ) -> Result<Constructor, ErrorReported> {
        let item = match owner {
            Owner::Definition(Definition::Error(error)) => return Err(*error),
            Owner::Definition(Definition::Type(item)) => self.names.program.item(*item),
            Owner::Definition(_) | Owner::Param(_) => None,
        };
        let symbol = self.symbol(name);
        let variants = item.map_or(&[][..], |item| item.variants(self.item.file));
        // The checker finds out which type an alias stands for, and whether it has the variant.
        if let Some(item) = item
            && (variants.contains(&symbol) || item.is_alias())
        {
            return Ok(Constructor::Variant {
                of: item.id,
                name: symbol,
            });
        }
        let message = format!("this type has no variant called `{}`", name.text());
        let place = self.place(self.node(name.clone()));
        let report = Report::new(SpecRule::TYP_40, place, message);
        let (program, file) = (&self.names.program, self.item.file);
        let report = match item {
            Some(item) => other_names::with_variant(report, name.text(), item, program, file),
            None => report,
        };
        Err(self.diagnostics.error(report))
    }
}

/// The types in the module `file` that code in the file `from` can name.
fn visible_types<'a>(names: &Names<'a>, file: FileId, from: FileId) -> Vec<&'a Item> {
    let given = names.program.all_given(file).into_iter();
    let given = given.filter(|given| given.is_for(from, names.program.modules));
    given.map(|given| given.item).collect()
}

/// The report about [`Constructor::Unqualified`] if neither the expected type nor the module says
/// which type it belongs to.
pub fn unknown_variant(name: Symbol, names: &Names<'_>, place: Anchor) -> Report {
    let text = names.program.text(name);
    let found = names.find(name);
    let location = Location::Node(place);
    let variants = variants_in_scope(names, place.item.file);
    let mut options: Vec<String> = Vec::new();
    for (owner, variant) in &variants {
        if *variant == name {
            options.push(format!("{owner}.{text}"));
        }
    }
    if !options.is_empty() {
        let message =
            format!("`{text}` can be a variant of several types here, so write the type before it");
        let quoted: Vec<_> = options.iter().map(|name| format!("`{name}`")).collect();
        let report = Report::new(SpecRule::TYP_40, location, message)
            .note(format!("write {}", quoted.join(" or ")));
        let report = suggest::with_names(report, &text, &options);
        // A trait, an effect, or a type is not a value, so it does not hide the variant.
        return match found.and_then(kind) {
            Some(what) => report.note(format!("`{text}` is also {what}, which is not a value")),
            None => report,
        };
    }
    if let Some(report) = found.and_then(|found| creates_nothing(found, &text, names, location)) {
        return report;
    }
    let message = format!("there is no type or variant called `{text}` here");
    let report = Report::new(SpecRule::MOD_24, location, message);
    let missing = Missing::used(names.program, place.item.file, name);
    if let Some(advice) = missing.other_name_of_known(Parts::Included) {
        return advice.on(report);
    }
    if let Some(report) =
        lowering::not_imported(names, place.item.file, name, After::Other, location)
    {
        return report;
    }
    if let Some(advice) = missing.other_name() {
        return advice.on(report);
    }
    let own = names.own.names().iter();
    let prelude = names.prelude.into_iter().flat_map(ModuleScope::names);
    let variants = variants.iter().map(|(_, variant)| variant);
    let candidates = own.chain(prelude).chain(variants);
    let candidates = candidates
        .map(|name| names.program.text(*name))
        .filter(|name| name.starts_with(|first: char| first.is_ascii_uppercase()));
    suggest::did_you_mean(report, &text, candidates)
}

/// All variants of types that the module can name, each with the name of its type. Types of the
/// module itself come first, then those of the prelude, then those of imported modules.
fn variants_in_scope(names: &Names<'_>, from: FileId) -> Vec<(String, Symbol)> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    let mut add = |item: &Item, owner: String| {
        if !seen.contains(&item.id) {
            seen.push(item.id);
            let variants = item.variants(from).iter();
            found.extend(variants.map(|variant| (owner.clone(), *variant)));
        }
    };
    let scope = || names.own.names().iter();
    let prelude = names.prelude.into_iter().flat_map(ModuleScope::names);
    let visible = scope().chain(prelude);
    for name in visible {
        if let Some(Definition::Type(id)) = names.find(*name)
            && let Some(item) = names.program.item(id)
        {
            add(item, names.program.text(*name));
        }
    }
    for name in scope() {
        if let Some(Definition::Module(file)) = names.own.find(*name) {
            let module = names.program.text(*name);
            for item in visible_types(names, file, from) {
                let owner = names.program.text(item.id.name);
                add(item, format!("{module}.{owner}"));
            }
        }
    }
    found
}

/// The message about code that looks into the `opaque` type `name` of another module.
#[must_use]
pub fn opaque_type(name: &str) -> String {
    format!(
        "`{name}` is `opaque`: only the module that declares it can create one or read its fields"
    )
}

/// The report about the name of a type, trait, or effect where a value is needed.
fn creates_nothing(
    definition: Definition,
    text: &str,
    names: &Names<'_>,
    place: Location,
) -> Option<Report> {
    if let (Definition::Type(id), Location::Node(anchor)) = (definition, place)
        && let Some(item) = names.program.item(id)
        && !item.is_open_to(anchor.item.file)
    {
        let report = Report::new(SpecRule::MOD_14, place, opaque_type(text));
        let advice = made_by(id, text, names, anchor.item.file);
        return Some(advice.into_iter().fold(report, Report::note));
    }
    let what = kind(definition)?;
    let message = format!("`{text}` is {what}, not a value");
    Some(Report::new(SpecRule::MOD_24, place, message))
}

/// The functions that make a value of an `opaque` type, if its module has no other type that they could
/// be for.
fn made_by(ty: ItemId, text: &str, names: &Names<'_>, from: FileId) -> Option<String> {
    let others = visible_types(names, ty.file, from).into_iter();
    let mut others = others.filter(|item| matches!(item.kind, ItemKind::Type(..)) && item.id != ty);
    if others.next().is_some() {
        return None;
    }
    let program = names.program;
    let is_there = |name: &&str| {
        let given = program.given(ty.file, program.symbols.intern(name));
        given.is_some_and(|given| given.is_for(from, program.modules))
    };
    let functions = ["new", "from_array", "parse"].into_iter().filter(is_there);
    let calls: Vec<_> = functions
        .map(|name| format!("{text}.{name}(...)"))
        .collect();
    (!calls.is_empty()).then(|| format!("write {}", suggest::either(&calls)))
}

/// What a name that is not a value is: `a trait`.
fn kind(definition: Definition) -> Option<&'static str> {
    match definition {
        Definition::Type(_) | Definition::Primitive(_) | Definition::Array => Some("a type"),
        Definition::Trait(_) => Some("a trait"),
        Definition::Effect(_) => Some("an effect"),
        Definition::Module(_)
        | Definition::Function(_)
        | Definition::Const(_)
        | Definition::Error(_) => None,
    }
}
