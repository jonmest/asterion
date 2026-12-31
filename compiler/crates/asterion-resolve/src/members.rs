//! What is special about functions in traits and implementations: `self`, `Self`, and the type
//! parameters around them (TYP-19).

use asterion_diag::Report;
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxToken;
use asterion_syntax::ast::{self, AstNode};

use crate::lowering::{Lowering, SELF_TYPE};
use crate::signature::{AssociatedType, Binding, Bound, Generic, Parameter};
use crate::source_map::{Declaration, Parent};
use crate::types;
use crate::types::{ParamId, TypeRef};

impl Lowering<'_> {
    /// The type parameters of a declaration, after those of the trait or implementation around it.
    pub(crate) fn all_generics(&mut self, declaration: &Declaration) -> Vec<Generic> {
        let names = |list: Option<&ast::GenericParams>| -> Vec<SyntaxToken> {
            let params = list.into_iter().flat_map(ast::GenericParams::params);
            params.filter_map(|param| param.name()).collect()
        };
        let outer = declaration.outer_generics();
        let own = declaration.syntax.generics();
        let outer_names = names(outer.as_ref());
        self.check_unique("type parameters", names(own.as_ref()));
        for name in names(own.as_ref()) {
            if let Some(first) = outer_names.iter().find(|first| first.text() == name.text()) {
                let message = format!(
                    "the implementation already has a type parameter called `{}`",
                    name.text()
                );
                let report = Report::new(SpecRule::MOD_29, self.place(self.node(name)), message);
                let first = self.place(self.node(first.clone()));
                self.diagnostics
                    .error(report.label(first, "this one is here"));
            }
        }
        let own_params = self.type_params.split_off(self.outer_params);
        let mut generics = self.reported_elsewhere(|lowering| lowering.generics(outer.as_ref()));
        self.type_params.extend(own_params);
        if let Parent::Trait(parent, _) = declaration.parent {
            generics.push(self.self_generic(parent));
        }
        // The types that the traits after the colon fix can contain `Self` (TYP-36).
        if let ast::Item::Trait(item) = &declaration.syntax
            && item.parts().is_none()
        {
            generics.push(self.self_generic(declaration.id));
        }
        generics.extend(self.generics(own.as_ref()));
        generics.extend(self.needs_of_self(own.as_ref(), &declaration.parent));
        generics
    }

    /// `Self` in a trait, which implements the trait.
    fn self_generic(&self, of: ItemId) -> Generic {
        let node = NodeId::ROOT;
        Generic {
            name: self.names.program.symbols.intern(SELF_TYPE),
            is_once: false,
            stands_for: None,
            bounds: vec![Bound {
                of: Ok(of),
                bindings: Vec::new(),
                node,
            }],
            node,
        }
    }

    /// `self`, which only the first parameter of a function in a trait or implementation can be.
    pub(crate) fn self_parameter(
        &mut self,
        list: &ast::ParamList,
        parent: &Parent,
    ) -> Option<Parameter> {
        let own = list.self_param()?;
        let node = self.node(own.syntax().clone());
        let self_type = match parent {
            Parent::Trait(..) => TypeRef::Param(ParamId::new(0)),
            Parent::Impl(..) => TypeRef::Own(self.self_type?),
            Parent::File | Parent::ExternBlock(_) | Parent::Derived(_) => {
                let message = "only functions in traits and implementations have `self`";
                self.error(SpecRule::TYP_19, node, message);
                return None;
            }
        };
        let later = list.syntax().children().skip(1);
        for later in later.filter_map(ast::SelfParam::cast) {
            let node = self.node(later.syntax().clone());
            let message = "`self` is always the first parameter";
            self.error(SpecRule::TYP_19, node, message);
        }
        let mut ty = self.add_type(self_type, node);
        let modes = types::modes(own.syntax());
        if !modes.is_empty() {
            ty = self.add_type(TypeRef::WithModes(modes, ty), node);
        }
        Some(Parameter {
            name: self.names.program.symbols.intern("self"),
            ty,
            default: None,
            values_from: None,
        })
    }

    /// Checks what can be seen without looking into the functions of a trait or implementation.
    pub(crate) fn check_members(&mut self, list: Option<ast::MemberList>) {
        let Some(list) = list else { return };
        let names = list.functions().filter_map(|function| function.name());
        let names: Vec<SyntaxToken> = names.collect();
        self.check_unique("functions", names);
        self.check_unique("types", list.types().filter_map(|ty| ty.name()));
    }

    /// The types in a trait, which have only a name.
    // [TYP-34]
    pub(crate) fn associated_types(
        &mut self,
        list: Option<&ast::MemberList>,
    ) -> Vec<AssociatedType> {
        let mut types = Vec::new();
        for ty in list.into_iter().flat_map(ast::MemberList::types) {
            let Some(name) = ty.name() else { continue };
            let node = self.node(name.clone());
            types.push(AssociatedType {
                name: self.symbol(&name),
                node,
            });
        }
        types
    }

    /// The types in an implementation. `Self.Item` can be used in those after it, so a type never
    /// contains itself.
    // [TYP-34]
    pub(crate) fn chosen_types(&mut self, list: Option<&ast::MemberList>) -> Vec<Binding> {
        self.own_types.clear();
        let names = list.into_iter().flat_map(ast::MemberList::types);
        let names = names.filter_map(|ty| ty.name());
        self.own_names = names.map(|name| self.symbol(&name)).collect();
        for ty in list.into_iter().flat_map(ast::MemberList::types) {
            let Some(name) = ty.name() else { continue };
            let node = self.node(name.clone());
            let value = self.optional_type(ty.value().as_ref(), node);
            let name = self.symbol(&name);
            // Two with the same name are reported, and the first one counts.
            if self.own_types.iter().all(|own| own.name != name) {
                self.own_types.push(Binding {
                    name,
                    ty: value,
                    node,
                });
            }
        }
        self.own_types.clone()
    }
}
