//! What other packages can see of a package, written out so that two versions can be compared
//! (PKG-14).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use asterion_resolve::{
    Abstraction, Bound, FunctionSignature, Generic, Implementation, ItemKind, Mode, Modules,
    PackageId, Payload, Row, Signature, SignatureKind, Trait, TypeDefinition, TypeId, TypeRef,
    Visibility,
};
use asterion_span::ItemId;

use crate::project::Project;

/// The public declarations of a package. Names of type parameters and the order of effects are
/// left out, because they do not matter to code that uses the package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surface {
    /// Each declaration by its name with its module, such as `domain/order.Order`, and what it
    /// looks like from outside.
    pub(crate) declarations: BTreeMap<String, String>,
    /// Whether the package contains `extern` declarations.
    pub(crate) has_foreign_code: bool,
    /// The system effects that its public functions use.
    pub(crate) system_effects: BTreeSet<String>,
    /// The dependencies whose declarations appear in its public declarations, each with the
    /// versions that it is compatible with, such as `1.x`.
    pub(crate) dependencies: BTreeMap<String, String>,
}

/// What is needed to write out a declaration.
#[derive(Clone, Copy)]
pub(crate) struct View<'program> {
    pub(crate) project: &'program Project<'program>,
    /// The packages whose declarations were written out so far.
    pub(crate) named: &'program RefCell<BTreeSet<PackageId>>,
    pub(crate) modules: &'program Modules,
    pub(crate) signatures: &'program dyn Fn(ItemId) -> Option<&'program Signature>,
}

impl View<'_> {
    /// Adds what the declaration `id` shows to other packages.
    pub(crate) fn add(&self, id: ItemId, signature: &Signature, surface: &mut Surface) {
        if self.modules.package_of(id.file) != PackageId::PROGRAM {
            return;
        }
        let Some(item) = self.project.item(id) else {
            return;
        };
        if let ItemKind::ExternFunction(_) = item.kind {
            surface.has_foreign_code = true;
        }
        let writer = Writer {
            view: *self,
            signature,
        };
        if let SignatureKind::Impl(implementation) = &signature.kind {
            let written = writer.implementation(implementation);
            surface.declarations.extend(written);
            return;
        }
        if item.visibility != Visibility::Public {
            return;
        }
        let name = self.name(id);
        let is_opaque = matches!(item.kind, ItemKind::Type(_, Abstraction::Opaque));
        let generics = writer.generics(&signature.generics);
        let text = match &signature.kind {
            SignatureKind::Function(function) => {
                // Functions of traits are written with their trait.
                if signature.enclosing.is_some() {
                    return;
                }
                format!("fn{generics}{}", writer.function(function))
            }
            SignatureKind::Const(ty) => format!("let: {}", writer.ty(*ty)),
            SignatureKind::Type(..) if is_opaque => format!("opaque type{generics}"),
            SignatureKind::Type(definition, _) => {
                format!("type{generics} = {}", writer.definition(definition))
            }
            SignatureKind::Effect(operations) => {
                let operations = operations.iter().map(|operation| {
                    let name = self.project.text(operation.name);
                    format!("fn {name}{}", writer.function(&operation.function))
                });
                format!("effect{generics} {{ {} }}", sorted(operations).join("; "))
            }
            SignatureKind::Trait(declared) => {
                let defaults = writer.defaults(&name, declared);
                surface.declarations.extend(defaults);
                format!("trait{generics}{}", writer.declared_trait(declared))
            }
            SignatureKind::Impl(_) | SignatureKind::Test | SignatureKind::Unsupported => return,
        };
        surface.declarations.insert(name, text);
    }

    /// The name of a declaration with its module, such as `domain/order.Order`.
    fn name(&self, id: ItemId) -> String {
        let name = self.project.text(id.name);
        self.named
            .borrow_mut()
            .insert(self.modules.package_of(id.file));
        match self.modules.path_of(id.file) {
            Some(module) => format!("{module}.{name}"),
            None => name,
        }
    }

    /// Whether other packages can name the declaration.
    fn is_public(&self, id: ItemId) -> bool {
        let is_other = self.modules.package_of(id.file) != PackageId::PROGRAM;
        let item = self.project.item(id);
        is_other || item.is_some_and(|item| item.visibility == Visibility::Public)
    }
}

