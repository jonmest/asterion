//! What the module of a type has for it, for the types that the checker knows (EXP-39, EXP-40, MOD-45).
//! Which functions that are is decided in one place, `asterion_resolve::Program::function_of_type`.

use asterion_diag::Report;
use asterion_resolve::{Before, BuiltIn, CalledOn, Head, Item, OfType, Owner, SignatureKind};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};

impl<'program> Checker<'program, '_> {
    /// What decides which functions a dot finds for a type. `None` for one without a module, such as a
    /// tuple or a type parameter.
    pub(crate) fn owner_of_type(&self, ty: TyId) -> Option<Owner> {
        match *self.unifier.get(ty) {
            Ty::Named(item, _) => Some(Owner::Named(item)),
            Ty::Primitive(primitive) => Some(Owner::BuiltIn(BuiltIn::Primitive(primitive))),
            Ty::Array(_) => Some(Owner::BuiltIn(BuiltIn::Array)),
            Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Error(_)
            | Ty::Variable(_) => None,
        }
    }

    /// The function `name` that the module of the type `ty` has for it.
    pub(crate) fn function_of(&self, ty: TyId, name: Symbol, called: CalledOn) -> OfType<'program> {
        let Some(owner) = self.owner_of_type(ty) else {
            return OfType::Nothing;
        };
        let (program, from) = (self.context.program(), self.item.file);
        program.function_of_type(
            Before { owner, called },
            name,
            from,
            self.context.signatures,
        )
    }

    /// Whether `value.name()` finds a function in the module of the type of the value.
    pub(crate) fn has_function_of(&self, ty: TyId, name: Symbol) -> bool {
        matches!(
            self.function_of(ty, name, CalledOn::Value),
            OfType::Function(_)
        )
    }

    /// All functions that the module of the type `ty` has for it.
    pub(super) fn functions_of(&self, ty: TyId, called: CalledOn) -> Vec<&'program Item> {
        let Some(owner) = self.owner_of_type(ty) else {
            return Vec::new();
        };
        let (program, from) = (self.context.program(), self.item.file);
        program.functions_of_type(Before { owner, called }, from, self.context.signatures)
    }

    /// The declaration of a type, also of one that is built into the language.
    pub(super) fn declaration_of_type(&self, ty: TyId) -> Option<ItemId> {
        self.context
            .program()
            .declaration_of(self.owner_of_type(ty)?)
    }

    /// Whether the library declares a type. One without a declaration is of the language itself.
    pub(super) fn is_of_library(&self, ty: TyId) -> bool {
        let modules = self.context.program().modules;
        let declared = self.declaration_of_type(ty);
        declared.is_none_or(|item| modules.is_in_library(item.file))
    }

    /// Whether the first parameter of a function is for a value of the type `ty`, or of any type.
    pub(super) fn takes_first(&self, function: ItemId, ty: TyId) -> bool {
        let signature = (self.context.signatures)(function);
        signature.is_some_and(|signature| {
            signature.takes(self.owner_of_type(ty), self.context.signatures)
        })
    }

    /// Whether the first parameter of a function has the type `ty`.
    pub(super) fn is_first(&self, function: ItemId, ty: TyId) -> bool {
        let all = self.context.signatures;
        let head = all(function).and_then(|signature| signature.first(all));
        self.owner_of_type(ty)
            .is_some_and(|owner| head == Some(Head::Of(owner)))
    }

    /// Says in one line where a dot looks for the functions of a type.
    // [EXP-39]
    pub(crate) fn where_a_dot_looks(&self, ty: TyId) -> String {
        let named = self.head(ty);
        let Some(item) = self.declaration_of_type(ty) else {
            return format!(
                "`{named}` has no module, so a dot looks only in the traits that this file can name"
            );
        };
        let program = self.context.program();
        let place = program.module_of(item);
        let module = if place == self.item.file {
            "this file".to_owned()
        } else {
            let path = program.modules.path_of(place);
            path.map_or_else(|| "its file".to_owned(), |path| format!("`{path}`"))
        };
        format!(
            "a dot looks in {module}, the module of `{named}`, and then in the traits that this file can \
             name"
        )
    }

    /// The report about `response.text()`, where `text` in the module of the type takes something
    /// else first.
    // [EXP-64]
    pub(super) fn report_other_first(
        &mut self,
        ty: TyId,
        name: Symbol,
        function: ItemId,
        node: NodeId,
    ) -> Report {
        let parameters = self.parameters_of(function);
        let first = parameters.and_then(|parameters| parameters.first().copied());
        let called = self.item_text(function);
        let owner = self.name_of_type(ty);
        let takes = match first {
            Some(first) => format!("takes a value of `{}` first", self.writer().text(first)),
            None => "takes no arguments".to_owned(),
        };
        let message = format!("`{called}` {takes}, so it cannot be called on this `{owner}`");
        let needed = self.needed_names(function).join(", ");
        let report = Report::new(SpecRule::EXP_64, self.place(node), message);
        let report = report.note(format!("this function is called as `{called}({needed})`"));
        self.with_call_of_trait(report, ty, name, CalledOn::Value)
    }

    /// Adds how the function `name` of a trait is called, if the type has one that the module of the type
    /// is in front of.
    // [EXP-64]
    pub(crate) fn with_call_of_trait(
        &mut self,
        report: Report,
        ty: TyId,
        name: Symbol,
        called: CalledOn,
    ) -> Report {
        let traits = self.traits_with(name, called).into_iter();
        let mut traits = traits.filter(|of| {
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            matches!(search.is_possible(ty, *of), Ok(true))
        });
        let Some(of) = traits.next() else {
            return report;
        };
        let (of, name) = (self.text(of.name), self.text(name));
        report.note(match called {
            CalledOn::Value => {
                format!("the one of the trait `{of}` is called as `{of}.{name}(value)`")
            }
            CalledOn::Type => format!(
                "`{}` has a function `{name}` of the trait `{of}`: a dot finds it if the other one gets \
                 another name",
                self.name_of_type(ty)
            ),
        })
    }

    /// The names of the parameters that every call of a function has to give.
    fn needed_names(&self, function: ItemId) -> Vec<String> {
        let signature = (self.context.signatures)(function);
        let Some(SignatureKind::Function(declared)) = signature.map(|found| &found.kind) else {
            return Vec::new();
        };
        let needed = declared.parameters.iter();
        let needed = needed.filter(|parameter| parameter.default.is_none());
        needed.map(|parameter| self.text(parameter.name)).collect()
    }
}
