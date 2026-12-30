//! What `deriving (Remote)` needs of an effect and its operations (PRG-20, TYP-24). The effect
//! reports each problem at its place, and the code that is written leaves the operation out.

use asterion_span::TextRange;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

use crate::derive::remote::short;
use crate::derive::remote::streams::{self, Answer, StreamProblem};
use crate::lowering::Lowering;
use crate::operations::{Operation as SignatureOperation, Sent};
use crate::signature::SignatureKind;

/// The name after `deriving` that an effect can have.
const REMOTE: &str = "Remote";

/// The functions of the long form that `deriving (Remote)` writes, which no operation can be called.
const FUNCTIONS: [&str; 2] = ["through", "serve"];

/// An operation, as `deriving (Remote)` sees it.
pub(crate) struct Operation {
    pub(crate) name: SyntaxToken,
    /// Its name in upper camel case.
    pub(crate) variant: String,
    pub(crate) parameters: Vec<Parameter>,
    /// The result and the effects after it, which the answer to a call carries.
    pub(crate) result: TextRange,
    /// What the answer to a call carries.
    pub(crate) answer: Answer,
    /// Whether `Remote( )` names it, so that it is sent with `GET` (PRG-21).
    pub(crate) only_reads: bool,
    problem: Option<Problem>,
}

impl Operation {
    /// Whether it can be called from another program. If not, the effect reports why.
    pub(crate) fn is_sent(&self) -> bool {
        self.problem.is_none()
    }

    /// Its name on the way: the variant in lower case with `_` between its words (PRG-21).
    pub(crate) fn wire_name(&self) -> String {
        let mut written = String::new();
        for character in self.variant.chars() {
            if character.is_uppercase() && !written.is_empty() {
                written.push('_');
            }
            written.extend(character.to_lowercase());
        }
        written
    }
}

pub(crate) struct Parameter {
    pub(crate) name: SyntaxToken,
    pub(crate) ty: ast::Type,
}

/// Why an operation cannot be called from another program.
enum Problem {
    TypeParameters(ast::GenericParams),
    Local(ast::Type),
    Function(ast::Type),
    /// Effects other than one `Fail`, which `[EFF-44]` reports.
    OtherEffects,
    Reserved,
    /// A parameter called `type`.
    NamedType(SyntaxToken),
    /// Another operation before it gives the same variant.
    SameVariant(String),
    Stream(StreamProblem),
}

/// `Remote` after the `deriving` of an effect.
pub(crate) fn remote_after_deriving(effect: &ast::Effect) -> Option<SyntaxToken> {
    remote_derived(effect).and_then(|derived| single_word(&derived.name()?))
}

/// `Remote` after the `deriving` of an effect, with the operations in `( )` after it.
fn remote_derived(effect: &ast::Effect) -> Option<ast::DerivedTrait> {
    let mut traits = effect.deriving().into_iter().flat_map(|list| list.traits());
    traits.find(|derived| {
        derived
            .name()
            .and_then(|name| single_word(&name))
            .is_some_and(|name| name.text() == REMOTE)
    })
}

/// The names in `Remote(list, stats)`: the operations that only read (PRG-21).
pub(crate) fn read_names(effect: &ast::Effect) -> Vec<SyntaxToken> {
    remote_derived(effect)
        .map(|derived| derived.names().collect())
        .unwrap_or_default()
}

/// The name, if it is one word without a module.
fn single_word(name: &ast::TypeName) -> Option<SyntaxToken> {
    let mut words = asterion_syntax::descendant_tokens(name.syntax());
    let mut words = words.by_ref().filter(|token| !token.kind().is_trivia());
    let first = words.next()?;
    words.next().is_none().then_some(first)
}

