//! What other packages can see of a package, written out so that two versions can be compared
//! (PKG-14).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use asterion_resolve::{
    Abstraction, Bound, DefaultValue, Field, FunctionSignature, Generic, Implementation, ItemKind,
    Literal, Mode, Modules, Operation, PackageId, PackageTarget, ParamId, Payload, Row, Signature,
    SignatureKind, Trait, TypeDefinition, TypeId, TypeRef, Visibility,
};
use asterion_span::{FileId, ItemId};

use crate::project::Project;
use crate::surface::shapes;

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
    /// The functions of public traits that have no default body, by their names with their
    /// traits, such as `domain.T.show`.
    pub(crate) required_trait_functions: BTreeSet<String>,
    /// The parameters of each public function that has a parameter with a default value, as they
    /// are written in `declarations` (EXP-08).
    pub(crate) with_defaults: BTreeMap<String, Vec<String>>,
    /// The targets that each module with public declarations works on (PKG-03).
    pub(crate) targets: BTreeMap<String, BTreeSet<PackageTarget>>,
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
            params: Vec::new(),
        };
        if let SignatureKind::Impl(implementation) = &signature.kind {
            let written = writer.implementation(implementation);
            surface.declarations.extend(written);
            return;
        }
        if item.audience(self.modules) != Visibility::Public {
            return;
        }
        self.add_targets(self.modules.place_of(id), surface);
        let name = self.name(id);
        let is_opaque = matches!(item.kind, ItemKind::Type(_, Abstraction::Opaque));
        let generics = writer.generics(&signature.generics);
        let text = match &signature.kind {
            // Functions of traits are written with their trait.
            SignatureKind::Function(_) if signature.enclosing.is_some() => return,
            SignatureKind::Function(function) => {
                writer.public_function(&name, function, &generics, surface)
            }
            SignatureKind::Const(ty) => format!("let: {}", writer.ty(*ty)),
            SignatureKind::Type(..) if is_opaque => format!("opaque type{generics}"),
            // Its variants are the operations of the effect, which changes with it (PKG-14).
            SignatureKind::Type(..) if item.written_for.is_some() => {
                "type = the calls of the effect, written by `deriving (Remote)`".to_owned()
            }
            SignatureKind::Type(definition, _) => {
                format!("type{generics} = {}", writer.definition(definition))
            }
            SignatureKind::Effect(operations) => {
                let operations = operations
                    .iter()
                    .map(|operation| writer.operation(operation));
                format!("effect{generics} {{ {} }}", sorted(operations).join("; "))
            }
            SignatureKind::Trait(declared) => {
                surface
                    .declarations
                    .extend(writer.trait_functions(&name, declared));
                let required = writer.required_trait_functions(&name, declared);
                surface.required_trait_functions.extend(required);
                format!("trait{generics}{}", writer.declared_trait(declared))
            }
            // Others write the name in their rows, so what it stands for is part of it.
            SignatureKind::EffectName(row) => {
                format!("effect ={}", writer.row(row).replacen(" does", "", 1))
            }
            SignatureKind::Impl(_) | SignatureKind::Test | SignatureKind::Unsupported => return,
        };
        surface.declarations.insert(name, text);
    }

    /// Adds the targets of the module in `file` (PKG-03).
    fn add_targets(&self, file: FileId, surface: &mut Surface) {
        let module = self.modules.path_of(file).unwrap_or_default();
        let targets = self.modules.targets_of(file).unwrap_or_default();
        let all = surface.targets.entry(module.clone()).or_default();
        all.extend(targets);
    }

    /// The name of a declaration with its module, such as `domain/order.Order`. A declaration of
    /// another package starts with `@`, so that its name cannot be confused with an own module.
    pub(crate) fn name(&self, id: ItemId) -> String {
        let name = self.project.text(id.name);
        let package = self.modules.package_of(id.file);
        self.named.borrow_mut().insert(package);
        match self.modules.path_to(id) {
            Some(module) if package != PackageId::PROGRAM => format!("@{module}.{name}"),
            Some(module) => format!("{module}.{name}"),
            None => name,
        }
    }

    /// Whether other packages can name the declaration.
    fn is_public(&self, id: ItemId) -> bool {
        let is_other = self.modules.package_of(id.file) != PackageId::PROGRAM;
        let item = self.project.item(id);
        is_other || item.is_some_and(|item| item.audience(self.modules) == Visibility::Public)
    }
}

