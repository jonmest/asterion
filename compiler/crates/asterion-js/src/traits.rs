//! Traits while the program runs.
//!
//! An implementation is an object with its functions. A function whose type parameter has a bound
//! gets this object as a parameter: `print[T: Show](x)` becomes `$print($T$Show, x)`. If the
//! implementation has needs itself, as in `impl[T: Show] Show for List[T]`, it is a function that
//! creates the object.
//!
//! The parameters of a function for what comes from around it are first. The implementation fills
//! them in, so that all implementations of a function can be called in the same way.

use asterion_core::{Evidence, Implementation, Member, Need, Program, Used};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::statements::Shared;
use crate::effects::hidden::Hidden;
use crate::effects::waiting::{ValueWaiting, WaitEnv, Waiting};
use crate::keys;
use crate::names::Names;

/// The object of an implementation, inside of the function that creates it.
pub(crate) const OWN: &str = "$own";

/// What a function or implementation needs to know about its type parameters.
#[derive(Debug, Default)]
struct Signature {
    /// How many type parameters come from around it.
    outer: usize,
    needs: Vec<Need>,
}

/// The signatures of all functions and implementations.
#[derive(Debug, Default)]
pub(crate) struct Signatures(UnorderedMap<ItemId, Signature>);

impl Signatures {
    pub(crate) fn new(program: &Program) -> Self {
        let mut all = UnorderedMap::default();
        let wanted = program.traits.iter().flat_map(|of| &of.functions);
        for function in wanted {
            let needs = function.needs.clone();
            // That is `Self`.
            let outer = 1;
            all.insert(function.id, Signature { outer, needs });
        }
        for function in &program.functions {
            let (outer, needs) = (function.outer, function.needs.clone());
            all.insert(function.id, Signature { outer, needs });
        }
        for implementation in &program.implementations {
            let needs = implementation.needs.clone();
            all.insert(implementation.id, Signature { outer: 0, needs });
        }
        Self(all)
    }

    fn needs(&self, item: ItemId) -> &[Need] {
        self.0.get(&item).map_or(&[], |signature| &signature.needs)
    }
}

/// The names of traits. Those in different modules can have the same name in Asterion.
pub(crate) fn names(program: &Program) -> UnorderedMap<ItemId, String> {
    let mut names = Names::default();
    let mut traits = UnorderedMap::default();
    for declared in &program.traits {
        traits.insert(declared.id, names.unique(&declared.name));
    }
    traits
}

/// What a hidden parameter is for.
#[derive(Debug, Clone, Copy)]
enum Content {
    Type(Hidden),
    /// The evidence with this position among the needs.
    Evidence(usize),
}

/// A hidden parameter.
#[derive(Debug, Clone, Copy)]
struct Parameter {
    content: Content,
    /// Whether it is about something from around the function.
    is_outer: bool,
}

/// What evidence refers to, as JavaScript code.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scope<'code> {
    /// The evidence for each need of the function or implementation around it.
    pub(crate) evidence: &'code [String],
    /// The implementation around it.
    own: &'code str,
}

impl<'code> Scope<'code> {
    /// Inside of a function.
    pub(crate) fn new(evidence: &'code [String]) -> Self {
        Self { evidence, own: OWN }
    }
}

impl Shared {
    /// The hidden parameters of a function or implementation. Those for what comes from around it
    /// are first. In both groups, the evidence is last.
    fn parameters_of(&self, item: ItemId) -> Vec<Parameter> {
        let outer = self.signatures.0.get(&item);
        let outer = outer.map_or(0, |signature| signature.outer);
        let types = self.hidden.of(item).iter().map(|hidden| Parameter {
            content: Content::Type(*hidden),
            is_outer: hidden.position < outer,
        });
        let needs = self.signatures.needs(item).iter().enumerate();
        let evidence = needs.map(|(position, need)| Parameter {
            content: Content::Evidence(position),
            is_outer: need.parameter < outer,
        });
        let mut all: Vec<_> = types.chain(evidence).collect();
        // This keeps the order inside of both groups.
        all.sort_by_key(|parameter| !parameter.is_outer);
        all
    }

    /// The names of the hidden parameters of a function or implementation whose type parameters
    /// have these names.
    pub(crate) fn hidden_parameters(&self, item: ItemId, names: &[String]) -> Vec<String> {
        let evidence = self.evidence_parameters(item, names);
        let all = self.parameters_of(item).into_iter();
        let all = all.filter_map(|parameter| match parameter.content {
            Content::Type(hidden) => hidden.parameter(names),
            Content::Evidence(position) => evidence.get(position).cloned(),
        });
        all.collect()
    }

    /// The names of the parameters for evidence, in the order of the needs.
    pub(crate) fn evidence_parameters(&self, item: ItemId, names: &[String]) -> Vec<String> {
        let needs = self.signatures.needs(item).iter();
        let parameters = needs.map(|need| {
            let name = names.get(need.parameter).map_or("", String::as_str);
            format!("{}{}", keys::parameter(name), self.part(need.of))
        });
        parameters.collect()
    }

    /// The arguments for the hidden parameters of a function.
    pub(crate) fn hidden_arguments(&self, used: &Used, scope: Scope<'_>) -> Vec<String> {
        let all = self.parameters_of(used.function).into_iter();
        // An implementation filled in the first ones already.
        let all = all.filter(|parameter| used.member.is_none() || !parameter.is_outer);
        let all = all.filter_map(|parameter| match parameter.content {
            Content::Type(hidden) => self.hidden_argument(hidden, &used.types),
            Content::Evidence(position) => {
                let evidence = used.evidence.get(position)?;
                Some(self.evidence(evidence, scope))
            }
        });
        all.collect()
    }