/// The operations of `effect`, in the order of the text.
pub(crate) fn operations(effect: &ast::Effect) -> Vec<Operation> {
    let functions = effect
        .members()
        .into_iter()
        .flat_map(|list| list.functions());
    let reads = read_names(effect);
    let mut operations: Vec<Operation> = Vec::new();
    for function in functions {
        let Some(mut operation) = operation(&function) else {
            continue;
        };
        operation.only_reads = reads
            .iter()
            .any(|read| read.text() == operation.name.text());
        let earlier = operations
            .iter()
            .find(|other| other.variant == operation.variant);
        if let (None, Some(earlier)) = (&operation.problem, earlier) {
            operation.problem = Some(Problem::SameVariant(earlier.name.text().to_owned()));
        }
        operations.push(operation);
    }
    operations
}

fn operation(function: &ast::Fn) -> Option<Operation> {
    let name = function.name()?;
    let list = function.params();
    let parameters = list.iter().flat_map(ast::ParamList::params);
    let parameters = parameters.filter_map(|parameter| {
        Some(Parameter {
            name: parameter.name()?,
            ty: parameter.annotation()?,
        })
    });
    let parameters: Vec<_> = parameters.collect();
    let effects = function.effects();
    let result = function.return_type().map(|ty| ty.syntax().text_range());
    let end = effects.as_ref().map(|row| row.syntax().text_range().end());
    let result = match (result, end) {
        (Some(result), Some(end)) => TextRange::new(result.start(), end),
        (Some(result), None) => result,
        (None, _) => name.text_range(),
    };
    let problem = problem(function, &name, &parameters);
    Some(Operation {
        variant: upper_camel_case(name.text()),
        name,
        parameters,
        result,
        answer: streams::answer(
            function.return_type().as_ref(),
            if effects.is_some_and(|row| failures(&row) == Failures::One) {
                Answer::Outcome
            } else {
                Answer::Value
            },
        ),
        only_reads: false,
        problem,
    })
}

fn problem(function: &ast::Fn, name: &SyntaxToken, parameters: &[Parameter]) -> Option<Problem> {
    if let Some(generics) = function.generics() {
        return Some(Problem::TypeParameters(generics));
    }
    for parameter in parameters {
        let mut ty = parameter.ty.clone();
        while let ast::Type::ModeType(with_mode) = &ty {
            if has_token(with_mode.syntax(), SyntaxKind::LocalKw) {
                return Some(Problem::Local(ty));
            }
            let Some(inner) = with_mode.inner() else {
                break;
            };
            ty = inner;
        }
        if let ast::Type::FnType(_) = ty {
            return Some(Problem::Function(parameter.ty.clone()));
        }
    }
    let mut names = parameters.iter().map(|parameter| &parameter.name);
    if let Some(name) = names.find(|name| name.text() == "type") {
        return Some(Problem::NamedType(name.clone()));
    }
    let streams = streams::problem(
        parameters,
        function.return_type().as_ref(),
        function.effects().as_ref(),
    );
    if let Some(streams) = streams {
        return Some(Problem::Stream(streams));
    }
    if let Some(row) = function.effects() {
        match failures(&row) {
            Failures::Nothing | Failures::One => {}
            Failures::Others => return Some(Problem::OtherEffects),
        }
    }
    let reserved = FUNCTIONS.contains(&name.text()) || short::is_short_form(name.text());
    reserved.then_some(Problem::Reserved)
}

fn has_token(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    asterion_syntax::child_tokens(node).any(|token| token.kind() == kind)
}

/// What the effects of an operation are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Failures {
    /// None, as in `does ()`.
    Nothing,
    /// `Fail[X]`
    One,
    /// Another effect, a second `Fail`, or `Fail` without one type.
    Others,
}

fn failures(row: &ast::Row) -> Failures {
    let effects: Vec<_> = row.effects().collect();
    let is_failure = |effect: &ast::EffectRef| {
        let is_fail = effect
            .name()
            .and_then(|name| single_word(&name))
            .is_some_and(|name| name.text() == "Fail");
        let arguments = effect.arguments().into_iter().flat_map(|list| list.types());
        is_fail && arguments.count() == 1
    };
    let Some((first, others)) = effects.split_first() else {
        return Failures::Nothing;
    };
    // The same effect twice is one effect (EFF-07).
    let is_first = |effect: &ast::EffectRef| effect.syntax().text() == first.syntax().text();
    if is_failure(first) && others.iter().all(is_first) {
        Failures::One
    } else {
        Failures::Others
    }
}