/// Writes out the parts of one declaration.
struct Writer<'program, 'view> {
    view: View<'program>,
    signature: &'view Signature,
    /// Where each type parameter goes after the type parameters are put in the order of the
    /// target type of an implementation. Empty when they stay where they are.
    params: Vec<ParamId>,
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
            TypeRef::Param(parameter) => format!("#{}", self.param(*parameter).position()),
            TypeRef::Associated(parameter, name) => {
                let position = self.param(*parameter).position();
                format!("#{position}.{}", self.view.project.text(*name))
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

    /// The effects of a row, sorted by their names and arguments, because their order means
    /// nothing.
    fn effects(&self, row: &Row) -> Vec<String> {
        let mut effects: Vec<(String, String)> = row
            .effects
            .iter()
            .map(|effect| {
                let name = self.view.name(effect.effect);
                (name, self.arguments(&effect.arguments))
            })
            .collect();
        effects.sort_by(
            |(left_name, left_arguments), (right_name, right_arguments)| {
                left_name
                    .cmp(right_name)
                    .then_with(|| left_arguments.cmp(right_arguments))
            },
        );
        let mut written: Vec<String> = effects
            .into_iter()
            .map(|(name, arguments)| format!("{name}{arguments}"))
            .collect();
        // Naming an effect twice means the same as naming it once.
        written.dedup();
        let variable = row.variable.iter();
        written.extend(variable.map(|variable| format!("#{}", self.param(*variable).position())));
        written
    }

    /// Where a type parameter goes in the written declaration.
    fn param(&self, parameter: ParamId) -> ParamId {
        self.params
            .get(parameter.position())
            .copied()
            .unwrap_or(parameter)
    }

    fn row(&self, row: &Row) -> String {
        let effects = self.effects(row);
        if effects.is_empty() {
            String::new()
        } else {
            format!(" does {}", effects.join(", "))
        }
    }

    /// An operation, with its own type parameters (EFF-02).
    fn operation(&self, operation: &Operation) -> String {
        let name = self.view.project.text(operation.name);
        let generics = self.generics(&operation.generics);
        format!("fn {name}{generics}{}", self.function(&operation.function))
    }

    /// Parameters can be passed by name, and left out if they have a default value (EXP-08), so
    /// their names and default values are part of a function.
    fn function(&self, function: &FunctionSignature) -> String {
        let parameters = self.parameters(function);
        let result = self.ty(function.result);
        let effects = self.row(&function.effects);
        format!("({}) -> {result}{effects}", parameters.join(", "))
    }

    /// A public function, which also notes the functions with default values in `surface`.
    fn public_function(
        &self,
        name: &str,
        function: &FunctionSignature,
        generics: &str,
        surface: &mut Surface,
    ) -> String {
        let parameters = self.parameters(function);
        if parameters.iter().any(|parameter| parameter.contains(" = ")) {
            surface.with_defaults.insert(name.to_owned(), parameters);
        }
        format!("fn{generics}{}", self.function(function))
    }

    /// The parameters of a function, each as `name: Type` or `name: Type = default`.
    fn parameters(&self, function: &FunctionSignature) -> Vec<String> {
        let parameters = function.parameters.iter().map(|parameter| {
            let name = self.view.project.text(parameter.name);
            let default = parameter.default;
            let default = default.map_or(String::new(), |default| self.default(default.value));
            format!("{name}: {}{default}", self.ty(parameter.ty))
        });
        parameters.collect()
    }

    fn default(&self, value: DefaultValue) -> String {
        let name = |name| self.view.project.text(name);
        let text = match value {
            DefaultValue::Literal(literal) => self.literal(literal),
            DefaultValue::Negative(literal) => format!("-{}", self.literal(literal)),
            DefaultValue::Variant(variant) => name(variant),
            DefaultValue::Empty => "[]".to_owned(),
            DefaultValue::Constant(item) => name(item.name),
            DefaultValue::Tagged { tag, text } => format!("{}{:?}", name(tag.name), name(text)),
            DefaultValue::Caller => "caller".to_owned(),
            DefaultValue::Error(_) => return String::new(),
        };
        format!(" = {text}")
    }

    fn literal(&self, literal: Literal) -> String {
        match literal {
            Literal::Integer { value, .. } => value.to_string(),
            Literal::Float { digits, .. } => self.view.project.text(digits),
            Literal::Char(value) => format!("{value:?}"),
            Literal::String(text) => format!("{:?}", self.view.project.text(text)),
            Literal::Bool(value) => value.to_string(),
        }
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
        let named = |name, outside| shapes::with_outside(self.view.project, name, outside);
        let field = |one: &Field| format!("{}: {}", named(one.name, one.outside), self.ty(one.ty));
        match definition {
            TypeDefinition::Record(fields) => {
                let fields: Vec<_> = fields.iter().map(field).collect();
                format!("{{ {} }}", fields.join(", "))
            }
            TypeDefinition::Sum(variants) => {
                let variants = variants.iter().map(|variant| {
                    let name = named(variant.name, variant.outside);
                    let written = match &variant.payload {
                        Payload::Nothing => name,
                        Payload::Positional(types) => format!("{name}({})", self.types(types)),
                        Payload::Labeled(fields) => {
                            let fields = fields.iter().map(field);
                            format!("{name} {{ {} }}", fields.collect::<Vec<_>>().join(", "))
                        }
                    };
                    shapes::with_other_names(variant, written)
                });
                variants.collect::<Vec<_>>().join(" | ")
            }
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => self.ty(*ty),
        }
    }

    /// A trait without its functions, which are declarations of their own. Its bounds and
    /// associated types are part of the trait itself.
    fn declared_trait(&self, declared: &Trait) -> String {
        let required: Vec<_> = declared
            .required
            .iter()
            .map(|bound| self.bound(bound))
            .collect();
        let types = declared.types.iter();
        let types = types.map(|ty| format!("type {}", self.view.project.text(ty.name)));
        let parts = sorted(types);
        let required = if required.is_empty() {
            String::new()
        } else {
            format!(": {}", sorted(required.into_iter()).join(" + "))
        };
        format!("{required} {{ {} }}", parts.join("; "))
    }

    /// The functions of a trait, each as a declaration of its own. A function with a default
    /// body is still a declaration, but implementations do not have to provide it.
    fn trait_functions(&self, name: &str, declared: &Trait) -> Vec<(String, String)> {
        let written = declared.members.iter().filter_map(|member| {
            let own = self.view.project.text(member.name);
            Some((format!("{name}.{own}"), self.member(member.item)?))
        });
        written.collect()
    }

    /// The names of the functions of a trait that have no default body.
    fn required_trait_functions(&self, name: &str, declared: &Trait) -> Vec<String> {
        let members = declared.members.iter().filter(|member| !member.has_body);
        let names = members.map(|member| {
            let own = self.view.project.text(member.name);
            format!("{name}.{own}")
        });
        names.collect()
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
            params: Vec::new(),
        };
        let name = self.view.project.text(item.name);
        let generics = writer.generics(&signature.generics);
        Some(format!("fn {name}{generics}{}", writer.function(function)))
    }