    /// The function that a call or value refers to, without arguments.
    pub(crate) fn callee(&self, used: &Used, scope: Scope<'_>, waiting: &Waiting) -> String {
        if let (Some(member), Some(evidence)) = (&used.member, used.evidence.first()) {
            let name = self.waiting.member_name(used.function, member, waiting);
            return format!("{}.{name}", self.evidence(evidence, scope));
        }
        self.waiting
            .function_name(&self.functions, used.function, waiting)
    }

    /// A function reference inside a body, paired with its waiting copy when its effects can wait
    /// without `Async`.
    pub(crate) fn value_of_function(&self, used: &Used, scope: Scope<'_>, env: &WaitEnv) -> String {
        match self.waiting.value_waiting(used, env) {
            ValueWaiting::One(waiting) => self.function_value(used, scope, &waiting),
            ValueWaiting::Pair { plain, waiting } => {
                let plain_value = self.function_value(used, scope, &plain);
                if plain == waiting || !self.waiting.may_wait(used, &waiting) {
                    return plain_value;
                }
                let waiting_value = self.function_value(used, scope, &waiting);
                format!("$.pair({plain_value}, {waiting_value})")
            }
        }
    }

    /// A function that is not called.
    pub(crate) fn function_value(
        &self,
        used: &Used,
        scope: Scope<'_>,
        waiting: &Waiting,
    ) -> String {
        let function = self.callee(used, scope, waiting);
        let hidden = self.hidden_arguments(used, scope);
        if hidden.is_empty() {
            return function;
        }
        let wrapped = format!(
            "((...values) => {function}({}, ...values))",
            hidden.join(", ")
        );
        if used.member.is_none() && self.waiting.is_generator(used.function, waiting) {
            return format!("$.waiting{wrapped}");
        }
        if self.waiting.may_wait(used, waiting) {
            return format!("$.partial({function}, {})", hidden.join(", "));
        }
        wrapped
    }

    /// The object with the functions of an implementation.
    pub(crate) fn evidence(&self, evidence: &Evidence, scope: Scope<'_>) -> String {
        match evidence {
            Evidence::Parameter { position, path } => {
                let start = scope.evidence.get(*position);
                let start = start.map_or("undefined", String::as_str);
                let path = path.iter().map(|of| format!(".{}", self.part(*of)));
                format!("{start}{}", path.collect::<String>())
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let name = self.functions.get(id);
                let name = name.map_or("undefined", String::as_str);
                let parameters = self.parameters_of(*id).into_iter();
                let arguments = parameters.filter_map(|parameter| match parameter.content {
                    Content::Type(hidden) => self.hidden_argument(hidden, types),
                    Content::Evidence(position) => {
                        Some(self.evidence(evidence.get(position)?, scope))
                    }
                });
                let arguments: Vec<_> = arguments.collect();
                if arguments.is_empty() {
                    return name.to_owned();
                }
                format!("{name}({})", arguments.join(", "))
            }
            Evidence::Own => scope.own.to_owned(),
        }
    }

    fn part(&self, of: ItemId) -> String {
        keys::part(&self.traits, of)
    }

    /// An object, or a function that creates it if there are hidden parameters.
    pub(crate) fn implementation(&self, implementation: &Implementation) -> String {
        let Implementation {
            id,
            type_parameters,
            types,
            functions,
            required,
            ..
        } = implementation;
        let name = self.functions.get(id).map_or("", String::as_str);
        let parameters = self.hidden_parameters(*id, type_parameters);
        let evidence = self.evidence_parameters(*id, type_parameters);
        let is_constant = parameters.is_empty();
        let (own, space) = if is_constant { (name, "") } else { (OWN, "  ") };
        let evidence = &evidence[..];
        let scope = Scope { evidence, own };
        let functions = self.member_entries(implementation, functions, scope, space);
        // The other object can be further down in the file, so it is looked up later.
        let others = required.iter().map(|other| {
            let (part, value) = (self.part(other.of), self.evidence(&other.evidence, scope));
            format!("{space}  get {part}() {{ return {value}; }},\n")
        });
        let types = types.iter().filter(|ty| self.hidden.needs_type(&ty.name));
        let types = types.map(|chosen| {
            let (name, text) = (keys::chosen(&chosen.name), self.keys.text(&chosen.ty));
            format!("{space}  {name}: {text},\n")
        });
        let lines: String = types.chain(functions).chain(others).collect();
        let object = format!("{space}const {own} = {{\n{lines}{space}}};\n");
        if is_constant {
            return object;
        }
        let parameters = parameters.join(", ");
        format!("function {name}({parameters}) {{\n{object}  return {OWN};\n}}\n")
    }

    fn member_entries(
        &self,
        implementation: &Implementation,
        members: &[Member],
        scope: Scope<'_>,
        space: &str,
    ) -> Vec<String> {
        let mut entries = Vec::new();
        for member in members {
            for waiting in self.waiting.trait_versions(member.wanted) {
                let shifted = self.waiting.member_waiting(implementation, member, waiting);
                let value = self.function_value(&member.used, scope, &shifted);
                let name = self
                    .waiting
                    .member_name(member.wanted, &member.name, waiting);
                // Without brackets, this name would set something else.
                let key = if name == "__proto__" {
                    "[\"__proto__\"]".to_owned()
                } else {
                    name
                };
                if member.used.member.is_some() {
                    // This comes from another object, which can be further down in the file.
                    entries.push(format!("{space}  get {key}() {{ return {value}; }},\n"));
                } else {
                    entries.push(format!("{space}  {key}: {value},\n"));
                }
            }
        }
        entries
    }
}
