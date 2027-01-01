//! Texts that write steps, in patterns and in expressions, such as `path"/orders/${id}"` (EXP-68).

use asterion_diag::{Edge, Edit, Hint, Report};
use asterion_resolve::{
    Expr, ExprId, Literal, NoSteps, Pattern, PatternId, Primitive, Step, TextPattern,
    TypeDefinition,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_spec::library::names;

use crate::checked::{Creator, Evidence};
use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};

/// Whether a text in a pattern has a `${ }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Values {
    None,
    Some,
}

impl Checker<'_, '_> {
    /// `path"/orders/${id}"` as a pattern for a value of the type `ty`.
    pub(super) fn text_pattern(&mut self, id: PatternId, text: &TextPattern, ty: TyId) {
        let node = self.body.patterns[id].node;
        let Some(tag) = text.tag else {
            self.no_tag(ty, node, Values::Some);
            return self.give_up_on([text.steps].into_iter());
        };
        let Some(made) = self.made_by(tag) else {
            return self.give_up_on([text.steps].into_iter());
        };
        self.fit(made, ty, node);
        let fragments = text.fragments.iter().map(|text| self.text(*text));
        let fragments: Vec<_> = fragments.collect();
        let ends_there = |rest: usize| {
            rest.checked_add(1) == Some(text.values.len())
                && fragments.last().is_some_and(String::is_empty)
        };
        if let Some(rest) = text.rest
            && !ends_there(rest)
        {
            let rest = text.values.get(rest).copied().unwrap_or(id);
            let node = self.body.patterns[rest].node;
            let message = "`..` takes all steps that are left, so it has to come last";
            self.fail(SpecRule::EXP_68, node, message);
            return self.give_up_on([text.steps].into_iter());
        }
        if !self.writes_steps(&fragments, tag, node) {
            return self.give_up_on([text.steps].into_iter());
        }
        for shadowed in &text.shadowed {
            let name = self.text(self.body.locals[shadowed.before].name);
            let message = format!("`{name}` is a new name here, and not the `{name}` from before");
            let before = self.place(self.body.locals[shadowed.before].node);
            let report = Report::new(SpecRule::EXP_68, self.place(shadowed.node), message);
            self.diagnostics
                .warning(report.label(before, "the one from before"));
        }
        if let Ty::Named(item, _) = *self.unifier.get(made) {
            let variant = None;
            self.found.expected.insert(id, Creator { item, variant });
        }
        let string = self.unifier.types.primitive(Primitive::String);
        let steps = self.unifier.types.add(Ty::Array(string));
        self.record_pattern(text.steps, steps);
        let Pattern::List { elements, rest } = &self.body.patterns[text.steps].content else {
            return;
        };
        for element in elements {
            self.pattern(*element, string);
        }
        // What is left can be taken apart by the same tag.
        if let Some(rest) = rest {
            self.pattern(*rest, made);
        }
    }

    /// Looks at the text of `path"/orders/${id}"` as an expression, if its tag makes steps.
    pub(crate) fn steps_in_text(
        &mut self,
        fragments: ExprId,
        tag: ExprId,
        made: TyId,
        node: NodeId,
    ) {
        if !self.has_steps(made) {
            return;
        }
        let Expr::List { elements, .. } = &self.body.expressions[fragments].content else {
            return;
        };
        let texts = elements.iter().map(|element| {
            let Expr::Literal(Literal::String(text)) = self.body.expressions[*element].content
            else {
                return String::new();
            };
            self.text(text)
        });
        let texts: Vec<_> = texts.collect();
        self.writes_steps(&texts, tag, node);
    }