/// Writes out the parts of one declaration.
struct Writer<'program, 'view> {
    view: View<'program>,
    signature: &'view Signature,
}

impl Writer<'_, '_> {
    fn ty(&self, id: TypeId) -> String {
        match &self.signature.types[id].content {
            TypeRef::Error(_) => "?".to_owned(),
            TypeRef::Primitive(primitive) => primitive.name().to_owned(),
            TypeRef::Array(element) => format!("Array[{}]", self.ty(*element)),
            TypeRef::Named(item, arguments) => {
                format!("{}{}", self.view.name(*item), self.arguments(arguments))
            }
            TypeRef::Param(parameter) => format!("#{}", parameter.position()),
            TypeRef::Associated(parameter, name) => {
                format!(
                    "#{}.{}",
                    parameter.position(),
                    self.view.project.text(*name)
                )
            }
            TypeRef::Own(own) => self.ty(*own),
            TypeRef::Chosen(own, _, name) => {
                format!("{}.{}", self.ty(*own), self.view.project.text(*name))
            }
            TypeRef::Tuple(parts) => format!("({})", self.types(parts)),
            TypeRef::Function(function) => {
                let parameters = self.types(&function.parameters);
                let result = self.ty(function.result);
                format!(
                    "fn({parameters}) -> {result}{}",
                    self.row(&function.effects)
                )
            }
            TypeRef::WithModes(modes, inner) => {
                let modes: Vec<_> = modes.iter().map(|mode| mode_name(*mode)).collect();
                format!("{} {}", modes.join(" "), self.ty(*inner))
            }
            TypeRef::Row(row) => format!("({})", self.effects(row).join(", ")),
        }
    }

    fn types(&self, types: &[TypeId]) -> String {
        let types: Vec<_> = types.iter().map(|ty| self.ty(*ty)).collect();
        types.join(", ")
    }

    fn arguments(&self, arguments: &[TypeId]) -> String {
        if arguments.is_empty() {
            String::new()
        } else {
            format!("[{}]", self.types(arguments))
        }
    }

    /// The effects of a row, sorted, because their order means nothing.
    fn effects(&self, row: &Row) -> Vec<String> {
        let effects = row.effects.iter().map(|effect| {
            let arguments = self.arguments(&effect.arguments);
            format!("{}{arguments}", self.view.name(effect.effect))
        });
        let variable = row.variable.iter();
        let variable = variable.map(|variable| format!("#{}", variable.position()));
        sorted(effects.chain(variable))
    }

    fn row(&self, row: &Row) -> String {
        let effects = self.effects(row);
        if effects.is_empty() {
            String::new()
        } else {
            format!(" does {}", effects.join(", "))
        }
    }

    /// Parameters can be passed by name (EXP-08), so their names are part of a function.
    fn function(&self, function: &FunctionSignature) -> String {
        let parameters = function.parameters.iter().map(|parameter| {
            let name = self.view.project.text(parameter.name);
            format!("{name}: {}", self.ty(parameter.ty))
        });
        let parameters: Vec<_> = parameters.collect();
        let result = self.ty(function.result);
        let effects = self.row(&function.effects);
        format!("({}) -> {result}{effects}", parameters.join(", "))
    }

    fn generics(&self, generics: &[Generic]) -> String {
        if generics.is_empty() {
            return String::new();
        }
        let generics = generics.iter().map(|generic| {
            let bounds: Vec<_> = generic
                .bounds
                .iter()
                .map(|bound| self.bound(bound))
                .collect();
            if bounds.is_empty() {
                "_".to_owned()
            } else {
                format!("_: {}", sorted(bounds.into_iter()).join(" + "))
            }
        });
        format!("[{}]", generics.collect::<Vec<_>>().join(", "))
    }

    fn bound(&self, bound: &Bound) -> String {
        let name = bound.of.map_or("?".to_owned(), |of| self.view.name(of));
        let bindings = bound.bindings.iter().map(|binding| {
            let name = self.view.project.text(binding.name);
            format!("{name} = {}", self.ty(binding.ty))
        });
        let bindings = sorted(bindings);
        if bindings.is_empty() {
            name
        } else {
            format!("{name}[{}]", bindings.join(", "))
        }
    }

