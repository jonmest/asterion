//! Rows of effects: `does Http, E` (EFF-08) and rows as type arguments (EFF-38).

use asterion_diag::ErrorReported;
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use super::written::Found;
use super::{EffectRef, ParamId, Row, words};
use crate::lowering::Lowering;
use crate::modules::module_scope;
use crate::modules::names::Definition;

/// One entry of a row.
enum RowEntry {
    Effect(EffectRef),
    Variable(ParamId),
}

impl Lowering<'_> {
    /// A type argument that is a row: `Job[Net]` or `Job[(Net, Clock)]` (EFF-38, GRM-22).
    pub(super) fn row_argument(&mut self, ty: &ast::Type) -> Option<Row> {
        let paths: Vec<ast::PathType> = match ty {
            ast::Type::PathType(path) => vec![path.clone()],
            ast::Type::TupleType(tuple) => {
                let elements: Vec<_> = tuple.elements().collect();
                let paths: Vec<_> = elements
                    .iter()
                    .filter_map(|element| match element {
                        ast::Type::PathType(path) => Some(path.clone()),
                        ast::Type::ModeType(_) | ast::Type::TupleType(_) | ast::Type::FnType(_) => {
                            None
                        }
                    })
                    .collect();
                if paths.is_empty() || paths.len() != elements.len() {
                    return None;
                }
                paths
            }
            ast::Type::ModeType(_) | ast::Type::FnType(_) => return None,
        };
        let variable = if paths.len() >= 2 {
            paths.last().and_then(|last| self.row_param(last))
        } else {
            None
        };
        let effect_paths = match (variable, paths.split_last()) {
            (Some(_), Some((_, init))) => init,
            _ => &paths[..],
        };
        // One that could not be found is most likely an effect, if another one is.
        let is_possible = |path| self.names_effect(path) || self.has_failed(path);
        if !effect_paths.iter().all(is_possible)
            || !effect_paths.iter().any(|path| self.names_effect(path))
        {
            return None;
        }
        let mut row = Row {
            variable,
            ..Row::default()
        };
        let mut effects = Vec::new();
        for path in effect_paths {
            let node = self.node(path.syntax().clone());
            match self.effect_named(path.name(), path.arguments().as_ref(), node) {
                Ok(effect) => effects.push(effect),
                Err(reported) => row.error = Some(reported),
            }
        }
        row.effects = effects.into();
        Some(row)
    }

    /// A bare type parameter at the end of a row argument such as `(Net, E)`.
    fn row_param(&self, path: &ast::PathType) -> Option<ParamId> {
        if path.arguments().is_some() {
            return None;
        }
        let name = path.name()?;
        match &words(&name)[..] {
            [only] if only.kind() == SyntaxKind::UpperIdent => self.type_param(self.symbol(only)),
            _ => None,
        }
    }

    /// Whether `path` is the name of an effect, found without reporting anything.
    fn names_effect(&self, path: &ast::PathType) -> bool {
        let Some(name) = path.name() else {
            return false;
        };
        match &words(&name)[..] {
            [only] if only.kind() == SyntaxKind::UpperIdent => {
                let symbol = self.symbol(only);
                self.type_param(symbol).is_none()
                    && matches!(self.find(only), Some(Definition::Effect(_)))
            }
            // `net.Net`
            [module, name] if module.kind() == SyntaxKind::LowerIdent => {
                let Some(Definition::Module(file)) = self.find(module) else {
                    return false;
                };
                let found = self.names.program.given(file, self.symbol(name));
                found.is_some_and(|given| {
                    matches!(module_scope::definition(given.item), Definition::Effect(_))
                })
            }
            _ => false,
        }
    }

    /// Whether `path` begins with a name from an import that failed.
    fn has_failed(&self, path: &ast::PathType) -> bool {
        let first = path.name().and_then(|name| words(&name).into_iter().next());
        first.is_some_and(|first| matches!(self.find(&first), Some(Definition::Error(_))))
    }

    pub(crate) fn optional_row(&mut self, row: Option<&ast::Row>) -> Row {
        row.map_or_else(Row::default, |row| self.row(row))
    }

    pub(crate) fn row(&mut self, row: &ast::Row) -> Row {
        let mut result = Row::default();
        let mut effects = Vec::new();
        for effect in row.effects() {
            let node = self.node(effect.syntax().clone());
            if result.variable.is_some() {
                let message = "only one type parameter can be in a list of effects, and it has to \
                               come last, as in `does Console, E`";
                result.error = Some(self.error(SpecRule::EFF_08, node, message));
                continue;
            }
            match self.row_entry(&effect, node) {
                Ok(RowEntry::Effect(effect)) => effects.push(effect),
                Ok(RowEntry::Variable(param)) => result.variable = Some(param),
                Err(reported) => result.error = Some(reported),
            }
        }
        result.effects = effects.into();
        result
    }

    /// An effect, or the type parameter that stands for further effects (EFF-08).
    fn row_entry(
        &mut self,
        effect: &ast::EffectRef,
        node: NodeId,
    ) -> Result<RowEntry, ErrorReported> {
        let name = effect.name();
        let param = name.as_ref().and_then(|name| match &words(name)[..] {
            [only] => self.type_param(self.symbol(only)),
            _ => None,
        });
        let Some(param) = param else {
            let effect = self.effect_named(name, effect.arguments().as_ref(), node)?;
            return Ok(RowEntry::Effect(effect));
        };
        if effect.arguments().is_some() {
            let message = "this type parameter means effects, so leave out the `[...]` after it";
            return Err(self.error(SpecRule::TYP_14, node, message));
        }
        Ok(RowEntry::Variable(param))
    }

    pub(crate) fn effect(&mut self, effect: &ast::EffectRef) -> Result<EffectRef, ErrorReported> {
        let node = self.node(effect.syntax().clone());
        self.effect_named(effect.name(), effect.arguments().as_ref(), node)
    }

    fn effect_named(
        &mut self,
        name: Option<ast::TypeName>,
        arguments: Option<&ast::TypeArgs>,
        node: NodeId,
    ) -> Result<EffectRef, ErrorReported> {
        let arguments = self.type_arguments(arguments);
        let Some(name) = name else {
            return Err(self.missing(node));
        };
        match self.type_name(&name, "effect")? {
            Found::Definition(Definition::Effect(effect)) => Ok(EffectRef {
                effect,
                arguments,
                node,
            }),
            Found::Definition(Definition::Error(error)) => Err(error),
            Found::Definition(_)
            | Found::Param(_)
            | Found::Associated(..)
            | Found::Own(_)
            | Found::Chosen(..) => {
                let message = "this is not an effect";
                Err(self.error(SpecRule::MOD_24, node, message))
            }
        }
    }
}