    /// The type of what a tag makes, if a pattern can take it apart.
    fn made_by(&mut self, tag: ExprId) -> Option<TyId> {
        let found = self.expr(tag, None);
        let made = match self.unifier.get(found) {
            Ty::Error(error) => {
                self.error = Some(*error);
                return None;
            }
            Ty::Function(function) => Some(function.result),
            Ty::Primitive(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Array(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => None,
        };
        if let Some(made) = made.filter(|made| self.has_steps(*made)) {
            return Some(made);
        }
        let name = self.tag_name(tag);
        let makes = made.map_or_else(
            || "it is no function".to_owned(),
            |made| {
                let made = self.writer().text(made);
                format!("it makes `{made}`, which does not have the trait `Steps`")
            },
        );
        let message = format!("`{name}` cannot be used in a pattern: {makes}");
        self.fail(SpecRule::EXP_68, self.node(tag), message);
        None
    }

    fn tag_name(&self, tag: ExprId) -> String {
        if let Expr::Function(item) = &self.body.expressions[tag].content {
            self.text(item.name)
        } else {
            "this".to_owned()
        }
    }

    /// Whether a type is an `opaque` one around an array of texts that says that its tag writes steps.
    fn has_steps(&mut self, ty: TyId) -> bool {
        let Ty::Named(item, _) = *self.unifier.get(ty) else {
            return false;
        };
        let declared = self.context.declared(item);
        let is_opaque = declared
            .is_some_and(|declared| matches!(declared.definition, TypeDefinition::Wrapper(_)));
        let Some(of) = self.context.item_of(names::STEPS).filter(|_| is_opaque) else {
            return false;
        };
        let before = self.unifier.variable_count();
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        let found = search.find(ty, of);
        self.unifier.discard_from(before);
        found.is_ok_and(|found| found != Evidence::Error)
    }

    /// Reports a text without a tag for a value that only one with a tag can take apart, and says whether it did.
    pub(super) fn no_tag(&mut self, ty: TyId, node: NodeId, values: Values) -> bool {
        if let Ty::Error(error) = *self.unifier.get(ty) {
            self.error = Some(error);
            return true;
        }
        let value = self.writer().text(ty);
        if self.has_steps(ty) {
            let message = format!("this pattern is a `String`, but the value is a `{value}`");
            let report = Report::new(SpecRule::EXP_68, self.place(node), message);
            let hint = self.tag_for(ty).map(|tag| Hint {
                message: format!(
                    "write `{tag}` directly before the text, as in `{tag}\"/a/${{b}}\"`"
                ),
                edits: vec![Edit::Insert {
                    location: self.place(node),
                    side: Edge::Before,
                    text: tag,
                }],
            });
            self.report(match hint {
                Some(hint) => report.hint(hint),
                None => report.note(format!(
                    "write the tag that makes a `{value}` before the text"
                )),
            });
            return true;
        }
        if values == Values::Some {
            let message = format!("a pattern for a `{value}` cannot have a `${{ }}`");
            let report = Report::new(SpecRule::EXP_68, self.place(node), message);
            self.report(report.note("`split_once` and `strip_prefix` take a text apart"));
        }
        values == Values::Some
    }

    /// The function beside a type that has its name, such as `path` for `Path`.
    fn tag_for(&mut self, ty: TyId) -> Option<String> {
        let Ty::Named(item, _) = *self.unifier.get(ty) else {
            return None;
        };
        let name = asterion_resolve::snake_case(&self.text(item.name));
        let program = self.context.program();
        let symbol = program.symbols.find(&name)?;
        program.given(item.file, symbol)?;
        Some(name)
    }

    /// Reports what is wrong with a text that should write steps. Says whether it writes some.
    fn writes_steps(&mut self, fragments: &[String], tag: ExprId, node: NodeId) -> bool {
        let tag = self.tag_name(tag);
        let written = fragments.join("${_}");
        let steps = match asterion_resolve::steps_of(fragments) {
            Ok(steps) => steps,
            Err(problem) => {
                self.fail(SpecRule::EXP_68, node, told(&problem, &tag, &written));
                return false;
            }
        };
        for step in &steps {
            let Step::Fixed(text) = step else { continue };
            let message = if let Some(name) = asterion_resolve::foreign_name(text) {
                format!("`{text}` is only the text `{text}` here: write `${{{name}}}` for a value")
            } else if let Some(code) = asterion_resolve::code_in(text) {
                format!("`{code}` is only the text `{code}` here: write the character itself")
            } else {
                continue;
            };
            let report = Report::new(SpecRule::EXP_68, self.place(node), message);
            self.diagnostics.warning(report);
        }
        true
    }
}

fn told(problem: &NoSteps, tag: &str, written: &str) -> String {
    match problem {
        NoSteps::Start => {
            format!("this text has to begin with `/`: write `{tag}\"/{written}\"`")
        }
        NoSteps::End => {
            let without = written.trim_end_matches('/');
            format!("a `/` at the end says nothing: write `{tag}\"{without}\"`")
        }
        NoSteps::Empty => {
            "there is an empty step in this text: write one `/` in place of `//`".to_owned()
        }
        NoSteps::Leads(step) => format!("this text cannot have the step `{step}`"),
        NoSteps::Beyond(end) => format!(
            "a path ends before the `{end}`, so this text cannot have one: what comes after it is no step"
        ),
        NoSteps::Part(_) => "a `${ }` has to be a whole step, from one `/` to the next".to_owned(),
    }
}