/// Checks the deriving of an effect and its operations, and marks the ones that `deriving (Remote)`
/// sends (PRG-20).
pub(crate) fn effect_operations(
    lowering: &mut Lowering<'_>,
    effect: &ast::Effect,
) -> Vec<SignatureOperation> {
    lowering.check_deriving(effect);
    let mut operations = lowering.operations(effect.members());
    mark_remote(lowering, effect, &mut operations);
    operations
}

/// The trait after `deriving` as it is written, without comments, such as `Encode` or
/// `Decode(parse, names: "camelCase")`.
pub(crate) fn written_derived(derived: &ast::DerivedTrait) -> String {
    let name = derived.name().map_or_else(String::new, |name| {
        let tokens = asterion_syntax::descendant_tokens(name.syntax());
        let tokens = tokens.filter(|token| !token.kind().is_trivia());
        tokens.map(|token| token.text().to_owned()).collect()
    });
    let names = derived.names().map(|name| name.text().to_owned());
    let settings = derived.settings().filter_map(|setting| {
        let label = setting.label()?;
        let text = setting.text().map(|text| text.syntax().text().to_string());
        let word = setting.word().map(|word| word.text().to_owned());
        Some(format!("{}: {}", label.text(), text.or(word)?))
    });
    let inside: Vec<_> = names.chain(settings).collect();
    if inside.is_empty() {
        name
    } else {
        format!("{name}({})", inside.join(", "))
    }
}

/// Marks the operations that `deriving (Remote)` sends, so the checker asks for their traits instead
/// of the errors in the written code (PRG-20).
pub(crate) fn mark_remote(
    lowering: &mut Lowering<'_>,
    effect: &ast::Effect,
    found: &mut [SignatureOperation],
) {
    let is_remote = remote_after_deriving(effect).is_some()
        && effect.generics().is_none()
        && !lowering.has_syntax_error();
    if !is_remote {
        return;
    }
    let sent = operations(effect);
    for operation in found {
        let name = lowering.text(operation.name);
        let same = sent
            .iter()
            .find(|other| other.is_sent() && other.name.text() == name);
        operation.sent = match same.map(|other| other.answer) {
            None => Sent::Nothing,
            Some(Answer::Values) => Sent::Values,
            Some(Answer::Value | Answer::Outcome) => Sent::Answer,
        };
        operation.only_reads = same.is_some_and(|other| other.only_reads);
    }
}

/// `add_many` as `AddMany`, as `std/net/remote` reads the name of an operation in a request.
fn upper_camel_case(name: &str) -> String {
    let mut written = String::new();
    for part in name.split('_') {
        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            written.extend(first.to_uppercase());
            written.extend(characters);
        }
    }
    written
}