    fn definition(&self, definition: &TypeDefinition) -> String {
        let field = |name, ty| format!("{}: {}", self.view.project.text(name), self.ty(ty));
        match definition {
            TypeDefinition::Record(fields) => {
                let fields: Vec<_> = fields.iter().map(|one| field(one.name, one.ty)).collect();
                format!("{{ {} }}", fields.join(", "))
            }
            TypeDefinition::Sum(variants) => {
                let variants = variants.iter().map(|variant| {
                    let name = self.view.project.text(variant.name);
                    match &variant.payload {
                        Payload::Nothing => name,
                        Payload::Positional(types) => format!("{name}({})", self.types(types)),
                        Payload::Labeled(fields) => {
                            let fields = fields.iter().map(|one| field(one.name, one.ty));
                            format!("{name} {{ {} }}", fields.collect::<Vec<_>>().join(", "))
                        }
                    }
                });
                variants.collect::<Vec<_>>().join(" | ")
            }
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => self.ty(*ty),
        }
    }

    /// A trait without its functions that have code. A new function without code has to be in
    /// every implementation, so it changes the trait itself.
    fn declared_trait(&self, declared: &Trait) -> String {
        let required: Vec<_> = declared
            .required
            .iter()
            .map(|bound| self.bound(bound))
            .collect();
        let types = declared.types.iter();
        let types = types.map(|ty| format!("type {}", self.view.project.text(ty.name)));
        let members = declared.members.iter().filter(|member| !member.has_body);
        let members = members.filter_map(|member| self.member(member.item));
        let parts = sorted(types.chain(members));
        let required = if required.is_empty() {
            String::new()
        } else {
            format!(": {}", sorted(required.into_iter()).join(" + "))
        };
        format!("{required} {{ {} }}", parts.join("; "))
    }

    /// The functions of a trait that have code, each as a declaration of its own: adding one
    /// breaks nothing.
    fn defaults(&self, name: &str, declared: &Trait) -> Vec<(String, String)> {
        let members = declared.members.iter().filter(|member| member.has_body);
        let written = members.filter_map(|member| {
            let own = self.view.project.text(member.name);
            Some((format!("{name}.{own}"), self.member(member.item)?))
        });
        written.collect()
    }

    /// A function of a trait, with its own signature.
    fn member(&self, item: ItemId) -> Option<String> {
        let signature = (self.view.signatures)(item)?;
        let SignatureKind::Function(function) = &signature.kind else {
            return None;
        };
        let writer = Writer {
            view: self.view,
            signature,
        };
        let name = self.view.project.text(item.name);
        let generics = writer.generics(&signature.generics);
        Some(format!("fn {name}{generics}{}", writer.function(function)))
    }

    /// An implementation, if other packages can name both its trait and its type.
    fn implementation(&self, implementation: &Implementation) -> Option<(String, String)> {
        let of = implementation.of.ok()?;
        let is_public_type = match &self.signature.types[implementation.target].content {
            TypeRef::Named(item, _) => self.view.is_public(*item),
            TypeRef::Error(_) => false,
            TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Param(_)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..)
            | TypeRef::Row(_) => true,
        };
        if !self.view.is_public(of) || !is_public_type {
            return None;
        }
        let target = self.ty(implementation.target);
        let name = format!("impl {} for {target}", self.view.name(of));
        let types = implementation.types.iter().map(|binding| {
            let name = self.view.project.text(binding.name);
            format!("type {name} = {}", self.ty(binding.ty))
        });
        let generics = self.generics(&self.signature.generics);
        Some((
            name,
            format!("impl{generics} {{ {} }}", sorted(types).join("; ")),
        ))
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Local => "local",
        Mode::Kept => "kept",
        Mode::Unique => "unique",
        Mode::Once => "once",
    }
}

fn sorted(texts: impl Iterator<Item = String>) -> Vec<String> {
    let mut texts: Vec<_> = texts.collect();
    texts.sort();
    texts
}