    /// An implementation, if other packages can name both its trait and its type.
    fn implementation(&self, implementation: &Implementation) -> Option<(String, String)> {
        let of = implementation.of.ok()?;
        let is_public = |id| self.view.is_public(id);
        let alias_of = |item| shapes::alias_of(self.view.signatures, item);
        // An alias is the type that it stands for, whoever can name it.
        let mut signature = self.signature.clone();
        let target = shapes::expand(&mut signature, implementation.target, &alias_of);
        shapes::expand_bounds(&mut signature, &alias_of);
        let chosen = implementation.types.iter();
        let chosen = chosen.map(|binding| (binding.name, binding.ty));
        let chosen: Vec<_> = chosen
            .map(|(name, ty)| (name, shapes::expand(&mut signature, ty, &alias_of)))
            .collect();
        let target_is_public = shapes::nameable_type(&signature, target, &is_public, &alias_of);
        if !self.view.is_public(of) || !target_is_public {
            return None;
        }
        let name_of = |id| self.view.name(id);
        let write = |order: &Vec<ParamId>| {
            let writer = Writer {
                view: self.view,
                signature: &signature,
                params: positions(order),
            };
            let name = format!("impl {} for {}", self.view.name(of), writer.ty(target));
            let types = chosen.iter().map(|(name, ty)| {
                let name = self.view.project.text(*name);
                format!("type {name} = {}", writer.ty(*ty))
            });
            let generics = order.iter();
            let generics: Vec<Generic> = generics
                .filter_map(|old| signature.generics.get(old.position()).cloned())
                .collect();
            let generics = writer.generics(&generics);
            let types = sorted(types).join("; ");
            (name, format!("impl{generics} {{ {types} }}"))
        };
        // Of the orders that mean the same, the one with the first text is taken.
        let orders = shapes::parameter_orders(&signature, target, &name_of);
        orders.iter().map(write).min()
    }
}

/// Where each type parameter goes when they are put in this order.
fn positions(order: &[ParamId]) -> Vec<ParamId> {
    let mut params = vec![ParamId::new(0); order.len()];
    for (new, old) in order.iter().enumerate() {
        let Some(slot) = params.get_mut(old.position()) else {
            continue;
        };
        *slot = ParamId::new(new);
    }
    params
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