impl Lowering<'_> {
    /// A type, or the type of the calls that `deriving (Remote)` wrote, whose problems the effect
    /// reports, because they are in the parts that it copied.
    pub(crate) fn type_or_calls(&mut self, item: &ast::TypeDecl) -> SignatureKind {
        if self.origin.is_some() {
            self.reported_elsewhere(|lowering| lowering.type_declaration(item))
        } else {
            self.type_declaration(item)
        }
    }

    /// Reports what cannot be derived for `effect`.
    pub(crate) fn check_deriving(&mut self, effect: &ast::Effect) {
        let traits = effect.deriving().into_iter().flat_map(|list| list.traits());
        let remote = remote_after_deriving(effect);
        for derived in traits {
            let word = derived.name().and_then(|name| single_word(&name));
            if word.is_some() && word == remote {
                continue;
            }
            let shown = derived.name().map_or(String::new(), |name| {
                let text = asterion_syntax::descendant_tokens(name.syntax());
                let text = text.filter(|token| !token.kind().is_trivia());
                text.map(|token| token.text().to_owned()).collect()
            });
            let message = format!(
                "`{shown}` cannot be derived for an effect; the one name that can be is \
                 `Remote`, which writes the calls of the effect between two programs"
            );
            let node = self.node(derived.syntax().clone());
            self.error(SpecRule::TYP_24, node, message);
        }
        if let Some(remote) = remote {
            self.check_remote(effect, &remote);
        }
    }

    fn check_remote(&mut self, effect: &ast::Effect, remote: &SyntaxToken) {
        if let Some(generics) = effect.generics() {
            let message = "an effect with type parameters cannot be derived as `Remote`, because \
                           a call names the types that it sends; write the types into the \
                           operations";
            let node = self.node(generics.syntax().clone());
            self.error(SpecRule::PRG_20, node, message);
            return;
        }
        let operations = operations(effect);
        if operations.is_empty() {
            let message = "the effect has no operations, so there is nothing to call; add the \
                           operations that the other program calls";
            let node = self.node(remote.clone());
            self.error(SpecRule::PRG_20, node, message);
        }
        let name = effect
            .name()
            .map_or(String::new(), |name| name.text().to_owned());
        for operation in &operations {
            if let Some(problem) = &operation.problem {
                self.report_problem(&name, operation, problem);
            }
        }
        self.check_reads(&name, &operations, read_names(effect));
    }

    /// Each name in `Remote( )` is an operation of the effect, named once (PRG-21).
    fn check_reads(&mut self, effect: &str, operations: &[Operation], reads: Vec<SyntaxToken>) {
        let mut seen: Vec<String> = Vec::new();
        for read in reads {
            let name = read.text().to_owned();
            let message = if seen.contains(&name) {
                format!("`{name}` is named twice; name each operation that only reads once")
            } else if operations
                .iter()
                .any(|operation| operation.name.text() == name)
            {
                seen.push(name);
                continue;
            } else {
                format!(
                    "`{effect}` has no operation `{name}`; the names in `Remote( )` are the \
                     operations of the effect that only read, which are sent with `GET`"
                )
            };
            let node = self.node(read);
            self.error(SpecRule::PRG_21, node, message);
        }
    }

    fn report_problem(&mut self, effect: &str, operation: &Operation, problem: &Problem) {
        let name = operation.name.text();
        let (node, message): (SyntaxElement, String) = match problem {
            Problem::TypeParameters(generics) => (
                generics.syntax().clone().into(),
                "an operation with type parameters cannot be called from another program, \
                 which would not know the types; write the types that it is called with"
                    .to_owned(),
            ),
            Problem::Local(ty) => (
                ty.syntax().clone().into(),
                "a `local` value cannot be sent to another program, which keeps what it gets; \
                 take the parameter without `local`"
                    .to_owned(),
            ),
            Problem::Function(ty) => (
                ty.syntax().clone().into(),
                "a function cannot be sent to another program; send the data that it would work \
                 on, and let the service run the code"
                    .to_owned(),
            ),
            // `[EFF-44]` reports it.
            Problem::OtherEffects => return,
            Problem::Stream(problem) => {
                self.report_stream_problem(problem);
                return;
            }
            Problem::Reserved => (
                operation.name.clone().into(),
                format!(
                    "`{effect}.{name}` is the function that `deriving (Remote)` writes, so no \
                     operation can have this name; rename the operation"
                ),
            ),
            Problem::NamedType(parameter) => (
                parameter.clone().into(),
                "a call names its operation in `type`, so no parameter can have this name; give \
                 the parameter another one"
                    .to_owned(),
            ),
            Problem::SameVariant(earlier) => (
                operation.name.clone().into(),
                format!(
                    "`{earlier}` and `{name}` both become the variant `{}` of `{effect}Call`; \
                     rename one of them",
                    operation.variant
                ),
            ),
        };
        let node = self.node(node);
        self.error(SpecRule::PRG_20, node, message);
    }
}
